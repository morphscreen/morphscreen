//! The customer's own model through OpenRouter, on the customer's own key
//! (decided 2026-10-22). The key comes with each request, as the app already
//! sends it to OpenRouter (`Authorization: Bearer sk-or-...`), goes to
//! OpenRouter and nowhere else: it is never stored, never logged, and taken
//! out of any error text before that text is passed on.
//!
//! The request is opened before our response starts, so a refused key, an
//! empty account or a model that doesn't exist comes back as an HTTP status;
//! once the answer is streaming, a failure arrives in the stream instead.
//!
//! Fallbacks are OpenRouter's (the app's `models` list, passed on). Ours are
//! retries, and only while nothing has reached the app: OpenRouter down or
//! timing out, a short rate limit, or a stream that fails before its first
//! word, up to two more tries. After the first word a retry would show the
//! app the answer twice, so the failure is reported instead. A call on our
//! key also has routes of its own (included.rs): a failure before the first
//! word moves it to the next at once, unless it's our key, our credit or a
//! refusal, which no other route would mend.
//!
//! What OpenRouter's providers keep is the customer's choice, in their
//! OpenRouter settings or the app's own `provider` preferences (decided
//! 2026-10-23: zero data retention by default rules out every free model).
//!
//! DeepSeek V4 Flash answers with reasoning off unless the app sets its own
//! (decided 2026-10-23, roadmap A2): on generative-ui-bench it left no answer
//! blank (4 with it on), every answer valid after repair (95.7% with it on),
//! and a sixth of the tokens.

use crate::model::Call;
use crate::source::{Piece, Upstream, Usage};
use crate::Failure;
use axum::body::Bytes;
use axum::http::StatusCode;
use futures::stream::BoxStream;
use futures::StreamExt;
use serde_json::{json, Value};
use std::collections::VecDeque;
use std::time::Duration;
use tokio::time::Instant;

#[derive(Clone)]
pub struct OpenRouter {
    /// Where OpenRouter's API is: https://openrouter.ai/api/v1, or a stand-in for tests.
    pub base: String,
    http: reqwest::Client,
    /// How long a model may go without sending anything before the run fails.
    pub idle: Duration,
    /// The wait before each retry: one retry per entry.
    pub waits: Vec<Duration>,
    /// False for an OpenAI-compatible server that isn't OpenRouter (Google's,
    /// for a measurement): no OpenRouter-only fields or headers, which such a
    /// server turns down, and reasoning effort asked the OpenAI way.
    pub openrouter_fields: bool,
}

/// Models that answer with reasoning off unless the app asks otherwise.
const REASONING_OFF: &[&str] = &["deepseek/deepseek-v4-flash"];

/// The longest Retry-After we wait out ourselves; a longer one goes back to the app.
const LONGEST_WAIT: u64 = 5;

impl OpenRouter {
    pub fn new(base: &str) -> OpenRouter {
        let http = reqwest::Client::builder().connect_timeout(Duration::from_secs(10)).build().expect("HTTP client");
        OpenRouter { base: base.trim_end_matches('/').to_string(), http, idle: Duration::from_secs(120), waits: vec![Duration::from_millis(500), Duration::from_millis(1500)], openrouter_fields: true }
    }

    /// Starts the model on the customer's key; the answer is then read from
    /// the stream. `app` holds the headers OpenRouter credits an app by, as
    /// the app sent them; we fill in only what it didn't send.
    pub async fn open(&self, call: &Call, key: &str, app: &axum::http::HeaderMap) -> Result<Stream, Failure> {
        Again { or: self.clone(), call: call.clone(), key: key.to_string(), app: app.clone(), tries: 0, fresh: false, fell_back: 0 }.start().await
    }

