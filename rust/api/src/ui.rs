//! POST /v1/ui: one AG-UI run (protocol 1.0). The body is AG-UI's
//! RunAgentInput, with the model and the options in `forwardedProps`:
//!
//!   {"threadId": "t1", "runId": "r1", "messages": [...],
//!    "forwardedProps": {"model": "...", "packs": ["data"], "output": "agui"}}
//!
//! output "agui" (the default, what the SDKs read): the answer as
//! TEXT_MESSAGE events, then a CUSTOM event "morphscreen.verdict" with the
//! core's word on it, then RUN_FINISHED. When the answer had errors and was
//! repaired, a MESSAGES_SNAPSHOT puts the repaired answer in its place before
//! the verdict, and a CUSTOM "morphscreen.repair" says what changed.
//!
//! output "ops": the core's op stream (spec/format.md), one op per event, for
//! a client without the core; a failed model ends it with an `error` event,
//! and a repaired answer follows a `reset` event with its ops from the top.

use crate::model::Call;
use crate::options::Options;
use crate::pipeline::{self, Encoder, End, Run};
use crate::meter::Kind;
use crate::repair::Repairer;
use crate::source::{Source, Upstream};
use crate::{new_id, Api, Client, Failure, RequestId};
use axum::body::Bytes;
use axum::extract::{Extension, State};
use axum::http::HeaderMap;
use axum::response::Response;
use morphscreen_core::agui::emit::Emitter;
use morphscreen_core::Parser;
use serde_json::{json, Value};
use std::sync::Arc;

pub async fn ui(State(api): State<Arc<Api>>, Extension(RequestId(req)): Extension<RequestId>, Extension(Client(client)): Extension<Client>, headers: HeaderMap, body: Result<Bytes, axum::extract::rejection::BytesRejection>) -> Result<Response, Failure> {
    let raw = crate::body(body)?;
    let input: Value = serde_json::from_slice(&raw).map_err(|e| Failure::bad("invalid_json", format!("the body is not JSON: {e}")))?;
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
    let mut call = Call::agui(&model, &crate::model::with_pictures(crate::model::with_today(&kit.prompt), opts.photos.is_some(), &opts.image_hosts, &opts.image_alts), &messages)?;
    call.blank_retry = opts.repair;
    // Let in against the key's plan before the model starts (when there is a database).
    let admitted = api.admit(&headers, Kind::Call).await?;
    // The customer's own key, or ours for the included model (included.rs).
    let payer = match crate::included::payer(&api, &headers, &mut call, admitted.as_ref(), client) {
        Ok(p) => p,
        Err(f) => {
            if let Some(a) = admitted {
                a.refused("ui", &model, f.code).await;
            }
            return Err(f);
        }
    };
    let model = call.model.clone();
    let source = match Source::open(&api, &call, &headers, &payer).await {
        Ok(s) => s,
        Err(f) => {
            if let Some(a) = admitted {
                a.refused("ui", &model, f.code).await;
            }
            return Err(f);
        }
    };
    // The request's body, kept with the answer only where the project opted into debug logs.
    let billing = admitted.map(|a| {
        let request = if a.caller.debug { String::from_utf8_lossy(&raw).into_owned() } else { String::new() };
        (a, request)
    });
    let core = Parser::shared(kit.cat.clone());
    // A recording isn't a model to ask again.
    let repairer = (opts.repair && !model.starts_with("replay/")).then(|| Repairer { api: api.clone(), call: call.clone(), headers: headers.clone(), payer: payer.clone(), kit: kit.clone(), req: req.clone() });
    let run_log = Run { req, endpoint: "ui", model, prompt: Some(kit.version.clone()), ours: payer.ours(), log: api.log, billing, ticket: None };
    Ok(match opts.output {
        "ops" => pipeline::stream(run_log, core, source, api.photos(&opts), Ops, repairer),
        _ => pipeline::stream(run_log, core, source, api.photos(&opts), Agui { events: Emitter::new(&thread, &run), message: new_id("msg"), messages }, repairer),
    })
}

pub(crate) struct Agui {
    events: Emitter,
    message: String,
    /// The conversation as the app sent it: a repair replaces the answer
    /// with a snapshot of all of it.
    messages: Vec<Value>,
}

impl Agui {
    pub(crate) fn new(thread: &str, run: &str, messages: Vec<Value>) -> Agui {
        Agui { events: Emitter::new(thread, run), message: new_id("msg"), messages }
    }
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

    fn repairing(&mut self, errors: usize, _up: Option<&Upstream>) -> String {
        format!("data: {}\n\n", json!({ "type": "CUSTOM", "name": "morphscreen.repairing", "value": { "errors": errors } }))
    }

    fn end(&mut self, core: &Parser, end: &End, _ops: &str, _up: Option<&Upstream>) -> String {
        let mut out = self.events.close();
        let fixed = end.repair.as_ref().and_then(|r| r.fixed.as_ref());
        if let Some(f) = fixed {
            // The repaired answer in place of the one streamed: the SDKs redraw only what changed.
            let mut all = self.messages.clone();
            all.push(json!({ "id": self.message, "role": "assistant", "content": f.text }));
            out.push_str(&format!("data: {}\n\n", json!({ "type": "MESSAGES_SNAPSHOT", "messages": all })));
        }
        let verdict = pipeline::verdict(fixed.map_or(core, |f| &f.core), end.truncated);
        out.push_str(&format!("data: {}\n\n", json!({ "type": "CUSTOM", "name": "morphscreen.verdict", "value": verdict })));
        if let Some(r) = &end.repair {
            out.push_str(&format!("data: {}\n\n", json!({ "type": "CUSTOM", "name": "morphscreen.repair", "value": r.json() })));
        }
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

    fn end(&mut self, _core: &Parser, end: &End, ops: &str, _up: Option<&Upstream>) -> String {
        let mut out = frames(ops);
        // A repaired answer starts over: a `reset` event, then its ops from the top.
        if let Some(f) = end.repair.as_ref().and_then(|r| r.fixed.as_ref()) {
            out.push_str("event: reset\ndata: {}\n\n");
            out.push_str(&frames(&f.ops));
        }
        out
    }

    fn failed(&mut self, code: &str, message: &str, ops: &str, _up: Option<&Upstream>) -> String {
        let mut out = frames(ops);
        out.push_str(&format!("event: error\ndata: {}\n\n", json!({ "code": code, "message": message })));
        out
    }
}
