//! The run every model endpoint shares: the source's pieces read by the core
//! as they come, and the endpoint's encoder writing them out.

use crate::meter::{Outcome, Quality};
use crate::photos::Photos;
use crate::repair::{Repairer, Report};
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

/// What a run's log line says about it, and the request it is counted as.
pub struct Run {
    pub req: String,
    pub endpoint: &'static str,
    pub model: String,
    /// The system prompt's version, for the call's line.
    pub prompt: Option<String>,
    /// It runs on our key (the included model), for the call's line.
    pub ours: bool,
    pub log: bool,
    /// The request as it was let in, when there is a database; with the
    /// request's body, kept only for a project that opted into debug logs.
    pub billing: Option<(crate::meter::Admitted, String)>,
    /// A playground run's share of the day, settled with what it cost (playground.rs).
    pub ticket: Option<crate::playground::Ticket>,
}

/// Counts the run: an answer that came back (finished or cut off) counts;
/// one turned down, failed or left by its reader doesn't. On our key a run
/// its reader left once the answer had started does: we paid for it, and
/// hanging up just before the end mustn't make the included model free.
async fn bill(mut run: Run, outcome: &str, answer: &str, valid: bool, repaired: Option<bool>, quality: Quality, cost: Option<f64>) {
    if let Some(t) = run.ticket.take() {
        t.settle(cost);
    }
    let Some((admitted, request)) = run.billing else { return };
    let counted = matches!(outcome, "done" | "cut") || (outcome == "gone" && run.ours && !answer.is_empty());
    let o = Outcome {
        endpoint: run.endpoint,
        model: &run.model,
        outcome,
        counted,
        valid: Some(valid),
        repaired,
        debug: Some((&request, answer)),
        quality,
        ours: run.ours,
        cost,
    };
    if let Err(e) = admitted.record(o).await {
        eprintln!("{} metering: {e}", run.req);
    }
}

/// What the model's own answer was like, for the call's line: `ended` when
/// it came to an end (finished or cut off), not when it failed or the reader left.
fn quality(run: &Run, core: &Parser, truncated: bool, ended: bool, rounds: Option<i16>, source: &Source, first: Option<Instant>) -> Quality {
    let errors = || {
        let list: Vec<Value> = core
            .diags
            .iter()
            .filter(|d| d.severity == Severity::Error)
            .map(|d| {
                let component = core.nodes.iter().find(|n| n.component && n.line == d.line && !n.written.starts_with('#')).map(|n| n.written.clone());
                json!({ "component": component, "class": d.cls })
            })
            .collect();
        Value::Array(list)
    };
    Quality {
        prompt: run.prompt.clone(),
        answered_by: source.upstream().and_then(|u| u.model.clone()),
        model_valid: ended.then(|| core.verdict(truncated, 0, false).complete),
        model_errors: ended.then(errors),
        repair_rounds: rounds,
        first,
    }
}

/// What the model charged for a call, its answer and its repair together, in
/// dollars, as OpenRouter reported it.
fn cost(end: &End) -> Option<f64> {
    let answer = end.usage.as_ref().and_then(|u| u.cost);
    let repair = end.repair.as_ref().and_then(|r| r.usage.as_ref()).and_then(|u| u.cost);
    match (answer, repair) {
        (None, None) => None,
        (a, r) => Some(a.unwrap_or(0.0) + r.unwrap_or(0.0)),
    }
}

