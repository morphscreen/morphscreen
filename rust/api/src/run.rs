//! POST /v1/ui: one AG-UI run. The body is AG-UI's RunAgentInput; the answer
//! goes back as the model writes it, as TEXT_MESSAGE events over SSE, each
//! piece read by the core before it is sent.

use crate::source::{Piece, Source};
use crate::{new_id, quote, Api, Failure, RequestId};
use axum::body::{Body, Bytes};
use axum::extract::{Extension, State};
use axum::http::{header, StatusCode};
use axum::response::Response;
use morphscreen_core::agui::emit::Emitter;
use morphscreen_core::{Catalog, Parser};
use serde_json::Value;
use std::convert::Infallible;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::mpsc;

/// A comment line after this long without a piece, so proxies and the
/// reader's browser keep a quiet stream open.
pub const PING: Duration = Duration::from_secs(15);

/// What a run was asked for, read from RunAgentInput.
struct Ask {
    thread: String,
    run: String,
    model: String,
    packs: Vec<String>,
}

fn read(body: &[u8]) -> Result<Ask, Failure> {
    let input: Value = serde_json::from_slice(body).map_err(|e| Failure::bad("invalid_json", format!("the body is not JSON: {e}")))?;
    let Value::Object(o) = input else { return Err(Failure::bad("invalid_input", "the body is AG-UI's RunAgentInput, a JSON object")) };
    let id = |k: &str| match o.get(k) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) if !s.is_empty() && s.len() <= 200 => Ok(Some(s.clone())),
        _ => Err(Failure::bad("invalid_input", format!("{k} is a string of 1 to 200 characters"))),
    };
    let thread = id("threadId")?.unwrap_or_else(|| new_id("thread"));
    let run = id("runId")?.unwrap_or_else(|| new_id("run"));
    if !matches!(o.get("messages"), None | Some(Value::Null) | Some(Value::Array(_))) {
        return Err(Failure::bad("invalid_input", "messages is a list"));
    }
    let props = o.get("forwardedProps").unwrap_or(&Value::Null);
    let model = match props.get("model") {
        Some(Value::String(m)) if !m.is_empty() => m.clone(),
        _ => return Err(Failure::bad("model_required", "forwardedProps.model names the model to run")),
    };
    let packs = match props.get("packs") {
        None | Some(Value::Null) => Vec::new(),
        Some(Value::Array(a)) if a.len() <= 32 => a.iter().map(|p| p.as_str().map(String::from)).collect::<Option<Vec<_>>>().ok_or_else(|| Failure::bad("invalid_packs", "forwardedProps.packs is a list of pack names"))?,
        _ => return Err(Failure::bad("invalid_packs", "forwardedProps.packs is a list of pack names")),
    };
    Ok(Ask { thread, run, model, packs })
}

impl Api {
    /// The model a run asked for.
    fn source(&self, model: &str) -> Result<Source, Failure> {
        if let (Some(name), Some(replay)) = (model.strip_prefix("replay/"), &self.replay) {
            if let Some(p) = replay.play(name) {
                return Ok(Source::Replay(p));
            }
        }
        Err(Failure::new(StatusCode::NOT_FOUND, "model_not_found", format!("no model named {}", quote(model))))
    }
}

pub async fn ui(State(api): State<Arc<Api>>, Extension(RequestId(req)): Extension<RequestId>, body: Bytes) -> Result<Response, Failure> {
    let ask = read(&body)?;
    let cat = api.catalog(&ask.packs).map_err(|e| Failure::bad("unknown_pack", e))?;
    let source = api.source(&ask.model)?;
    let (tx, rx) = mpsc::channel::<Bytes>(64);
    tokio::spawn(stream(req, ask, cat, source, tx, api.log));
    let body = Body::from_stream(futures::stream::unfold(rx, |mut rx| async move { rx.recv().await.map(|b| (Ok::<_, Infallible>(b), rx)) }));
    Ok(Response::builder()
        .header(header::CONTENT_TYPE, "text/event-stream")
        .header(header::CACHE_CONTROL, "no-store")
        // Proxies that buffer (nginx) pass each event on at once.
        .header("x-accel-buffering", "no")
        .body(body)
        .unwrap())
}

/// The run itself: pieces from the source through the core, out as events,
/// until the source ends or the reader goes away.
async fn stream(req: String, ask: Ask, cat: Arc<Catalog>, mut source: Source, tx: mpsc::Sender<Bytes>, log: bool) {
    let t0 = Instant::now();
    let mut core = Parser::shared(cat);
    let mut events = Emitter::new(&ask.thread, &ask.run);
    let message = new_id("msg");
    let (mut bytes, mut truncated) = (0usize, false);
    let mut out = events.start();
    out.push_str(&events.text(&message, ""));
    let mut sent = tx.send(out.into()).await.is_ok();
    let outcome = loop {
        if !sent {
            break "gone";
        }
        let piece = tokio::select! {
            p = source.next() => p,
            _ = tokio::time::sleep(PING) => {
                sent = tx.send(Bytes::from_static(b": ping\n\n")).await.is_ok();
                continue;
            }
            _ = tx.closed() => break "gone",
        };
        match piece {
            Piece::Text(t) => {
                core.push(&t);
                let _ = core.take_ops();
                bytes += t.len();
                sent = tx.send(events.text(&message, &t).into()).await.is_ok();
            }
            Piece::End { truncated: cut } => {
                truncated = cut;
                core.finish(cut);
                let _ = tx.send(events.finish().into()).await;
                break if cut { "cut" } else { "done" };
            }
            Piece::Failed { message, code } => {
                truncated = true;
                core.finish(true);
                let _ = tx.send(events.error(&message, Some(code)).into()).await;
                break "failed";
            }
        }
    };
    if outcome == "gone" {
        core.finish(true);
        truncated = true;
    }
    if !log {
        return;
    }
    let v = core.verdict(truncated, 0, false);
    let classes: Vec<&str> = v.errs.iter().map(|(c, _)| c.as_str()).collect();
    eprintln!(
        "{req} run {} {} {bytes}B {}ms {outcome} valid={}{}",
        source.kind(),
        ask.model,
        t0.elapsed().as_millis(),
        v.complete,
        if classes.is_empty() { String::new() } else { format!(" errors={}", classes.join(",")) }
    );
}