    /// One try at starting the model.
    async fn attempt(&self, call: &Call, key: &str, app: &axum::http::HeaderMap) -> Result<Stream, Failure> {
        let mut messages = call.messages.clone();
        // Our system prompt is the same on every call: marked for the models
        // that cache only what is marked, it costs the customer less each time.
        let mut models = std::iter::once(call.model.as_str()).chain(call.params.get("models").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str));
        if models.any(|m| m.starts_with("anthropic/") || m.starts_with("google/gemini")) {
            if let Some(prompt) = messages.first().and_then(|m| m["content"].as_str()).map(String::from) {
                messages[0]["content"] = json!([{ "type": "text", "text": prompt, "cache_control": { "type": "ephemeral" } }]);
            }
        }
        let mut body = serde_json::Map::new();
        body.extend(call.params.clone());
        let unset = !body.contains_key("reasoning") && !body.contains_key("reasoning_effort");
        if unset && self.openrouter_fields && REASONING_OFF.iter().any(|m| call.model.trim_start_matches('~').starts_with(m)) {
            body.insert("reasoning".into(), json!({ "effort": "none" }));
        }
        body.insert("model".into(), json!(call.model));
        body.insert("messages".into(), Value::Array(messages));
        body.insert("stream".into(), json!(true));
        let mut req = self.http.post(format!("{}/chat/completions", self.base)).bearer_auth(key);
        if !self.openrouter_fields {
            body.insert("stream_options".into(), json!({ "include_usage": true }));
            if let Some(effort) = body.remove("reasoning").and_then(|r| r.get("effort").cloned()) {
                body.insert("reasoning_effort".into(), effort);
            }
            body.remove("usage");
            return self.send(req.json(&body), key).await;
        }
        // OpenRouter's usage accounting: tokens and cost in the last chunk.
        body.entry("usage").or_insert(json!({ "include": true }));
        for name in CREDIT {
            if let Some(v) = app.get(*name) {
                req = req.header(*name, v.clone());
            }
        }
        if !app.contains_key("http-referer") {
            req = req.header("http-referer", "https://morphscreen.com");
        }
        if !app.contains_key("x-openrouter-title") && !app.contains_key("x-title") {
            req = req.header("x-openrouter-title", "MorphScreen");
        }
        self.send(req.json(&body), key).await
    }

    /// Sends the request; its refusal as one of our errors, or its stream.
    async fn send(&self, req: reqwest::RequestBuilder, key: &str) -> Result<Stream, Failure> {
        let res = req.send().await.map_err(|_| Failure::new(StatusCode::BAD_GATEWAY, "model_unavailable", "OpenRouter couldn't be reached; try again"))?;
        let status = res.status();
        if !status.is_success() {
            let retry = res.headers().get("retry-after").and_then(|v| v.to_str().ok()).map(String::from);
            let said = res.bytes().await.ok().and_then(|b| serde_json::from_slice::<Value>(&b).ok());
            let said = said.as_ref().and_then(|v| v["error"]["message"].as_str()).map(|m| hide(m, key)).unwrap_or_default();
            let (ours, code, what) = match status.as_u16() {
                400 => (StatusCode::BAD_REQUEST, "model_request_invalid", "OpenRouter turned the request down"),
                401 => (StatusCode::UNAUTHORIZED, "openrouter_key_invalid", "OpenRouter turned the key down"),
                402 => (StatusCode::PAYMENT_REQUIRED, "openrouter_out_of_credit", "the OpenRouter account is out of credit"),
                403 => (StatusCode::FORBIDDEN, "model_refused", "the model's moderation refused the request"),
                404 => (StatusCode::NOT_FOUND, "model_not_found", "OpenRouter has no such model"),
                408 => (StatusCode::GATEWAY_TIMEOUT, "model_timeout", "the model took too long to start"),
                429 => (StatusCode::TOO_MANY_REQUESTS, "openrouter_rate_limited", "OpenRouter is rate limiting this key"),
                _ => (StatusCode::BAD_GATEWAY, "model_unavailable", "the model is unavailable"),
            };
            let mut f = Failure::new(ours, code, if said.is_empty() { what.to_string() } else { format!("{what}: {said}") });
            f.retry_after = retry;
            return Err(f);
        }
        Ok(Stream { body: res.bytes_stream().boxed(), buf: Vec::new(), ready: VecDeque::new(), finish: None, usage: None, up: Upstream::default(), ended: false, idle: self.idle, due: None, key: key.to_string(), again: None, said: false, wrote: false, thinking: false })
    }
}

