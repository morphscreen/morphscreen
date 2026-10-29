//! POST /v1/render: an answer the app already has (one it kept, say) drawn
//! again, with no model. Free of charge but counted, within a fair-use limit
//! (decided 2026-10-22; the limit is set with the prices, K5).
//!
//!   {"text": "<Card ...>", "packs": ["data"], "output": "html"}
//!
//! output "html" (the default): {"html": "..."}; "ops": {"ops": [...]}, the
//! op stream as a list; "tree": {"tree": {...}}, the finished document.
//! Each comes with `morphscreen`, the core's word on the answer.
//!
//! POST /v1/prompt: the system prompt for these packs and the app's own
//! components, for an agent that runs its own model (LangGraph, Mastra, a
//! Python server) and streams the answer to an SDK: the text the web SDK's
//! `core.prompt(packs)` gives. A key lets it in; it isn't counted.
//!
//!   {"packs": ["data"], "components": [...]}  ->  {"prompt": "..."}

use crate::meter::{Kind, Outcome};
use crate::options::Options;
use crate::{Api, Failure, RequestId};
use axum::body::Bytes;
use axum::extract::{Extension, State};
use axum::Json;
use morphscreen_core::{html, Parser};
use serde_json::{json, Value};
use std::sync::Arc;
use std::time::Instant;

pub async fn prompt(State(api): State<Arc<Api>>, headers: axum::http::HeaderMap, body: Result<Bytes, axum::extract::rejection::BytesRejection>) -> Result<Json<Value>, Failure> {
    let raw = crate::body(body)?;
    let input: Value = if raw.iter().all(u8::is_ascii_whitespace) { json!({}) } else { serde_json::from_slice(&raw).map_err(|e| Failure::bad("invalid_json", format!("the body is not JSON: {e}")))? };
    let Value::Object(o) = input else { return Err(Failure::bad("invalid_input", "the body is a JSON object")) };
    let opts = Options::read(Some(&o), "", &["text"])?;
    let kit = api.kit(&opts)?;
    api.admit(&headers, Kind::Render).await?;
    Ok(Json(json!({ "prompt": kit.prompt })))
}

pub async fn render(State(api): State<Arc<Api>>, Extension(RequestId(req)): Extension<RequestId>, headers: axum::http::HeaderMap, body: Result<Bytes, axum::extract::rejection::BytesRejection>) -> Result<Json<Value>, Failure> {
    let raw = crate::body(body)?;
    let input: Value = serde_json::from_slice(&raw).map_err(|e| Failure::bad("invalid_json", format!("the body is not JSON: {e}")))?;
    let Value::Object(o) = input else { return Err(Failure::bad("invalid_input", "the body is a JSON object")) };
    let Some(Value::String(text)) = o.get("text") else { return Err(Failure::bad("text_required", "text is the answer to draw, in our format")) };
    let opts = Options::read(Some(&o), "", &["html", "ops", "tree"])?;
    let kit = api.kit(&opts)?;
    // Counted as a render, apart from calls, within its fair-use limit.
    let admitted = api.admit(&headers, Kind::Render).await?;
    let t0 = Instant::now();
    let mut core = Parser::shared(kit.cat.clone());
    core.allow_images(&opts.hosts().iter().map(String::as_str).collect::<Vec<_>>());
    core.push(text);
    core.finish(false);
    let verdict = crate::pipeline::verdict(&core, false);
    let out = match opts.output {
        "ops" => json!({ "ops": core.take_ops().lines().filter_map(|l| serde_json::from_str::<Value>(l).ok()).collect::<Vec<_>>(), "morphscreen": verdict }),
        "tree" => json!({ "tree": serde_json::from_str::<Value>(&core.tree_json()).unwrap_or(Value::Null), "morphscreen": verdict }),
        _ => json!({ "html": html::render(&core), "morphscreen": verdict }),
    };
    if api.log {
        eprintln!("{req} render {} {}B {}ms valid={}", opts.output, text.len(), t0.elapsed().as_millis(), verdict["valid"]);
    }
    if let Some(a) = admitted {
        let request = if a.caller.debug { String::from_utf8_lossy(&raw).into_owned() } else { String::new() };
        let o = Outcome { endpoint: "render", model: "", outcome: "done", counted: true, valid: verdict["valid"].as_bool(), repaired: None, debug: Some((&request, "")), ..Outcome::default() };
        if let Err(e) = a.record(o).await {
            eprintln!("{req} metering: {e}");
        }
    }
    Ok(Json(out))
}
