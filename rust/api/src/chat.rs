//! POST /v1/chat/completions: OpenAI's chat completions, so an app on
//! OpenAI's or OpenRouter's SDK changes only its base URL. Our system prompt
//! goes ahead of the app's messages, and the answer comes back in our format.
//! Our options ride in one `morphscreen` object, clear of every OpenAI and
//! OpenRouter field; anything else the app sets goes to the model as it came.
//!
//!   {"model": "...", "messages": [...], "stream": true,
//!    "morphscreen": {"packs": ["data"], "output": "text"}}
//!
//! output "text" (the default): the answer in our format, streamed as
//! `chat.completion.chunk`s when `stream` is true. "html": the answer drawn
//! by the core as HTML, for email and pages without JavaScript (not streamed).
//! The response, or its last chunk, carries `morphscreen`: the core's word on
//! the answer (valid, truncated, its diagnostics).
//!
//! An answer with errors is repaired (repair.rs) unless `morphscreen.repair`
//! is false: a whole response comes back repaired, with `morphscreen.repair`
//! saying what changed; a streamed one has already sent the answer as
//! written, so its last chunk carries the repaired text in
//! `morphscreen.repair.text` for the apps that want it. A repair that only
//! closed what the model left open needs no swap: its closing lines stream
//! on like the rest of the answer, and `repair.appended` says so.