/// What it takes to start the model again, and how many tries were made.
struct Again {
    or: OpenRouter,
    call: Call,
    key: String,
    app: axum::http::HeaderMap,
    tries: usize,
    /// Whether the fresh try after a blank answer has been used.
    fresh: bool,
    /// How many of the call's routes have been left behind.
    fell_back: u32,
}

impl Again {
    /// Starts the model, trying again while a try is left and the failure is
    /// one a moment's wait can mend.
    async fn start(mut self) -> Result<Stream, Failure> {
        loop {
            match self.or.attempt(&self.call, &self.key, &self.app).await {
                Ok(mut s) => {
                    s.up.retries = self.tries as u32;
                    s.up.fresh = self.fresh;
                    s.up.fell_back = self.fell_back;
                    s.again = Some(Box::new(self));
                    return Ok(s);
                }
                Err(f) if self.fall_back(f.status) => {}
                Err(f) => match self.wait(f.status, f.retry_after.as_deref()) {
                    Some(w) => {
                        self.tries += 1;
                        tokio::time::sleep(w).await;
                    }
                    None => return Err(f),
                },
            }
        }
    }

    /// Moves the call to its next route, if it has one and a failure with
    /// this status is one another route could mend.
    fn fall_back(&mut self, status: StatusCode) -> bool {
        if self.call.fallbacks.is_empty() || matches!(status.as_u16(), 401 | 402 | 403) {
            return false;
        }
        let next = self.call.fallbacks.remove(0);
        self.call.model = next.model;
        self.call.params.insert("provider".into(), next.provider);
        self.tries = 0;
        self.fell_back += 1;
        true
    }

    /// The wait before another try after a failure with this status, or None
    /// when no try is left or waiting won't help.
    fn wait(&self, status: StatusCode, retry_after: Option<&str>) -> Option<Duration> {
        let w = *self.or.waits.get(self.tries)?;
        match status.as_u16() {
            429 => match retry_after.and_then(|r| r.trim().parse::<u64>().ok()) {
                Some(s) if s > LONGEST_WAIT => None,
                Some(s) => Some(w.max(Duration::from_secs(s))),
                None => Some(w),
            },
            502..=504 => Some(w),
            _ => None,
        }
    }
}

/// The headers OpenRouter credits an app by (X-Title is the older name of
/// X-OpenRouter-Title), passed on as the app sent them.
const CREDIT: &[&str] = &["http-referer", "x-openrouter-title", "x-title", "x-openrouter-categories"];

/// The key, wherever it shows up in text, replaced.
pub fn hide(text: &str, key: &str) -> String {
    let t: String = text.chars().take(500).collect();
    if key.len() >= 8 {
        t.replace(key, "[your key]")
    } else {
        t
    }
}

/// OpenRouter's server-sent events, read into pieces.
pub struct Stream {
    body: BoxStream<'static, reqwest::Result<Bytes>>,
    /// Bytes of a line not yet complete.
    buf: Vec<u8>,
    ready: VecDeque<Piece>,
    finish: Option<String>,
    usage: Option<Usage>,
    pub up: Upstream,
    ended: bool,
    idle: Duration,
    /// When the model must have sent something by, once something is waiting.
    due: Option<Instant>,
    key: String,
    /// How to start the model again, while that is still allowed.
    again: Option<Box<Again>>,
    /// Whether any of the answer (or its reasoning) has been passed on.
    said: bool,
    /// Whether any of the answer itself has.
    wrote: bool,
    /// Inside the thinking a Google model streams as content, flagged and
    /// wrapped in <thought>...</thought>.
    thinking: bool,
}

