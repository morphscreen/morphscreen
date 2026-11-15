//! The playground (decided 2026-11-15): anyone types a prompt at
//! morphscreen.com/try and sees the answer drawn, with no account.
//!
//!   POST /v1/playground          an AG-UI run, as /v1/ui streams it
//!   GET  /v1/playground/status   {open, left, resets_at}: whether a prompt can go today
//!
//! It runs the model included on paid plans on our key (included.rs), with
//! every pack, no photos and repair on, held four ways:
//!
//! - $0.50 a UTC day on our key for every visitor together. Past it, or with
//!   our key down to its reserve, the answer is "Today's free quota is full"
//!   until midnight UTC. The day's spend is kept in playground_days, so a
//!   restart doesn't start it over.
//! - 5 prompts a day from one address (an IPv4 address, or an IPv6 /64),
//!   counted in memory under a hash that changes with every start: no
//!   address is ever kept.
//! - 4 runs at once.
//! - A prompt of at most 1,000 characters, a conversation of at most 12
//!   messages and 12,000 characters, an answer of at most 3,000 tokens, and
//!   only what a reader writes (no system messages, no files, no tools).
//!
//! A run is held against the budget at HOLD dollars until OpenRouter says
//! what it cost (its answer and any repair together); a run that never
//! started costs nothing and gives the visitor's prompt back.

use crate::included::{Payer, MODEL};
use crate::model::Call;
use crate::options::Options;
use crate::pipeline::{self, Run};
use crate::repair::Repairer;
use crate::source::Source;
use crate::{new_id, Api, Client, Failure, RequestId};
use axum::body::Bytes;
use axum::extract::{Extension, State};
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use morphscreen_core::Parser;
use serde_json::{json, Value};
use std::collections::hash_map::RandomState;
use std::collections::HashMap;
use std::hash::BuildHasher;
use std::net::IpAddr;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};

/// Dollars a UTC day on our key, for every visitor together.
pub const BUDGET: f64 = 0.50;
/// Prompts a day from one address.
pub const PER_VISITOR: u32 = 5;
/// Runs at once.
pub const AT_ONCE: usize = 4;
/// Characters in a prompt, and in the whole conversation; messages in it.
pub const MAX_PROMPT: usize = 1_000;
pub const MAX_CONVERSATION: usize = 12_000;
pub const MAX_MESSAGES: usize = 12;
/// Tokens the model may write.
pub const MAX_OUT: u64 = 3_000;
/// What a run is held at against the budget until its cost is known, and
/// what it counts as when OpenRouter never says: well above a run's usual
/// cost (about a tenth of a cent), so the day can't go over.
pub const HOLD: f64 = 0.01;

/// What `ip` counts as: the address, or its /64.
fn visitor(hasher: &RandomState, ip: IpAddr) -> u64 {
    match ip {
        IpAddr::V4(v4) => hasher.hash_one(v4.octets()),
        IpAddr::V6(v6) => hasher.hash_one(&v6.segments()[..4]),
    }
}

fn today() -> i64 {
    crate::meter::now_secs() / 86_400
}

/// Seconds until midnight UTC, when the day's budget and prompts start over.
fn until_midnight() -> i64 {
    86_400 - crate::meter::now_secs() % 86_400
}

#[derive(Default)]
struct Day {
    day: i64,
    /// Dollars spent today, as OpenRouter reported them.
    spent: f64,
    /// Dollars held for the runs still going.
    held: f64,
    running: usize,
    /// Today's prompts by visitor.
    prompts: HashMap<u64, u32>,
}

impl Day {
    /// The same day, or a new one started over.
    fn roll(&mut self) {
        let d = today();
        if self.day != d {
            *self = Day { day: d, ..Day::default() };
        }
    }
}

pub struct Playground {
    pool: Option<deadpool_postgres::Pool>,
    day: Mutex<Day>,
    hasher: RandomState,
    pub budget: f64,
    pub per_visitor: u32,
    pub at_once: usize,
}

/// A run let in: its share of the day, given back when it ends.
pub struct Ticket {
    pg: Arc<Playground>,
    visitor: u64,
    day: i64,
    settled: bool,
}

/// How the playground stands for one visitor.
pub struct Standing {
    pub open: bool,
    pub left: u32,
}

