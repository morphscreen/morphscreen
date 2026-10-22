//! POST /v1/ui: one AG-UI run (protocol 1.0). The body is AG-UI's
//! RunAgentInput, with the model and the options in `forwardedProps`:
//!
//!   {"threadId": "t1", "runId": "r1", "messages": [...],
//!    "forwardedProps": {"model": "...", "packs": ["data"], "output": "agui"}}
//!
//! output "agui" (the default, what the SDKs read): the answer as
//! TEXT_MESSAGE events, then a CUSTOM event "morphscreen.verdict" with the
//! core's word on it, then RUN_FINISHED.
//!
//! output "ops": the core's op stream (spec/format.md), one op per event, for
//! a client without the core; a failed model ends it with an `error` event.

use crate::model::Call;
use crate::options::Options;
use crate::pipeline::{self, Encoder, End, Run};
use crate::source::{Source, Upstream};
use crate::{new_id, Api, Failure, RequestId};
use axum::body::Bytes;
use axum::extract::{Extension, State};
use axum::http::HeaderMap;
use axum::response::Response;
use morphscreen_core::agui::emit::Emitter;
use morphscreen_core::Parser;
use serde_json::{json, Value};
use std::sync::Arc;

pub async fn ui(State(api): State<Arc<Api>>, Extension(RequestId(req)): Extension<RequestId>, headers: HeaderMap, body: Result<Bytes, axum::extract::rejection::BytesRejection>) -> Result<Response, Failure> {
    let input: Value = serde_json::from_slice(&crate::body(body)?).map_err(|e| Failure::bad("invalid_json", format!("the body is not JSON: {e}")))?;
    let Value::Object(o) = input else { return Err(Failure::bad("invalid_input", "the body is AG-UI's RunAgentInput, a JSON object")) };
    let id = |k: &str| match o.get(k) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) if !s.is_empty() && s.len() <= 200 => Ok(Some(s.clone())),
        _ => Err(Failure::bad("invalid_input", format!("{k} is a string of 1 to 200 characters"))),
    };
    let thread = id("threadId")?.unwrap_or_else(|| new_id("thread"));
    let run = id("runId")?.unwrap_or_else(|| new_id("run"));
    let messages = match o.get("messages") {
        None | Some(Value::Null) => Vec::new(),
        Some(Value::Array(m)) => m.clone(),
        _ => return Err(Failure::bad("invalid_input", "messages is a list")),
    };
    if o.get("tools").and_then(Value::as_array).is_some_and(|t| !t.is_empty()) {
        return Err(Failure::bad("unsupported_parameter", "tools aren't supported yet: an answer here is UI, written in one go"));
    }
    let props = o.get("forwardedProps").and_then(Value::as_object);
    let model = match props.and_then(|p| p.get("model")) {
        Some(Value::String(m)) if !m.is_empty() => m.clone(),
        _ => return Err(Failure::bad("model_required", "forwardedProps.model names the model to run")),
    };
    let opts = Options::read(props, "forwardedProps", &["agui", "ops"])?;
    let kit = api.kit(&opts)?;
    let call = Call::agui(&model, &kit.prompt, &messages)?;
    let source = Source::open(&api, &call, &headers).await?;
    let core = Parser::shared(kit.cat.clone());
    let run_log = Run { req, endpoint: "ui", model, log: api.log };
    Ok(match opts.output {
        "ops" => pipeline::stream(run_log, core, source, Ops),
        _ => pipeline::stream(run_log, core, source, Agui { events: Emitter::new(&thread, &run), message: new_id("msg") }),
    })
}

struct Agui {
    events: Emitter,
    message: String,
}

impl Encoder for Agui {
    fn start(&mut self) -> String {
        let mut out = self.events.start();
        out.push_str(&self.events.text(&self.message, ""));
        out
    }

    fn piece(&mut self, text: &str, _ops: &str, _up: Option<&Upstream>) -> String {
        self.events.text(&self.message, text)
    }

    fn end(&mut self, core: &Parser, end: &End, _ops: &str, _up: Option<&Upstream>) -> String {
        let mut out = self.events.close();
        let custom = json!({ "type": "CUSTOM", "name": "morphscreen.verdict", "value": pipeline::verdict(core, end.truncated) });
        out.push_str(&format!("data: {custom}\n\n"));
        out.push_str(&self.events.finish());
        out
    }

    fn failed(&mut self, code: &str, message: &str, _ops: &str, _up: Option<&Upstream>) -> String {
        self.events.error(message, Some(code))
    }
}

struct Ops;

fn frames(ops: &str) -> String {
    ops.lines().filter(|l| !l.is_empty()).map(|l| format!("data: {l}\n\n")).collect()
}

impl Encoder for Ops {
    fn start(&mut self) -> String {
        String::new()
    }

    fn piece(&mut self, _text: &str, ops: &str, _up: Option<&Upstream>) -> String {
        frames(ops)
    }

    fn end(&mut self, _core: &Parser, _end: &End, ops: &str, _up: Option<&Upstream>) -> String {
        frames(ops)
    }

    fn failed(&mut self, code: &str, message: &str, ops: &str, _up: Option<&Upstream>) -> String {
        let mut out = frames(ops);
        out.push_str(&format!("event: error\ndata: {}\n\n", json!({ "code": code, "message": message })));
        out
    }
}
