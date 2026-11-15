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
//!
//! The free plan's calls on our key are held two more ways (roadmap G7,
//! decided 2026-10-26), against accounts made by the dozen: a month's
//! budget, $3 while no one pays and $5 more for each account on a plan of
//! $45 a month or more, past which they pause until the month turns or a
//! new customer raises it; and at most a few free accounts a day on our key
//! from one network (a /24, or a /48), counted in memory under a hash that
//! changes with every start, so no address is ever kept.

use crate::meter::Admitted;
use crate::model::{Call, Route};
use crate::{quote, Failure};
use axum::http::{HeaderMap, StatusCode};
use serde_json::{json, Value};
use std::collections::hash_map::RandomState;
use std::collections::{HashMap, HashSet};
use std::hash::BuildHasher;
use std::net::IpAddr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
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

/// The free plan's month on our key: $3, and $5 more for each paying account.
pub const FREE_BUDGET: f64 = 3.0;
pub const FREE_BUDGET_PER_PAID: f64 = 5.0;
/// A paying account raises it when its plan is this many dollars a month or more.
pub const PAID_FROM: u32 = 45;
/// Free accounts a day that may run on our key from one network.
pub const FREE_ACCOUNTS_PER_NETWORK: usize = 3;

/// The free plan's budget for a month with `paid` paying accounts.
pub fn free_budget(paid: i64) -> f64 {
    FREE_BUDGET + FREE_BUDGET_PER_PAID * paid as f64
}

/// What holds the free plan's calls on our key, besides its own plan.
#[derive(Default)]
pub struct FreeGuard {
    /// This month's budget is spent (set by keep_free_budget).
    pub spent: AtomicBool,
    /// Today's free accounts on our key, by hashed network: (day, network -> accounts).
    networks: Mutex<(i64, HashMap<u64, HashSet<i64>>)>,
    hasher: RandomState,
}

impl FreeGuard {
    /// Lets `account` run on our key from `ip` today, unless its network
    /// already has its share of free accounts. This machine's own address
    /// (tests, a local run) isn't counted.
    pub fn network(&self, ip: IpAddr, account: i64) -> Result<(), Failure> {
        if ip.is_loopback() {
            return Ok(());
        }
        let net = match ip {
            IpAddr::V4(v4) => self.hasher.hash_one(&v4.octets()[..3]),
            IpAddr::V6(v6) => self.hasher.hash_one(&v6.segments()[..3]),
        };
        let day = crate::meter::now_secs() / 86_400;
        let mut n = self.networks.lock().unwrap();
        if n.0 != day {
            *n = (day, HashMap::new());
        }
        let accounts = n.1.entry(net).or_default();
        if accounts.contains(&account) || accounts.len() < FREE_ACCOUNTS_PER_NETWORK {
            accounts.insert(account);
            return Ok(());
        }
        Err(Failure::new(
            StatusCode::TOO_MANY_REQUESTS,
            "included_calls_network_limit",
            "free accounts on this network have had today's share of calls with the model included: send your own OpenRouter key, or move up a plan",
        ))
    }
}

/// Decides whose key runs `call`, and fits the call to ours when it's ours.
/// `admitted` is the caller's account when there is a database (no account,
/// no included model); `ip`, where the request came from.
pub fn payer(api: &crate::Api, headers: &HeaderMap, call: &mut Call, admitted: Option<&Admitted>, ip: IpAddr) -> Result<Payer, Failure> {
    let ours = api.included.as_deref();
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
    // Low on credit, or the free plan's budget spent: the free trial waits,
    // paying customers' calls go on.
    let free = a.plan().included.is_some();
    if free && (api.trial_paused.load(Ordering::Relaxed) || api.free.spent.load(Ordering::Relaxed)) {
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
    if free && a.caller.included_off {
        return Err(Failure::new(
            StatusCode::PAYMENT_REQUIRED,
            "included_calls_device",
            "another free account on this device already uses the calls with the model included: send your own OpenRouter key, or move up a plan",
        ));
    }
    if free {
        api.free.network(ip, a.caller.account)?;
    }
    fit(call);
    Ok(Payer::Ours(key.to_string()))
}

/// This month's spend on our key by free accounts, and the accounts paying
/// PAID_FROM dollars a month or more: through a subscription, not a plan the
/// admin gave, which pays nothing.
pub async fn free_spend(pool: &deadpool_postgres::Pool) -> Result<(f64, i64), String> {
    let c = pool.get().await.map_err(|e| e.to_string())?;
    let paying: Vec<&str> = crate::plans::PLANS.iter().filter(|p| p.usd_month >= PAID_FROM).map(|p| p.name).collect();
    let r = c
        .query_one(
            &format!(
                "SELECT (SELECT coalesce(sum(c.cost), 0)::float8 FROM calls c JOIN accounts a ON a.id = c.account_id
                         WHERE c.ours AND a.plan = 'free' AND c.at >= date_trunc('month', now() AT TIME ZONE 'utc') AT TIME ZONE 'utc'),
                        (SELECT count(*) FROM accounts a WHERE a.plan = ANY($1) AND NOT a.suspended AND {})",
                crate::accounts::BILLED
            ),
            &[&paying],
        )
        .await
        .map_err(crate::db::said)?;
    Ok((r.get(0), r.get(1)))
}