use crate::model::Call;
use crate::options::Options;
use crate::pipeline::{self, Encoder, End, Run};
use crate::meter::Kind;
use crate::repair::Repairer;
use crate::source::{Source, Upstream, Usage};
use crate::{new_id, Api, Client, Failure, RequestId};
use axum::body::Bytes;
use axum::extract::{Extension, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use morphscreen_core::{html, Parser};
use serde_json::{json, Map, Value};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

/// Fields that are ours to read; every other one goes to the model.
const OURS: &[&str] = &["model", "messages", "stream", "stream_options", "morphscreen"];

pub async fn completions(State(api): State<Arc<Api>>, Extension(RequestId(req)): Extension<RequestId>, Extension(Client(client)): Extension<Client>, headers: HeaderMap, body: Result<Bytes, axum::extract::rejection::BytesRejection>) -> Result<Response, Failure> {
    let raw = crate::body(body)?;
    let input: Value = serde_json::from_slice(&raw).map_err(|e| Failure::bad("invalid_json", format!("the body is not JSON: {e}")))?;
    let Value::Object(o) = input else { return Err(Failure::bad("invalid_input", "the body is a JSON object")) };
    let model = match o.get("model") {
        Some(Value::String(m)) if !m.is_empty() => m.clone(),
        _ => return Err(Failure::bad("model_required", "model names the model to run")),
    };
    let messages = match o.get("messages") {
        Some(Value::Array(m)) if !m.is_empty() => m.clone(),
        _ => return Err(Failure::bad("invalid_messages", "messages is a list of at least one message")),
    };
    let stream = match o.get("stream") {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        _ => return Err(Failure::bad("invalid_input", "stream is true or false")),
    };
    if o.get("n").is_some_and(|n| n.as_u64() != Some(1)) {
        return Err(Failure::bad("invalid_input", "n is 1: each call writes one answer"));
    }
    // OpenAI's way to ask for usage in a stream, or OpenRouter's.
    let usage_chunk = [o.get("stream_options").and_then(|s| s.get("include_usage")), o.get("usage").and_then(|u| u.get("include"))].iter().any(|v| v.and_then(Value::as_bool) == Some(true));
    if o.get("morphscreen").is_some_and(|m| !m.is_object() && !m.is_null()) {
        return Err(Failure::bad("invalid_options", "morphscreen is an object"));
    }
    let opts = Options::read(o.get("morphscreen").and_then(Value::as_object), "morphscreen", &["text", "html"])?;
    if stream && opts.output == "html" {
        return Err(Failure::bad("invalid_options", "morphscreen.output \"html\" comes whole: set stream to false"));
    }
    if ["tools", "functions"].iter().any(|k| o.get(*k).is_some_and(|t| !t.is_null() && t.as_array().is_none_or(|a| !a.is_empty()))) {
        return Err(Failure::bad("unsupported_parameter", "tools aren't supported yet: an answer here is UI, written in one go"));
    }
    let params: Map<String, Value> = o.into_iter().filter(|(k, _)| !OURS.contains(&k.as_str())).collect();
    let kit = api.kit(&opts)?;
    let mut call = Call::chat(&model, &crate::model::with_pictures(crate::model::with_today(&kit.prompt), opts.photos.is_some(), &opts.image_hosts, &opts.image_alts), &messages, params)?;
    call.blank_retry = opts.repair;
    // Let in against the key's plan before the model starts (when there is a database).
    let admitted = api.admit(&headers, Kind::Call).await?;
    // The customer's own key, or ours for the included model (included.rs).
    let payer = match crate::included::payer(&api, &headers, &mut call, admitted.as_ref(), client) {
        Ok(p) => p,
        Err(f) => {
            if let Some(a) = admitted {
                a.refused("chat", &model, f.code).await;
            }
            return Err(f);
        }
    };
    let model = call.model.clone();
    let source = match Source::open(&api, &call, &headers, &payer).await {
        Ok(s) => s,
        Err(f) => {
            if let Some(a) = admitted {
                a.refused("chat", &model, f.code).await;
            }
            return Err(f);
        }
    };
    // The request's body, kept with the answer only where the project opted into debug logs.
    let billing = admitted.map(|a| {
        let request = if a.caller.debug { String::from_utf8_lossy(&raw).into_owned() } else { String::new() };
        (a, request)
    });
    // A recording isn't a model to ask again.
    let repairer = (opts.repair && !model.starts_with("replay/")).then(|| Repairer { api: api.clone(), call: call.clone(), headers: headers.clone(), payer: payer.clone(), kit: kit.clone(), req: req.clone() });
    let mut core = Parser::shared(kit.cat.clone());
    core.allow_images(&opts.hosts().iter().map(String::as_str).collect::<Vec<_>>());
    let run = Run { req, endpoint: "chat", model: model.clone(), prompt: Some(kit.version.clone()), ours: payer.ours(), log: api.log, billing, ticket: None };
    let id = new_id("chatcmpl");
    let created = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let head = Head { id, created, model };
    if stream {
        return Ok(pipeline::stream(run, core, source, api.photos(&opts), Chunks { head, usage_chunk, started: false, sent: String::new() }, repairer));
    }
    let whole = pipeline::collect(run, &mut core, source, api.photos(&opts), repairer.as_ref()).await;
    if let Some((code, message)) = whole.failed {
        return Err(Failure::new(StatusCode::BAD_GATEWAY, code, message));
    }
    // The repaired answer, when the repair kept one, read again with the app's picture rule.
    let fixed = whole.end.repair.as_ref().and_then(|r| r.fixed.as_ref());
    if let Some(f) = fixed {
        core = Parser::shared(kit.cat.clone());
        core.allow_images(&opts.hosts().iter().map(String::as_str).collect::<Vec<_>>());
        core.push(&f.text);
        core.finish(false);
    }
    let text = fixed.map(|f| f.text.clone()).unwrap_or(whole.text);
    let content = if opts.output == "html" { html::render(&core) } else { text };
    let mut message = json!({ "role": "assistant", "content": content });
    if !whole.reasoning.is_empty() {
        message["reasoning"] = json!(whole.reasoning);
    }
    let mut out = head.fields(whole.upstream.as_ref(), "chat.completion");
    out["choices"] = json!([{ "index": 0, "message": message, "finish_reason": finish(&whole.end) }]);
    out["morphscreen"] = pipeline::verdict(&core, whole.end.truncated);
    if let Some(r) = &whole.end.repair {
        out["morphscreen"]["repair"] = r.json();
    }
    if let Some(u) = whole.end.usage {
        out["usage"] = usage(u);
    }
    Ok(Json(out).into_response())
}

/// OpenRouter's usage object as it came (cost and token details included),
/// or the counts we have.
fn usage(u: Usage) -> Value {
    if let Some(raw) = u.raw {
        return raw;
    }
    let mut v = json!({ "prompt_tokens": u.prompt, "completion_tokens": u.completion, "total_tokens": u.prompt + u.completion });
    if let Some(c) = u.cost {
        v["cost"] = json!(c);
    }
    v
}

fn finish(end: &End) -> &'static str {
    if end.truncated {
        "length"
    } else {
        "stop"
    }
}

/// The fields every response and chunk starts with. Through OpenRouter they
/// are OpenRouter's: its generation id, the model that answered (a fallback
/// from `models`, it may be) and the provider; for a recording, our own.
struct Head {
    id: String,
    created: u64,
    model: String,
}

