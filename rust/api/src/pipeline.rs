//! The run every model endpoint shares: the source's pieces read by the core
//! as they come, and the endpoint's encoder writing them out.

use crate::source::{Piece, Source, Upstream, Usage};
use axum::body::{Body, Bytes};
use axum::http::header;
use axum::response::Response;
use morphscreen_core::validate::Severity;
use morphscreen_core::Parser;
use serde_json::{json, Value};
use std::convert::Infallible;
use std::time::{Duration, Instant};
use tokio::sync::mpsc;

/// A comment line after this long without a piece, so proxies and the
/// reader's browser keep a quiet stream open.
pub const PING: Duration = Duration::from_secs(15);

/// What a run's log line says about it.
pub struct Run {
    pub req: String,
    pub endpoint: &'static str,
    pub model: String,
    pub log: bool,
}

/// How a source ended.
pub struct End {
    pub truncated: bool,
    pub usage: Option<Usage>,
}

/// Writes a run out, one piece at a time, in an endpoint's format. `up` is
/// what OpenRouter has said about the run so far (nothing for a recording).
pub trait Encoder: Send + 'static {
    /// Before the first piece.
    fn start(&mut self) -> String;
    /// A piece of the answer, and the ops the core made of it.
    fn piece(&mut self, text: &str, ops: &str, up: Option<&Upstream>) -> String;
    /// The model's reasoning: most formats leave it out.
    fn reasoning(&mut self, _text: &str, _up: Option<&Upstream>) -> String {
        String::new()
    }
    /// The source finished; `ops` close what was open.
    fn end(&mut self, core: &Parser, end: &End, ops: &str, up: Option<&Upstream>) -> String;
    /// The source failed.
    fn failed(&mut self, code: &str, message: &str, ops: &str, up: Option<&Upstream>) -> String;
}

/// The core's word on an answer, as every endpoint reports it.
pub fn verdict(core: &Parser, truncated: bool) -> Value {
    let v = core.verdict(truncated, 0, false);
    let diagnostics: Vec<Value> = core
        .diags
        .iter()
        .map(|d| json!({ "line": d.line, "class": d.cls, "detail": d.detail, "severity": if d.severity == Severity::Error { "error" } else { "note" } }))
        .collect();
    json!({ "valid": v.complete, "truncated": truncated, "components": v.n, "diagnostics": diagnostics })
}

/// A run streamed as server-sent events.
pub fn stream(run: Run, core: Parser, source: Source, enc: impl Encoder) -> Response {
    let (tx, rx) = mpsc::channel::<Bytes>(64);
    tokio::spawn(pump(run, core, source, enc, tx));
    let body = Body::from_stream(futures::stream::unfold(rx, |mut rx| async move { rx.recv().await.map(|b| (Ok::<_, Infallible>(b), rx)) }));
    Response::builder()
        .header(header::CONTENT_TYPE, "text/event-stream")
        .header(header::CACHE_CONTROL, "no-store")
        // Proxies that buffer (nginx) pass each event on at once.
        .header("x-accel-buffering", "no")
        .body(body)
        .unwrap()
}

async fn pump(run: Run, mut core: Parser, mut source: Source, mut enc: impl Encoder, tx: mpsc::Sender<Bytes>) {
    let t0 = Instant::now();
    let (mut bytes, mut truncated) = (0usize, false);
    let mut sent = tx.send(enc.start().into()).await.is_ok();
    let outcome = loop {
        if !sent {
            break "gone";
        }
        // One wait for the next piece, kept across keep-alives: only the
        // reader going away ends it part way.
        let piece = {
            let next = source.next();
            tokio::pin!(next);
            loop {
                tokio::select! {
                    p = &mut next => break Some(p),
                    _ = tokio::time::sleep(PING) => {
                        if tx.send(Bytes::from_static(b": ping\n\n")).await.is_err() {
                            break None;
                        }
                    }
                    _ = tx.closed() => break None,
                }
            }
        };
        let Some(piece) = piece else { break "gone" };
        match piece {
            Piece::Text(t) => {
                core.push(&t);
                bytes += t.len();
                let ops = core.take_ops();
                sent = tx.send(enc.piece(&t, &ops, source.upstream()).into()).await.is_ok();
            }
            Piece::Reasoning(t) => {
                let out = enc.reasoning(&t, source.upstream());
                if !out.is_empty() {
                    sent = tx.send(out.into()).await.is_ok();
                }
            }
            Piece::End { truncated: cut } => {
                truncated = cut;
                core.finish(cut);
                let ops = core.take_ops();
                let _ = tx.send(enc.end(&core, &End { truncated: cut, usage: source.usage() }, &ops, source.upstream()).into()).await;
                break if cut { "cut" } else { "done" };
            }
            Piece::Failed { message, code } => {
                truncated = true;
                core.finish(true);
                let ops = core.take_ops();
                let _ = tx.send(enc.failed(code, &message, &ops, source.upstream()).into()).await;
                break "failed";
            }
        }
    };
    if outcome == "gone" {
        truncated = true;
        core.finish(true);
    }
    log(&run, &source, bytes, t0, outcome, &core, truncated);
}

/// A run read to its end before anything is sent back.
pub struct Whole {
    pub text: String,
    pub reasoning: String,
    pub end: End,
    pub failed: Option<(&'static str, String)>,
    pub upstream: Option<Upstream>,
}

pub async fn collect(run: &Run, core: &mut Parser, mut source: Source) -> Whole {
    let t0 = Instant::now();
    let (mut text, mut reasoning) = (String::new(), String::new());
    let (end, failed) = loop {
        match source.next().await {
            Piece::Text(t) => {
                core.push(&t);
                let _ = core.take_ops();
                text.push_str(&t);
            }
            Piece::Reasoning(t) => reasoning.push_str(&t),
            Piece::End { truncated } => break (End { truncated, usage: source.usage() }, None),
            Piece::Failed { message, code } => break (End { truncated: true, usage: None }, Some((code, message))),
        }
    };
    core.finish(end.truncated);
    let _ = core.take_ops();
    let outcome = if failed.is_some() { "failed" } else if end.truncated { "cut" } else { "done" };
    log(run, &source, text.len(), t0, outcome, core, end.truncated);
    Whole { text, reasoning, end, failed, upstream: source.upstream().cloned() }
}

/// One line per run: never what was written, only how it went.
fn log(run: &Run, source: &Source, bytes: usize, t0: Instant, outcome: &str, core: &Parser, truncated: bool) {
    if !run.log {
        return;
    }
    let (kind, retries) = (source.kind(), source.upstream().map_or(0, |u| u.retries));
    let v = core.verdict(truncated, 0, false);
    let classes: Vec<&str> = v.errs.iter().map(|(c, _)| c.as_str()).collect();
    eprintln!(
        "{} {} {kind} {} {bytes}B {}ms {outcome}{} valid={}{}",
        run.req,
        run.endpoint,
        run.model,
        t0.elapsed().as_millis(),
        if retries > 0 { format!(" retries={retries}") } else { String::new() },
        v.complete,
        if classes.is_empty() { String::new() } else { format!(" errors={}", classes.join(",")) }
    );
}