/// Looks at the free plan's spend on our key every minute: past its budget
/// the free trial pauses, said in the log, as an event and by mail to us,
/// and resumes when a new month or a new paying account makes room.
pub fn keep_free_budget(pool: deadpool_postgres::Pool, guard: Arc<FreeGuard>, mailer: Option<Arc<crate::mail::Mailer>>) {
    tokio::spawn(async move {
        loop {
            match free_spend(&pool).await {
                Ok((spent, paid)) => {
                    let budget = free_budget(paid);
                    let over = spent >= budget;
                    let was = guard.spent.swap(over, Ordering::Relaxed);
                    if was != over {
                        eprintln!("the free plan on our key {}: ${spent:.2} of its ${budget:.2} this month ({paid} paying)", if over { "pauses" } else { "resumes" });
                    }
                    // Said once each time it's crossed: spend only falls back with a new month or a new paying account.
                    if over && !was {
                        if let Ok(c) = pool.get().await {
                            let _ = crate::events::track(&c, crate::events::Event::FreeBudgetReached, crate::events::About::default(), json!({ "spent": spent, "budget": budget, "paying": paid })).await;
                        }
                        if let Some(m) = &mailer {
                            let text = format!("The free plan's calls with the model included have used ${spent:.2} of this month's ${budget:.2} on our OpenRouter key, so they're paused until the month starts again or a new paying customer raises the budget ($5 each). Calls on a customer's own key, and paid plans, go on.\n");
                            if let Err(e) = m.to_us("MorphScreen: the free plan's budget is spent", text).await {
                                eprintln!("mail: the free budget's alert: {e}");
                            }
                        }
                    }
                }
                Err(e) => eprintln!("free budget: {e}"),
            }
            tokio::time::sleep(Duration::from_secs(60)).await;
        }
    });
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
pub(crate) fn fit(call: &mut Call) {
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
    fn the_free_budget_is_three_dollars_and_five_more_for_each_paying_account() {
        assert_eq!((free_budget(0), free_budget(1), free_budget(4)), (3.0, 8.0, 23.0));
        let paying: Vec<&str> = crate::plans::PLANS.iter().filter(|p| p.usd_month >= PAID_FROM).map(|p| p.name).collect();
        assert_eq!(paying, ["build", "scale"], "every paid plan is $45 a month or more, monthly or yearly");
    }

    /// Three free accounts a day on our key from one network; the fourth is
    /// turned away, the three go on, another network has its own three, and
    /// this machine isn't counted.
    #[test]
    fn a_network_has_its_share_of_free_accounts() {
        let g = FreeGuard::default();
        let ip = |s: &str| s.parse::<IpAddr>().unwrap();
        for (account, at) in [(1, "203.0.113.5"), (2, "203.0.113.77"), (3, "203.0.113.200")] {
            assert!(g.network(ip(at), account).is_ok());
        }
        let f = g.network(ip("203.0.113.9"), 4).err().unwrap();
        assert_eq!((f.status.as_u16(), f.code), (429, "included_calls_network_limit"));
        assert!(g.network(ip("203.0.113.9"), 2).is_ok(), "one already counted goes on");
        assert!(g.network(ip("203.0.114.9"), 4).is_ok(), "the next /24 is another network");
        for account in 10..20 {
            assert!(g.network(ip("127.0.0.1"), account).is_ok());
        }
        for (account, at) in [(30, "2001:db8:1:a::1"), (31, "2001:db8:1:b::1"), (32, "2001:db8:1:c::1")] {
            assert!(g.network(ip(at), account).is_ok());
        }
        assert!(g.network(ip("2001:db8:1:ffff::9"), 33).is_err(), "a /48 is one network");
    }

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