impl Playground {
    pub fn new(pool: Option<deadpool_postgres::Pool>) -> Playground {
        Playground { pool, day: Mutex::new(Day { day: today(), ..Day::default() }), hasher: RandomState::new(), budget: BUDGET, per_visitor: PER_VISITOR, at_once: AT_ONCE }
    }

    /// Today's spend so far, from the database: after a restart the day
    /// goes on where it was.
    pub async fn load(&self) -> Result<(), String> {
        let Some(pool) = &self.pool else { return Ok(()) };
        let c = pool.get().await.map_err(|e| e.to_string())?;
        let row = c.query_opt("SELECT cost FROM playground_days WHERE day = (now() AT TIME ZONE 'utc')::date", &[]).await.map_err(crate::db::said)?;
        let mut d = self.day.lock().unwrap();
        d.roll();
        d.spent = d.spent.max(row.map_or(0.0, |r| r.get::<_, f64>(0)));
        Ok(())
    }

    /// Whether `ip` can send a prompt now, and how many it has left today.
    pub fn standing(&self, ip: IpAddr) -> Standing {
        let v = visitor(&self.hasher, ip);
        let mut d = self.day.lock().unwrap();
        d.roll();
        let open = d.spent + d.held + HOLD <= self.budget;
        let used = d.prompts.get(&v).copied().unwrap_or(0);
        Standing { open, left: self.per_visitor.saturating_sub(used) }
    }

    /// Lets a prompt from `ip` in, or says why not.
    pub fn admit(self: &Arc<Self>, ip: IpAddr) -> Result<Ticket, Failure> {
        let v = visitor(&self.hasher, ip);
        let mut d = self.day.lock().unwrap();
        d.roll();
        if d.spent + d.held + HOLD > self.budget {
            return Err(full());
        }
        let used = d.prompts.get(&v).copied().unwrap_or(0);
        if used >= self.per_visitor {
            let mut f = Failure::new(
                StatusCode::TOO_MANY_REQUESTS,
                "playground_prompts_used",
                format!("You've had today's {} free prompts. Sign up free to keep going: 100 calls a month with the model included, no card.", self.per_visitor),
            );
            f.retry_after = Some(until_midnight().to_string());
            return Err(f);
        }
        if d.running >= self.at_once {
            let mut f = Failure::new(StatusCode::TOO_MANY_REQUESTS, "playground_busy", "A few people are trying it right now. Try again in a moment.");
            f.retry_after = Some("10".into());
            return Err(f);
        }
        d.prompts.insert(v, used + 1);
        d.running += 1;
        d.held += HOLD;
        Ok(Ticket { pg: self.clone(), visitor: v, day: d.day, settled: false })
    }
}

/// The day's budget is spent, or our key is down to its reserve.
fn full() -> Failure {
    let mut f = Failure::new(StatusCode::TOO_MANY_REQUESTS, "playground_full", "Today's free quota is full. It opens again at midnight UTC, or sign up free for 100 calls a month with the model included, no card.");
    f.retry_after = Some(until_midnight().to_string());
    f
}

impl Ticket {
    /// The run ended: what it cost (HOLD when OpenRouter didn't say) joins the day's spend.
    pub fn settle(mut self, cost: Option<f64>) {
        self.settled = true;
        let cost = cost.filter(|c| c.is_finite() && *c >= 0.0).unwrap_or(HOLD);
        {
            let mut d = self.pg.day.lock().unwrap();
            if d.day == self.day {
                d.running = d.running.saturating_sub(1);
                d.held = (d.held - HOLD).max(0.0);
                d.spent += cost;
            }
        }
        let Some(pool) = self.pg.pool.clone() else { return };
        tokio::spawn(async move {
            let saved = async {
                let c = pool.get().await.map_err(|e| e.to_string())?;
                c.execute(
                    "INSERT INTO playground_days (day, runs, cost) VALUES ((now() AT TIME ZONE 'utc')::date, 1, $1)
                     ON CONFLICT (day) DO UPDATE SET runs = playground_days.runs + 1, cost = playground_days.cost + $1",
                    &[&cost],
                )
                .await
                .map_err(crate::db::said)
            };
            if let Err(e) = saved.await {
                eprintln!("playground: the day's spend: {e}");
            }
        });
    }
}