impl Stream {
    /// The next piece. A failure before the first word starts the model again
    /// while tries are left; after it, the failure is the piece.
    pub async fn next(&mut self) -> Piece {
        loop {
            let p = self.read_next().await;
            match p {
                Piece::Text(_) => (self.said, self.wrote) = (true, true),
                Piece::Reasoning(_) => self.said = true,
                // A blank answer: one fresh try, the whole call again.
                Piece::End { .. } if !self.wrote && self.again.as_ref().is_some_and(|a| a.call.blank_retry && !a.fresh) => {
                    let mut again = self.again.take().unwrap();
                    again.fresh = true;
                    match again.start().await {
                        Ok(s) => {
                            *self = s;
                            continue;
                        }
                        Err(f) => return Piece::Failed { message: f.message, code: f.code },
                    }
                }
                Piece::Failed { .. } if !self.said => {
                    if let Some(mut again) = self.again.take() {
                        // The next route at once, or the same one after a wait.
                        let next = if again.fall_back(StatusCode::BAD_GATEWAY) {
                            Some(Duration::ZERO)
                        } else {
                            let w = again.wait(StatusCode::BAD_GATEWAY, None);
                            if w.is_some() {
                                again.tries += 1;
                            }
                            w
                        };
                        if let Some(w) = next {
                            tokio::time::sleep(w).await;
                            match again.start().await {
                                Ok(s) => {
                                    *self = s;
                                    continue;
                                }
                                Err(f) => return Piece::Failed { message: f.message, code: f.code },
                            }
                        }
                    }
                }
                _ => {}
            }
            return p;
        }
    }

    /// The next piece of this one stream. The deadline for the model to send
    /// something is kept, so it holds however the waiting goes.
    async fn read_next(&mut self) -> Piece {
        loop {
            if let Some(p) = self.ready.pop_front() {
                return p;
            }
            if self.ended {
                return match self.finish.as_deref() {
                    Some(f) => Piece::End { truncated: f == "length" || f == "content_filter" },
                    None => Piece::Failed { message: "the model's stream ended before the answer did".into(), code: "model_stream_ended" },
                };
            }
            let due = *self.due.get_or_insert_with(|| Instant::now() + self.idle);
            let got = tokio::select! {
                b = self.body.next() => b,
                _ = tokio::time::sleep_until(due) => {
                    self.ended = true;
                    self.finish = None;
                    return Piece::Failed { message: format!("the model sent nothing for {} s", self.idle.as_secs()), code: "model_timeout" };
                }
            };
            self.due = None;
            match got {
                Some(Ok(bytes)) => self.read(&bytes),
                Some(Err(_)) => {
                    self.ended = true;
                    return Piece::Failed { message: "the connection to the model broke".into(), code: "model_stream_failed" };
                }
                None => self.ended = true,
            }
        }
    }

    pub fn usage(&self) -> Option<Usage> {
        self.usage.clone()
    }