impl Head {
    fn fields(&self, up: Option<&Upstream>, object: &str) -> Value {
        let up = up.cloned().unwrap_or_default();
        let mut v = json!({
            "id": up.id.unwrap_or_else(|| self.id.clone()),
            "object": object,
            "created": self.created,
            "model": up.model.unwrap_or_else(|| self.model.clone()),
        });
        if let Some(p) = up.provider {
            v["provider"] = json!(p);
        }
        // A whole response always has one (OpenRouter's SDK requires the field); a chunk when OpenRouter sent one.
        if object == "chat.completion" || up.fingerprint.is_some() {
            v["system_fingerprint"] = json!(up.fingerprint);
        }
        v
    }
}

/// The answer as `chat.completion.chunk`s, then `[DONE]`. The first chunk
/// waits for the model's first, so it carries OpenRouter's id and model too.
struct Chunks {
    head: Head,
    usage_chunk: bool,
    started: bool,
    /// The answer as streamed so far.
    sent: String,
}

impl Chunks {
    fn chunk(&self, up: Option<&Upstream>, choices: Value, extra: Option<(&str, Value)>) -> String {
        let mut c = self.head.fields(up, "chat.completion.chunk");
        c["choices"] = choices;
        if let Some((k, v)) = extra {
            c[k] = v;
        }
        format!("data: {c}\n\n")
    }

    /// The role chunk, before anything else is sent.
    fn begin(&mut self, up: Option<&Upstream>) -> String {
        if std::mem::replace(&mut self.started, true) {
            return String::new();
        }
        self.chunk(up, json!([{ "index": 0, "delta": { "role": "assistant", "content": "" }, "finish_reason": null }]), None)
    }
}

impl Encoder for Chunks {
    fn start(&mut self) -> String {
        String::new()
    }

    fn piece(&mut self, text: &str, _ops: &str, up: Option<&Upstream>) -> String {
        let mut out = self.begin(up);
        self.sent.push_str(text);
        out.push_str(&self.chunk(up, json!([{ "index": 0, "delta": { "content": text }, "finish_reason": null }]), None));
        out
    }

    fn reasoning(&mut self, text: &str, up: Option<&Upstream>) -> String {
        let mut out = self.begin(up);
        out.push_str(&self.chunk(up, json!([{ "index": 0, "delta": { "reasoning": text }, "finish_reason": null }]), None));
        out
    }

    fn repairing(&mut self, errors: usize, up: Option<&Upstream>) -> String {
        let mut out = self.begin(up);
        out.push_str(&self.chunk(up, json!([{ "index": 0, "delta": {}, "finish_reason": null }]), Some(("morphscreen", json!({ "repairing": { "errors": errors } })))));
        out
    }

    fn end(&mut self, core: &Parser, end: &End, _ops: &str, up: Option<&Upstream>) -> String {
        let mut out = self.begin(up);
        // The verdict on the answer to draw, as a whole response and /v1/ui
        // give it: the repaired one when a repair kept one, its text beside it.
        let fixed = end.repair.as_ref().and_then(|r| r.fixed.as_ref());
        let mut ours = pipeline::verdict(fixed.map_or(core, |f| &f.core), end.truncated);
        if let Some(r) = &end.repair {
            let mut rj = r.json();
            if let Some(f) = fixed {
                // The repaired answer is the streamed one with more after it
                // (tags the model left open, closed): that streams on, and an
                // app finishes drawing where it is, with nothing to swap.
                match f.text.strip_prefix(self.sent.as_str()).filter(|rest| !rest.is_empty()) {
                    Some(rest) => {
                        out.push_str(&self.chunk(up, json!([{ "index": 0, "delta": { "content": rest }, "finish_reason": null }]), None));
                        rj["appended"] = json!(true);
                    }
                    None => rj["text"] = json!(f.text),
                }
                rj["valid"] = ours["valid"].clone();
            }
            ours["repair"] = rj;
        }
        out.push_str(&self.chunk(up, json!([{ "index": 0, "delta": {}, "finish_reason": finish(end) }]), Some(("morphscreen", ours))));
        if let (true, Some(u)) = (self.usage_chunk, end.usage.clone()) {
            out.push_str(&self.chunk(up, json!([]), Some(("usage", usage(u)))));
        }
        out.push_str("data: [DONE]\n\n");
        out
    }

    fn failed(&mut self, code: &str, message: &str, _ops: &str, up: Option<&Upstream>) -> String {
        let mut out = self.begin(up);
        // The same shape as an error before the stream: a status as `code`
        // (OpenRouter's SDK requires a number here too), our reason as `type`.
        let status = if code == "model_timeout" { 504 } else { 502 };
        let error = crate::error_body(status, code, message);
        out.push_str(&self.chunk(up, json!([{ "index": 0, "delta": {}, "finish_reason": "error" }]), Some(("error", error))));
        out.push_str("data: [DONE]\n\n");
        out
    }
}