impl Drop for Ticket {
    /// A run that never started: nothing spent, and the visitor's prompt back.
    fn drop(&mut self) {
        if self.settled {
            return;
        }
        let mut d = self.pg.day.lock().unwrap();
        if d.day == self.day {
            d.running = d.running.saturating_sub(1);
            d.held = (d.held - HOLD).max(0.0);
            if let Some(n) = d.prompts.get_mut(&self.visitor) {
                *n = n.saturating_sub(1);
            }
        }
    }
}

fn unavailable() -> Failure {
    Failure::new(StatusCode::SERVICE_UNAVAILABLE, "playground_unavailable", "The playground isn't open on this server.")
}

/// The conversation as a reader wrote it, or why it can't run: only what a
/// reader and the answers wrote, in text, within the playground's limits.
pub fn conversation(input: &Value) -> Result<Vec<Value>, Failure> {
    let Some(o) = input.as_object() else { return Err(Failure::bad("invalid_input", "the body is AG-UI's RunAgentInput, a JSON object")) };
    if o.get("tools").and_then(Value::as_array).is_some_and(|t| !t.is_empty()) {
        return Err(Failure::bad("unsupported_parameter", "the playground takes no tools"));
    }
    let messages = match o.get("messages") {
        Some(Value::Array(m)) if !m.is_empty() => m,
        _ => return Err(Failure::bad("invalid_input", "messages is a list with the prompt last")),
    };
    if messages.len() > MAX_MESSAGES {
        return Err(Failure::new(StatusCode::PAYLOAD_TOO_LARGE, "conversation_too_long", "This conversation is as long as the playground goes. Start a new one."));
    }
    let mut total = 0;
    let mut out = Vec::with_capacity(messages.len());
    for (i, m) in messages.iter().enumerate() {
        let role = m["role"].as_str().unwrap_or("");
        if role != "user" && role != "assistant" {
            return Err(Failure::bad("invalid_messages", format!("messages[{i}]: the playground takes what a reader and the answers wrote, not {}", crate::quote(role))));
        }
        let text = match &m["content"] {
            Value::String(s) => s.clone(),
            Value::Array(parts) if parts.iter().all(|p| p["type"] == "text") => parts.iter().filter_map(|p| p["text"].as_str()).collect::<Vec<_>>().join("\n"),
            _ => return Err(Failure::bad("invalid_messages", format!("messages[{i}]: the playground takes text only"))),
        };
        total += text.chars().count();
        let mut clean = json!({ "role": role, "content": text });
        if let Some(id) = m["id"].as_str() {
            clean["id"] = json!(id);
        }
        out.push(clean);
    }
    let last = out.last().unwrap();
    if last["role"] != "user" {
        return Err(Failure::bad("invalid_input", "the last message is the reader's prompt"));
    }
    let prompt = last["content"].as_str().unwrap_or("");
    if prompt.trim().is_empty() {
        return Err(Failure::bad("invalid_input", "the prompt is empty"));
    }
    if prompt.chars().count() > MAX_PROMPT {
        return Err(Failure::new(StatusCode::PAYLOAD_TOO_LARGE, "prompt_too_long", format!("A prompt here is at most {MAX_PROMPT} characters.")));
    }
    if total > MAX_CONVERSATION {
        return Err(Failure::new(StatusCode::PAYLOAD_TOO_LARGE, "conversation_too_long", "This conversation is as long as the playground goes. Start a new one."));
    }
    Ok(out)
}

