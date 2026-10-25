//! The model included on paid plans (roadmap P8, decided 2026-10-24). A call
//! that brings the customer's own OpenRouter key runs any model on it, as
//! ever. One that brings none runs on our key, held on the server only
//! (MORPHSCREEN_OPENROUTER_KEY): DeepSeek V4.1 Flash on Baidu, and when that
//! can't serve it, DeepSeek V4 Flash on Baidu, GMICloud or Relace (decided
//! 2026-10-26: V4.1 on Baidu was 45 of 46 valid on the benchmark's briefs
//! against V4's 90%, at about the same price, and Baidu is the only provider
//! with V4.1 at that price). Reasoning off, at most about 8,000 tokens of
//! conversation in and 4,000 out, only on providers that keep no prompts,
//! and no other model. OpenRouter
//! confirmed by email (2026-10-24) that this builds their service into our
//! product (their terms' section 5.1) rather than reselling access to models
//! (section 7). Free accounts get 100 such calls a month; paid plans, every
//! call. The key's balance is looked at every hour: under its reserve
//! ($3 unless set) the free trial pauses, so what's left keeps paying
//! customers' calls running until the account is topped up.

use crate::meter::Admitted;
use crate::model::{Call, Route};
use crate::{quote, Failure};
use axum::http::{HeaderMap, StatusCode};
use serde_json::{json, Value};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

/// The model a call on our key runs first, and the one it falls back to.
pub const MODEL: &str = "deepseek/deepseek-v4.1-flash";
pub const FALLBACK: &str = "deepseek/deepseek-v4-flash";
/// Tokens of the app's conversation a call on our key may send, counted at
/// about four characters a token.
pub const MAX_IN: usize = 8_000;
/// Tokens the model may write on our key.
pub const MAX_OUT: u64 = 4_000;
/// The providers each model runs on, in order: V4.1 only where it's cheap,
/// V4 on Baidu first, then the two measured in G4.
const FIRST: &[&str] = &["baidu"];
const THEN: &[&str] = &["baidu", "gmicloud", "relace"];

/// Whose OpenRouter key a call runs on.
#[derive(Clone)]
pub enum Payer {
    /// The customer's own key, from Authorization: any model.
    Theirs(String),
    /// Ours: the included model.
    Ours(String),
    /// No key: a recorded answer, which needs none, or a call that can't run.
    Nobody,
}

impl Payer {
    pub fn key(&self) -> &str {
        match self {
            Payer::Theirs(k) | Payer::Ours(k) => k,
            Payer::Nobody => "",
        }
    }

    pub fn ours(&self) -> bool {
        matches!(self, Payer::Ours(_))
    }
}

/// Decides whose key runs `call`, and fits the call to ours when it's ours.
/// `ours` is our key when the server has one; `admitted`, the caller's
/// account when there is a database (no account, no included model);
/// `trial_paused`, whether our key is down to its reserve.
pub fn payer(ours: Option<&str>, headers: &HeaderMap, call: &mut Call, admitted: Option<&Admitted>, trial_paused: bool) -> Result<Payer, Failure> {
    if call.model.starts_with("replay/") {
        return Ok(Payer::Nobody);
    }
    if let Some(key) = crate::bearer(headers) {
        return Ok(Payer::Theirs(key));
    }
    // No key of theirs and none of ours to use: Source::open says which is missing.
    let (Some(key), Some(a)) = (ours, admitted) else { return Ok(Payer::Nobody) };
    // Either name runs the included model, as it falls back.
    if ![MODEL, FALLBACK].contains(&call.model.trim_start_matches('~')) {
        return Err(Failure::bad("model_needs_your_key", format!("calls without your own OpenRouter key run {MODEL} (falling back to {FALLBACK}); to run {}, send your key as the Authorization header", quote(&call.model))));
    }
    // Low on credit: the free trial waits, paying customers' calls go on.
    if trial_paused && a.plan().included.is_some() {
        return Err(Failure::new(
            StatusCode::PAYMENT_REQUIRED,
            "included_calls_paused",
            "the free plan's calls with the model included are paused for now: send your own OpenRouter key, or move up a plan",
        ));
    }
    if !a.included_left() {
        return Err(Failure::new(
            StatusCode::PAYMENT_REQUIRED,
            "included_calls_used",
            format!("this month's {} calls with the model included are used: send your own OpenRouter key, or move up a plan", a.plan().included.unwrap_or(0)),
        ));
    }
    let chars: usize = call.messages.iter().skip(1).map(|m| content_chars(&m["content"])).sum();
    if chars > MAX_IN * 4 {
        return Err(Failure::new(
            StatusCode::PAYLOAD_TOO_LARGE,
            "conversation_too_long",
            format!("a call with the model included takes about {MAX_IN} tokens of conversation ({} characters); this one has {chars}: shorten it, or send your own OpenRouter key", MAX_IN * 4),
        ));
    }
    fit(call);
    Ok(Payer::Ours(key.to_string()))
}