    fn read(&mut self, bytes: &[u8]) {
        self.buf.extend_from_slice(bytes);
        while let Some(nl) = self.buf.iter().position(|&b| b == b'\n') {
            let line: Vec<u8> = self.buf.drain(..=nl).collect();
            let line = String::from_utf8_lossy(&line);
            let line = line.trim_end_matches(['\n', '\r']);
            // Comments (": OPENROUTER PROCESSING") keep the connection open; nothing to read.
            let Some(data) = line.strip_prefix("data:") else { continue };
            let data = data.trim_start();
            if data == "[DONE]" {
                self.ended = true;
                continue;
            }
            let Ok(chunk) = serde_json::from_str::<Value>(data) else { continue };
            if let Some(e) = chunk.get("error") {
                let message = e.get("message").and_then(Value::as_str).map(|m| hide(m, &self.key)).unwrap_or_else(|| "the model failed".into());
                self.ready.push_back(Piece::Failed { message, code: "model_error" });
                self.ended = true;
                self.finish = None;
                return;
            }
            for (field, into) in [("id", &mut self.up.id), ("model", &mut self.up.model), ("provider", &mut self.up.provider), ("system_fingerprint", &mut self.up.fingerprint)] {
                if let Some(v) = chunk[field].as_str().filter(|v| !v.is_empty()) {
                    *into = Some(v.to_string());
                }
            }
            let choice = &chunk["choices"][0];
            if let Some(t) = choice["delta"]["reasoning"].as_str().filter(|t| !t.is_empty()) {
                self.ready.push_back(Piece::Reasoning(t.to_string()));
            }
            if let Some(t) = choice["delta"]["content"].as_str().filter(|t| !t.is_empty()) {
                if choice["delta"]["extra_content"]["google"]["thought"].as_bool() == Some(true) {
                    // Google's OpenAI-compatible stream: thinking as flagged content.
                    self.thinking = true;
                    let t = t.strip_prefix("<thought>").unwrap_or(t);
                    if !t.is_empty() {
                        self.ready.push_back(Piece::Reasoning(t.to_string()));
                    }
                } else {
                    let t = if std::mem::take(&mut self.thinking) { t.strip_prefix("</thought>").unwrap_or(t) } else { t };
                    if !t.is_empty() {
                        self.ready.push_back(Piece::Text(t.to_string()));
                    }
                }
            }
            if let Some(f) = choice["finish_reason"].as_str() {
                self.finish = Some(f.to_string());
            }
            if let Some(u) = chunk.get("usage").filter(|u| u.is_object()) {
                self.usage = Some(Usage {
                    prompt: u["prompt_tokens"].as_u64().unwrap_or(0),
                    completion: u["completion_tokens"].as_u64().unwrap_or(0),
                    cost: u["cost"].as_f64(),
                    raw: Some(u.clone()),
                });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_character_cut_between_two_reads_arrives_whole() {
        let event = format!("data: {}\n\n", json!({ "choices": [{ "index": 0, "delta": { "content": "15:05 \u{2014} closed" }, "finish_reason": null }] }));
        let at = event.find('\u{2014}').unwrap() + 1;
        let mut s = Stream { body: futures::stream::empty().boxed(), buf: Vec::new(), ready: VecDeque::new(), finish: None, usage: None, up: Upstream::default(), ended: false, idle: Duration::from_secs(1), due: None, key: String::new(), again: None, said: false, wrote: false, thinking: false };
        s.read(&event.as_bytes()[..at]);
        assert!(s.ready.is_empty(), "half a line waits for the rest");
        s.read(&event.as_bytes()[at..]);
        assert!(matches!(s.ready.pop_front(), Some(Piece::Text(t)) if t == "15:05 \u{2014} closed"));
    }

    #[test]
    fn a_google_models_thinking_stays_out_of_the_answer() {
        let chunk = |content: &str, thought: bool| {
            let mut delta = json!({ "content": content });
            if thought {
                delta["extra_content"] = json!({ "google": { "thought": true } });
            }
            format!("data: {}\n\n", json!({ "choices": [{ "index": 0, "delta": delta }] }))
        };
        let mut s = Stream { body: futures::stream::empty().boxed(), buf: Vec::new(), ready: VecDeque::new(), finish: None, usage: None, up: Upstream::default(), ended: false, idle: Duration::from_secs(1), due: None, key: String::new(), again: None, said: false, wrote: false, thinking: false };
        for c in [chunk("<thought>Line 3 has style.", true), chunk(" Drop it.", true), chunk("</thought>@@ 3\n", false), chunk("<Button>Pay</Button>", false)] {
            s.read(c.as_bytes());
        }
        let (mut thought, mut text) = (String::new(), String::new());
        for p in s.ready.drain(..) {
            match p {
                Piece::Reasoning(t) => thought.push_str(&t),
                Piece::Text(t) => text.push_str(&t),
                _ => {}
            }
        }
        assert_eq!((thought.as_str(), text.as_str()), ("Line 3 has style. Drop it.", "@@ 3\n<Button>Pay</Button>"));
    }

    #[test]
    fn the_key_never_passes_through_in_error_text() {
        assert_eq!(hide("Invalid key sk-or-v1-abcdef123456 for user", "sk-or-v1-abcdef123456"), "Invalid key [your key] for user");
        assert!(hide(&"x".repeat(2000), "sk-or-v1-abcdef123456").len() <= 500);
    }
}