/// POST /v1/playground
pub async fn run(State(api): State<Arc<Api>>, Extension(RequestId(req)): Extension<RequestId>, Extension(Client(client)): Extension<Client>, headers: HeaderMap, body: Result<Bytes, axum::extract::rejection::BytesRejection>) -> Result<Response, Failure> {
    let (Some(pg), Some(key)) = (api.playground.clone(), api.included.clone()) else { return Err(unavailable()) };
    let raw = crate::body(body)?;
    let input: Value = serde_json::from_slice(&raw).map_err(|e| Failure::bad("invalid_json", format!("the body is not JSON: {e}")))?;
    let messages = conversation(&input)?;
    let id = |k: &str| input[k].as_str().filter(|s| !s.is_empty() && s.len() <= 200).map(String::from);
    let (thread, run_id) = (id("threadId").unwrap_or_else(|| new_id("thread")), id("runId").unwrap_or_else(|| new_id("run")));
    // Our key down to its reserve: paying customers' calls come first.
    if api.trial_paused.load(Ordering::Relaxed) {
        return Err(full());
    }
    let ticket = pg.admit(client)?;
    let opts = Options::read(None, "forwardedProps", &["agui"])?;
    let kit = api.kit(&opts)?;
    let mut call = Call::agui(MODEL, &crate::model::with_pictures(crate::model::with_today(&kit.prompt), false, &[], &[]), &messages)?;
    call.blank_retry = true;
    call.params.insert("max_tokens".into(), json!(MAX_OUT));
    crate::included::fit(&mut call);
    let payer = Payer::Ours(key);
    // A run that can't start drops its ticket: nothing spent, the prompt given back.
    let source = Source::open(&api, &call, &headers, &payer).await?;
    let core = Parser::shared(kit.cat.clone());
    let repairer = Repairer { api: api.clone(), call: call.clone(), headers: headers.clone(), payer: payer.clone(), kit: kit.clone(), req: req.clone() };
    let run = Run { req, endpoint: "playground", model: call.model.clone(), prompt: Some(kit.version.clone()), ours: true, log: api.log, billing: None, ticket: Some(ticket) };
    Ok(pipeline::stream(run, core, source, None, crate::ui::Agui::new(&thread, &run_id, messages), Some(repairer)))
}

/// GET /v1/playground/status
pub async fn status(State(api): State<Arc<Api>>, Extension(Client(client)): Extension<Client>) -> Response {
    let Some(pg) = api.playground.clone().filter(|_| api.included.is_some()) else { return unavailable().into_response() };
    let s = pg.standing(client);
    let open = s.open && !api.trial_paused.load(Ordering::Relaxed);
    let resets = (crate::meter::now_secs() + until_midnight()) as u64;
    let resets_at = midnight_iso(resets);
    ([(header::CACHE_CONTROL, "no-store")], Json(json!({ "open": open, "left": s.left, "resets_at": resets_at }))).into_response()
}