/// The characters a message's content holds: text, or the text of its parts.
fn content_chars(c: &Value) -> usize {
    match c {
        Value::String(s) => s.chars().count(),
        Value::Array(parts) => parts.iter().map(|p| p["text"].as_str().map_or(0, |t| t.chars().count())).sum(),
        _ => 0,
    }
}

/// A call made to run on our key: the included model, reasoning off, its
/// answer at most MAX_OUT tokens, our providers that keep no prompts, and
/// our fallback in place of the app's. The app's other settings
/// (temperature and the like) go through.
fn fit(call: &mut Call) {
    call.model = MODEL.to_string();
    for k in ["models", "provider", "reasoning", "reasoning_effort", "include_reasoning", "max_completion_tokens"] {
        call.params.remove(k);
    }
    let out = call.params.get("max_tokens").and_then(Value::as_u64).map_or(MAX_OUT, |m| m.min(MAX_OUT));
    call.params.insert("max_tokens".into(), json!(out));
    call.params.insert("reasoning".into(), json!({ "effort": "none" }));
    call.params.insert("provider".into(), json!({ "order": FIRST, "allow_fallbacks": false, "data_collection": "deny" }));
    call.fallbacks = vec![Route { model: FALLBACK.to_string(), provider: json!({ "order": THEN, "ignore": ["streamlake"], "data_collection": "deny" }) }];
}

/// What's left on an OpenRouter account, in dollars, from its /credits.
async fn balance(http: &reqwest::Client, base: &str, key: &str) -> Result<f64, String> {
    let r = http.get(format!("{base}/credits")).bearer_auth(key).send().await.map_err(|e| e.to_string())?;
    if !r.status().is_success() {
        return Err(format!("OpenRouter said {}", r.status()));
    }
    let v: Value = r.json().await.map_err(|e| e.to_string())?;
    let total = v["data"]["total_credits"].as_f64().ok_or("no total_credits")?;
    let used = v["data"]["total_usage"].as_f64().ok_or("no total_usage")?;
    Ok(total - used)
}

/// Looks at our key's balance every hour, for as long as the server runs; under
/// `alert` dollars it says so in the log and as a credit_low event, at most
/// once a day, so it's topped up before calls on it stop; under `reserve` it
/// sets `trial_paused`, and clears it once the balance is back above.
pub fn keep_watch(base: String, key: String, alert: f64, reserve: f64, trial_paused: Arc<AtomicBool>, pool: Option<deadpool_postgres::Pool>) {
    tokio::spawn(async move {
        let http = reqwest::Client::new();
        let mut said: Option<std::time::Instant> = None;
        loop {
            let left = balance(&http, &base, &key).await;
            if let Ok(left) = left {
                let low = left < reserve;
                if trial_paused.swap(low, Ordering::Relaxed) != low {
                    eprintln!("the free trial on our key {}: ${left:.2} left (the reserve is ${reserve:.2})", if low { "pauses" } else { "resumes" });
                }
            }
            match left {
                Ok(left) if left < alert && said.is_none_or(|t| t.elapsed() > Duration::from_secs(86_400)) => {
                    said = Some(std::time::Instant::now());
                    eprintln!("credit low: ${left:.2} left on our OpenRouter key (the warning is at ${alert:.2})");
                    if let Some(pool) = &pool {
                        if let Ok(c) = pool.get().await {
                            let _ = crate::events::track(&c, crate::events::Event::CreditLow, crate::events::About::default(), json!({ "left": left, "alert": alert })).await;
                        }
                    }
                }
                Ok(_) => {}
                Err(e) => eprintln!("credit check: {e}"),
            }
            tokio::time::sleep(Duration::from_secs(3600)).await;
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Map;

    #[test]
    fn a_call_on_our_key_runs_the_included_model_within_its_limits() {
        let mut params = Map::new();
        params.insert("max_tokens".into(), json!(9_000));
        params.insert("temperature".into(), json!(0.3));
        params.insert("reasoning".into(), json!({ "effort": "high" }));
        params.insert("models".into(), json!(["openai/gpt-x"]));
        params.insert("provider".into(), json!({ "order": ["x"] }));
        let mut call = Call { model: "~deepseek/deepseek-v4-flash".into(), messages: Vec::new(), params, blank_retry: true, fallbacks: Vec::new() };
        fit(&mut call);
        assert_eq!(call.model, MODEL, "V4.1 first, whichever name the app used");
        assert_eq!(call.params["max_tokens"], json!(4_000), "the app's 9,000 capped");
        assert_eq!(call.params["temperature"], json!(0.3), "the app's own settings go through");
        assert_eq!(call.params["reasoning"], json!({ "effort": "none" }));
        assert!(call.params.get("models").is_none(), "no fallback of the app's on our key");
        assert_eq!(call.params["provider"], json!({ "order": ["baidu"], "allow_fallbacks": false, "data_collection": "deny" }), "V4.1 on Baidu only");
        assert_eq!(call.fallbacks, [Route { model: FALLBACK.into(), provider: json!({ "order": ["baidu", "gmicloud", "relace"], "ignore": ["streamlake"], "data_collection": "deny" }) }], "then V4 on Baidu and the rest");
    }
}