/// How a source ended, and the repair that followed, if one was needed.
pub struct End {
    pub truncated: bool,
    pub usage: Option<Usage>,
    pub repair: Option<Report>,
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
    /// The answer streamed with `errors` and a repair starts: the app can say
    /// so while it runs (it can take a few rounds, up to the repair's limit).
    fn repairing(&mut self, _errors: usize, _up: Option<&Upstream>) -> String {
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

/// A run streamed as server-sent events; `repair`, when there's a model to ask.
pub fn stream(run: Run, core: Parser, source: Source, photos: Option<Photos>, enc: impl Encoder, repair: Option<Repairer>) -> Response {
    let (tx, rx) = mpsc::channel::<Bytes>(64);
    tokio::spawn(pump(run, core, source, photos, enc, tx, repair));
    let body = Body::from_stream(futures::stream::unfold(rx, |mut rx| async move { rx.recv().await.map(|b| (Ok::<_, Infallible>(b), rx)) }));
    Response::builder()
        .header(header::CONTENT_TYPE, "text/event-stream")
        .header(header::CACHE_CONTROL, "no-store")
        // Proxies that buffer (nginx) pass each event on at once.
        .header("x-accel-buffering", "no")
        .body(body)
        .unwrap()
}

/// Waits for `fut`, with a keep-alive to the reader every so often; None
/// when the reader has gone (and `fut` is dropped with it).
async fn held<F: std::future::Future>(fut: F, tx: &mpsc::Sender<Bytes>) -> Option<F::Output> {
    tokio::pin!(fut);
    loop {
        tokio::select! {
            v = &mut fut => return Some(v),
            _ = tokio::time::sleep(PING) => {
                if tx.send(Bytes::from_static(b": ping\n\n")).await.is_err() {
                    return None;
                }
            }
            _ = tx.closed() => return None,
        }
    }
}

/// The source's next piece, with its photo requests filled when there's a media service.
async fn next(source: &mut Source, photos: &mut Option<Photos>) -> Piece {
    match photos {
        Some(p) => p.next(source).await,
        None => source.next().await,
    }
}

async fn pump(run: Run, mut core: Parser, mut source: Source, mut photos: Option<Photos>, mut enc: impl Encoder, tx: mpsc::Sender<Bytes>, repair: Option<Repairer>) {
    let t0 = Instant::now();
    let mut truncated = false;
    let mut text = String::new();
    let mut finished: Option<(String, bool, Option<bool>)> = None;
    // When the core could first draw a component; the repair's rounds; what it cost.
    let (mut first, mut rounds, mut spent) = (None, None, None);
    let mut sent = tx.send(enc.start().into()).await.is_ok();
    let outcome = loop {
        if !sent {
            break "gone";
        }
        // One wait for the next piece, kept across keep-alives: only the
        // reader going away ends it part way.
        let Some(piece) = held(next(&mut source, &mut photos), &tx).await else { break "gone" };
        match piece {
            Piece::Text(t) => {
                core.push(&t);
                text.push_str(&t);
                if first.is_none() && core.nodes.iter().any(|n| n.component) {
                    first = Some(Instant::now());
                }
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
                // A cut answer is left as it is: finishing it is more than a repair.
                let report = match (&repair, cut) {
                    (Some(r), false) => {
                        let errors = crate::repair::errors(&core).len();
                        if errors > 0 && core.had_text {
                            let _ = tx.send(enc.repairing(errors, source.upstream()).into()).await;
                        }
                        match held(r.run(&text, &core), &tx).await {
                            Some(report) => report,
                            None => break "gone",
                        }
                    }
                    _ => None,
                };
                let end = End { truncated: cut, usage: source.usage(), repair: report };
                rounds = end.repair.as_ref().map(|r| r.rounds as i16);
                spent = cost(&end);
                let _ = tx.send(enc.end(&core, &end, &ops, source.upstream()).into()).await;
                finished = Some(delivered(&text, &core, &end));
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
    log(&run, &source, text.len(), t0, outcome, &core, truncated);
    let q = quality(&run, &core, truncated, finished.is_some(), rounds, &source, first);
    let (answer, valid, repaired) = finished.unwrap_or_else(|| (text.clone(), false, None));
    // A stream that failed or was left part way still cost what it used.
    let spent = spent.or_else(|| source.usage().and_then(|u| u.cost));
    bill(run, outcome, &answer, valid, repaired, q, spent).await;
}

/// What the reader got: the answer (repaired, when a repair was kept),
/// whether the core finds it valid, and whether it was repaired.
fn delivered(text: &str, core: &Parser, end: &End) -> (String, bool, Option<bool>) {
    let fixed = end.repair.as_ref().and_then(|r| r.fixed.as_ref());
    let answer = fixed.map_or_else(|| text.to_string(), |f| f.text.clone());
    let valid = fixed.map_or_else(|| core.verdict(end.truncated, 0, false).complete, |f| f.core.verdict(false, 0, false).complete);
    (answer, valid, end.repair.as_ref().map(|r| r.fixed.is_some()))
}

/// A run read to its end before anything is sent back.
pub struct Whole {
    pub text: String,
    pub reasoning: String,
    pub end: End,
    pub failed: Option<(&'static str, String)>,
    pub upstream: Option<Upstream>,
}

pub async fn collect(run: Run, core: &mut Parser, mut source: Source, mut photos: Option<Photos>, repair: Option<&Repairer>) -> Whole {
    let t0 = Instant::now();
    let (mut text, mut reasoning) = (String::new(), String::new());
    let (end, failed) = loop {
        match next(&mut source, &mut photos).await {
            Piece::Text(t) => {
                core.push(&t);
                let _ = core.take_ops();
                text.push_str(&t);
            }
            Piece::Reasoning(t) => reasoning.push_str(&t),
            Piece::End { truncated } => break (End { truncated, usage: source.usage(), repair: None }, None),
            Piece::Failed { message, code } => break (End { truncated: true, usage: None, repair: None }, Some((code, message))),
        }
    };
    core.finish(end.truncated);
    let _ = core.take_ops();
    let mut end = end;
    if let (Some(r), false, None) = (repair, end.truncated, &failed) {
        end.repair = r.run(&text, core).await;
    }
    let outcome = if failed.is_some() { "failed" } else if end.truncated { "cut" } else { "done" };
    log(&run, &source, text.len(), t0, outcome, core, end.truncated);
    // Read whole, an answer's first component reaches nobody early: no time to it.
    let rounds = end.repair.as_ref().map(|r| r.rounds as i16);
    let q = quality(&run, core, end.truncated, failed.is_none(), rounds, &source, None);
    let (answer, valid, repaired) = if failed.is_some() { (text.clone(), false, None) } else { delivered(&text, core, &end) };
    bill(run, outcome, &answer, valid, repaired, q, cost(&end)).await;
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
        "{} {} {kind} {} {bytes}B {}ms {outcome}{}{}{} valid={}{}",
        run.req,
        run.endpoint,
        run.model,
        t0.elapsed().as_millis(),
        if retries > 0 { format!(" retries={retries}") } else { String::new() },
        if source.upstream().is_some_and(|u| u.fresh) { " fresh-try" } else { "" },
        match source.upstream().map_or(0, |u| u.fell_back) {
            0 => String::new(),
            n => format!(" fell-back={n}"),
        },
        v.complete,
        if classes.is_empty() { String::new() } else { format!(" errors={}", classes.join(",")) }
    );
}