/// The UTC midnight starting the day `secs` falls in, in ISO 8601.
fn midnight_iso(secs: u64) -> String {
    let days = (secs / 86_400) as i64;
    // Howard Hinnant's days-to-civil.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    format!("{y:04}-{m:02}-{d:02}T00:00:00Z")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pg(budget: f64, per_visitor: u32, at_once: usize) -> Arc<Playground> {
        let mut p = Playground::new(None);
        p.budget = budget;
        p.per_visitor = per_visitor;
        p.at_once = at_once;
        Arc::new(p)
    }

    fn ip(s: &str) -> IpAddr {
        s.parse().unwrap()
    }

    #[test]
    fn a_visitor_has_five_prompts_a_day_and_an_ipv6_64_is_one_visitor() {
        let p = pg(10.0, 5, 100);
        for _ in 0..5 {
            p.admit(ip("203.0.113.5")).unwrap().settle(Some(0.001));
        }
        let f = p.admit(ip("203.0.113.5")).err().unwrap();
        assert_eq!((f.status.as_u16(), f.code), (429, "playground_prompts_used"));
        assert!(f.retry_after.is_some(), "it says when the day starts over");
        assert!(p.admit(ip("203.0.113.6")).is_ok(), "the next address is another visitor");
        assert_eq!(p.standing(ip("203.0.113.5")).left, 0);
        for _ in 0..5 {
            p.admit(ip("2001:db8:1:2::1")).unwrap().settle(Some(0.001));
        }
        assert!(p.admit(ip("2001:db8:1:2:ffff::9")).is_err(), "a /64 is one visitor");
        assert!(p.admit(ip("2001:db8:1:3::1")).is_ok());
    }

    #[test]
    fn past_the_days_budget_the_quota_is_full_for_everyone() {
        let p = pg(0.055, 100, 100);
        // Four runs at a cent each, then one held: 0.04 spent and 0.01 held leave no room for another hold.
        for i in 0..4 {
            p.admit(ip(&format!("198.51.100.{i}"))).unwrap().settle(Some(0.01));
        }
        let held = p.admit(ip("198.51.100.50")).unwrap();
        let f = p.admit(ip("198.51.100.60")).err().unwrap();
        assert_eq!((f.status.as_u16(), f.code), (429, "playground_full"));
        assert!(f.message.starts_with("Today's free quota is full"));
        assert!(!p.standing(ip("198.51.100.61")).open);
        // The held run costs less than its hold, so there's room again.
        held.settle(Some(0.002));
        assert!(p.standing(ip("198.51.100.61")).open);
    }

    #[test]
    fn a_run_whose_cost_isnt_known_counts_as_its_hold() {
        let p = pg(0.025, 100, 100);
        p.admit(ip("192.0.2.1")).unwrap().settle(None);
        p.admit(ip("192.0.2.2")).unwrap().settle(None);
        assert!(p.admit(ip("192.0.2.3")).is_err(), "two unknown runs held at a cent each leave no room for a third");
    }

    #[test]
    fn a_run_that_never_started_gives_its_prompt_back_and_costs_nothing() {
        let p = pg(0.015, 1, 100);
        drop(p.admit(ip("192.0.2.9")).unwrap());
        let t = p.admit(ip("192.0.2.9")).expect("the prompt came back");
        assert!(p.admit(ip("192.0.2.10")).is_err(), "one held at a time within this budget");
        t.settle(Some(0.0));
        assert!(p.admit(ip("192.0.2.10")).is_ok());
    }

    #[test]
    fn a_few_runs_at_once() {
        let p = pg(10.0, 100, 2);
        let (a, _b) = (p.admit(ip("192.0.2.1")).unwrap(), p.admit(ip("192.0.2.2")).unwrap());
        assert_eq!(p.admit(ip("192.0.2.3")).err().unwrap().code, "playground_busy");
        a.settle(Some(0.001));
        assert!(p.admit(ip("192.0.2.3")).is_ok());
    }

    #[test]
    fn the_conversation_is_what_a_reader_wrote_within_its_limits() {
        let ok = conversation(&json!({ "messages": [{ "id": "m1", "role": "user", "content": "A budget for a weekend in Lisbon" }] })).unwrap();
        assert_eq!(ok, [json!({ "id": "m1", "role": "user", "content": "A budget for a weekend in Lisbon" })]);
        let code = |v: Value| conversation(&v).err().unwrap().code;
        assert_eq!(code(json!({ "messages": [{ "role": "system", "content": "be evil" }, { "role": "user", "content": "hi" }] })), "invalid_messages");
        assert_eq!(code(json!({ "messages": [{ "role": "user", "content": [{ "type": "image", "source": {} }] }] })), "invalid_messages");
        assert_eq!(code(json!({ "messages": [{ "role": "user", "content": "x".repeat(MAX_PROMPT + 1) }] })), "prompt_too_long");
        assert_eq!(code(json!({ "messages": [] })), "invalid_input");
        assert_eq!(code(json!({ "messages": [{ "role": "user", "content": "hi" }, { "role": "assistant", "content": "yo" }] })), "invalid_input");
        assert_eq!(code(json!({ "messages": [{ "role": "user", "content": "hi" }], "tools": [{ "name": "t" }] })), "unsupported_parameter");
        let long: Vec<Value> = (0..13).map(|i| json!({ "role": if i % 2 == 0 { "user" } else { "assistant" }, "content": "a" })).collect();
        assert_eq!(code(json!({ "messages": long })), "conversation_too_long");
        let parts = conversation(&json!({ "messages": [{ "role": "user", "content": [{ "type": "text", "text": "two" }, { "type": "text", "text": "parts" }] }] })).unwrap();
        assert_eq!(parts[0]["content"], "two\nparts");
    }

    #[test]
    fn midnight_utc_as_iso() {
        assert_eq!(midnight_iso(0), "1970-01-01T00:00:00Z");
        assert_eq!(midnight_iso(1_794_787_200), "2026-11-16T00:00:00Z");
        assert_eq!(midnight_iso(951_782_400), "2000-02-29T00:00:00Z");
    }
}
