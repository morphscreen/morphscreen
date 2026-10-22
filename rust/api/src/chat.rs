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

use crate::model::Call;
use crate::options::Options;
use crate::pipeline::{self, Encoder, End, Run};
use crate::source::Source;
use crate::{new_id, Api, Failure, RequestId};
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

pub async fn completions(State(api): State<Arc<Api>>, Extension(RequestId(req)): Extension<RequestId>, headers: HeaderMap, body: Bytes) -> Result<Response, Failure> {
    let input: Value = serde_json::from_slice(&body).map_err(|e| Failure::bad("invalid_json", format!("the body is not JSON: {e}")))?;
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
    let usage_chunk = o.get("stream_options").and_then(|s| s.get("include_usage")).and_then(Value::as_bool).unwrap_or(false);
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
    let call = Call::chat(&model, &kit.prompt, &messages, params)?;
    let source = Source::open(&api, &call, crate::bearer(&headers).as_deref()).await?;
    let mut core = Parser::shared(kit.cat.clone());
    core.allow_images(api.media_origin.as_deref(), &opts.image_hosts.iter().map(String::as_str).collect::<Vec<_>>());
    let run = Run { req, endpoint: "chat", model: model.clone(), log: api.log };
    let id = new_id("chatcmpl");
    let created = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    if stream {
        return Ok(pipeline::stream(run, core, source, Chunks { id, created, model, usage_chunk }));
    }
    let whole = pipeline::collect(&run, &mut core, source).await;
    if let Some((code, message)) = whole.failed {
        return Err(Failure::new(StatusCode::BAD_GATEWAY, code, message));
    }
    let content = if opts.output == "html" { html::render(&core) } else { whole.text };
    let mut out = json!({
        "id": id,
        "object": "chat.completion",
        "created": created,
        "model": model,
        "choices": [{ "index": 0, "message": { "role": "assistant", "content": content }, "finish_reason": finish(&whole.end) }],
        "morphscreen": pipeline::verdict(&core, whole.end.truncated),
    });
    if let Some(u) = whole.end.usage {
        out["usage"] = usage(u);
    }
    Ok(Json(out).into_response())
}

fn usage(u: crate::source::Usage) -> Value {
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

/// The answer as OpenAI's `chat.completion.chunk`s, then `[DONE]`.
struct Chunks {
    id: String,
    created: u64,
    model: String,
    usage_chunk: bool,
}

impl Chunks {
    fn chunk(&self, choices: Value, extra: Option<(&str, Value)>) -> String {
        let mut c = json!({ "id": self.id, "object": "chat.completion.chunk", "created": self.created, "model": self.model, "choices": choices });
        if let Some((k, v)) = extra {
            c[k] = v;
        }
        format!("data: {c}\n\n")
    }
}

impl Encoder for Chunks {
    fn start(&mut self) -> String {
        self.chunk(json!([{ "index": 0, "delta": { "role": "assistant", "content": "" }, "finish_reason": null }]), None)
    }

    fn piece(&mut self, text: &str, _ops: &str) -> String {
        self.chunk(json!([{ "index": 0, "delta": { "content": text }, "finish_reason": null }]), None)
    }

    fn end(&mut self, core: &Parser, end: &End, _ops: &str) -> String {
        let mut out = self.chunk(json!([{ "index": 0, "delta": {}, "finish_reason": finish(end) }]), Some(("morphscreen", pipeline::verdict(core, end.truncated))));
        if let (true, Some(u)) = (self.usage_chunk, end.usage) {
            out.push_str(&self.chunk(json!([]), Some(("usage", usage(u)))));
        }
        out.push_str("data: [DONE]\n\n");
        out
    }

    fn failed(&mut self, code: &str, message: &str, _ops: &str) -> String {
        let error = json!({ "message": message, "type": "server_error", "code": code });
        let mut out = self.chunk(json!([{ "index": 0, "delta": {}, "finish_reason": "error" }]), Some(("error", error)));
        out.push_str("data: [DONE]\n\n");
        out
    }
}
