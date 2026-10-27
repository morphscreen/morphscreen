//! Accounts, keys, metering and limits (roadmap G5) and Postgres (G6), on a
//! real database: MORPHSCREEN_DATABASE_URL (postgres://...). Without it these
//! tests say they were skipped and pass. Each test makes its own accounts, so
//! they share one database.

mod common;

use common::{events, serve};
use futures::StreamExt;
use morphscreen_api::meter::{Kind, Meter, Outcome};
use morphscreen_api::plans::Plan;
use morphscreen_api::replay::{Pace, Recording, Replay};
use morphscreen_api::{accounts, db, Api};
use serde_json::{json, Value};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;

/// Plans small enough to reach in a test.
static PLANS: &[Plan] = &[
    Plan { name: "free", monthly: 1_000, daily: Some(100), per_minute: 1_000, streams: 50, renders: 1_000, usd_month: 0, usd_year: 0, included: None, extra: None, inr_month: 0, inr_year: 0, inr_extra: None },
    Plan { name: "build", monthly: 1_000_000, daily: None, per_minute: 10_000, streams: 100, renders: 1_000, usd_month: 49, usd_year: 470, included: None, extra: None, inr_month: 0, inr_year: 0, inr_extra: None },
    Plan { name: "scale", monthly: 2, daily: None, per_minute: 1_000, streams: 50, renders: 2, usd_month: 499, usd_year: 4_790, included: None, extra: None, inr_month: 0, inr_year: 0, inr_extra: None },
];

async fn pool() -> Option<deadpool_postgres::Pool> {
    let Ok(url) = std::env::var("MORPHSCREEN_DATABASE_URL") else {
        eprintln!("skipped: set MORPHSCREEN_DATABASE_URL to run the database tests");
        return None;
    };
    let pool = db::pool(&url).unwrap();
    db::migrate(&pool).await.unwrap();
    Some(pool)
}

/// An account of its own for each test, with a project and a key.
async fn account(pool: &deadpool_postgres::Pool, plan: &str) -> (String, String) {
    static N: AtomicU32 = AtomicU32::new(0);
    let email = format!("t{}-{}-{}@test.morphscreen.com", std::process::id(), N.fetch_add(1, Ordering::Relaxed), accounts::new_key().get(8..16).unwrap());
    accounts::create_account(pool, &email, plan).await.unwrap();
    accounts::create_project(pool, &email, "app").await.unwrap();
    let key = accounts::create_key(pool, &email, "app").await.unwrap();
    (email, key)
}

fn replay(pace: Pace) -> Replay {
    let mut r = Replay::new(pace);
    r.add("t/ok", Recording { text: "<Card title=\"Hi\">\nThere.\n</Card>\n".into(), ms: 3_000, tokens: 1_000, prompt_tokens: 10, truncated: false, packs: Vec::new() });
    // A card never closed: an answer with an error in a component.
    r.add("t/broken", Recording { text: "Here.\n\n<Card title=\"Hi\">\nThere.\n".into(), ms: 3_000, tokens: 1_000, prompt_tokens: 10, truncated: false, packs: Vec::new() });
    r
}

async fn server(pool: &deadpool_postgres::Pool, pace: Pace) -> String {
    let mut api = Api::new(Some(replay(pace)));
    api.meter = Some(Arc::new(Meter::with_plans(pool.clone(), PLANS)));
    let mut or = morphscreen_api::openrouter::OpenRouter::new("http://127.0.0.1:1/api/v1");
    or.waits = Vec::new();
    api.openrouter = Some(or);
    serve(api).await
}

async fn chat(at: &str, key: Option<&str>, model: &str, stream: bool) -> (u16, reqwest::header::HeaderMap, Value) {
    let mut r = reqwest::Client::new().post(format!("{at}/v1/chat/completions")).body(json!({ "model": model, "stream": stream, "messages": [{ "role": "user", "content": "Hi" }] }).to_string());
    if let Some(k) = key {
        r = r.header("x-morphscreen-key", k).header("authorization", "Bearer sk-or-v1-0000000000000000");
    }
    let res = r.send().await.unwrap();
    let (s, h) = (res.status().as_u16(), res.headers().clone());
    let text = res.text().await.unwrap();
    (s, h, serde_json::from_str(&text).unwrap_or(json!(text)))
}

async fn one(pool: &deadpool_postgres::Pool, sql: &str, email: &str) -> i64 {
    let c = pool.get().await.unwrap();
    c.query_one(sql, &[&email.to_string()]).await.unwrap().get(0)
}

const COUNTED: &str = "SELECT count(*) FROM calls c JOIN accounts a ON a.id = c.account_id WHERE a.email = $1 AND c.counted AND c.endpoint <> 'render'";
const LOGGED: &str = "SELECT count(*) FROM calls c JOIN accounts a ON a.id = c.account_id WHERE a.email = $1";
const USED: &str = "SELECT coalesce(sum(u.calls), 0)::bigint FROM usage_daily u JOIN accounts a ON a.id = u.account_id WHERE a.email = $1";

#[tokio::test(flavor = "multi_thread")]
async fn a_key_lets_its_project_in_and_nothing_else_does() {
    let Some(pool) = pool().await else { return };
    let at = server(&pool, Pace::None).await;
    let (email, key) = account(&pool, "build").await;
    let reason = |v: &Value| v["error"]["type"].as_str().unwrap_or("").to_string();
    let (s, _, v) = chat(&at, None, "replay/t/ok", false).await;
    assert_eq!((s, reason(&v)), (401, "morphscreen_key_required".into()));
    let (s, _, v) = chat(&at, Some("ms_live_000000000000000000000000000000000000000000000000"), "replay/t/ok", false).await;
    assert_eq!((s, reason(&v)), (401, "morphscreen_key_invalid".into()));
    let (s, _, v) = chat(&at, Some(&key), "replay/t/ok", false).await;
    assert_eq!((s, &v["morphscreen"]["valid"]), (200, &json!(true)), "{v}");
    accounts::set_suspended(&pool, &email, true, "admin").await.unwrap();
    let (s, _, v) = chat(&at, Some(&key), "replay/t/ok", false).await;
    assert_eq!((s, reason(&v)), (403, "account_suspended".into()));
    accounts::set_suspended(&pool, &email, false, "admin").await.unwrap();
    assert_eq!(accounts::revoke_key(&pool, &accounts::prefix(&key)).await.unwrap(), 1);
    let (s, _, v) = chat(&at, Some(&key), "replay/t/ok", false).await;
    assert_eq!((s, reason(&v)), (401, "morphscreen_key_invalid".into()), "revoked");
    let c = pool.get().await.unwrap();
    let kept: Vec<u8> = c.query_one("SELECT k.hash FROM api_keys k JOIN projects p ON p.id = k.project_id JOIN accounts a ON a.id = p.account_id WHERE a.email = $1", &[&email]).await.unwrap().get(0);
    assert_eq!(kept, accounts::hash(&key), "only the key's hash is kept");
}

#[tokio::test(flavor = "multi_thread")]
async fn calls_are_counted_against_the_plan_and_stopped_at_its_limits() {
    let Some(pool) = pool().await else { return };
    let at = server(&pool, Pace::None).await;
    // Two calls a month (the test's "scale"): both answer, the third is stopped.
    let (email, key) = account(&pool, "scale").await;
    for _ in 0..2 {
        assert_eq!(chat(&at, Some(&key), "replay/t/ok", false).await.0, 200);
    }
    let (s, _, v) = chat(&at, Some(&key), "replay/t/ok", false).await;
    assert_eq!((s, v["error"]["type"].as_str()), (402, Some("plan_quota_reached")), "{v}");
    assert_eq!((one(&pool, USED, &email).await, one(&pool, COUNTED, &email).await), (2, 2));
    let warned = one(&pool, "SELECT count(*) FROM quota_warnings w JOIN accounts a ON a.id = w.account_id WHERE a.email = $1", &email).await;
    assert_eq!(warned, 2, "80% and 100% of the month, once each");
    // Calls an admin gives on top of the plan's (V3): one more, then stopped again.
    pool.get().await.unwrap().execute("UPDATE accounts SET bonus_calls = 1 WHERE email = $1", &[&email]).await.unwrap();
    assert_eq!(chat(&at, Some(&key), "replay/t/ok", false).await.0, 200, "the month's 2 and the 1 given");
    let (s, _, v) = chat(&at, Some(&key), "replay/t/ok", false).await;
    assert_eq!((s, v["error"]["message"].as_str().map(|m| m.contains("3 calls"))), (402, Some(true)), "{v}");
    // A model that fails isn't counted, but its line is kept.
    let (email, key) = account(&pool, "build").await;
    let (s, _, _) = chat(&at, Some(&key), "deepseek/deepseek-v4-flash", false).await;
    assert_eq!(s, 502);
    assert_eq!((one(&pool, USED, &email).await, one(&pool, LOGGED, &email).await), (0, 1));
    // Renders count apart, against their own limit.
    let (email, key) = account(&pool, "scale").await;
    let render = || reqwest::Client::new().post(format!("{at}/v1/render")).header("x-morphscreen-key", &key).body(json!({ "text": "Hello.\n" }).to_string()).send();
    assert_eq!(render().await.unwrap().status().as_u16(), 200);
    assert_eq!(render().await.unwrap().status().as_u16(), 200);
    let third = render().await.unwrap();
    assert_eq!((third.status().as_u16(), third.headers().contains_key("retry-after")), (429, true));
    assert_eq!(one(&pool, USED, &email).await, 0, "renders aren't calls");
}

#[tokio::test(flavor = "multi_thread")]
async fn the_free_tier_stops_for_the_day_and_says_when_it_opens_again() {
    let Some(pool) = pool().await else { return };
    static DAILY: &[Plan] = &[Plan { name: "free", monthly: 1_000, daily: Some(2), per_minute: 1_000, streams: 50, renders: 10, usd_month: 0, usd_year: 0, included: None, extra: None, inr_month: 0, inr_year: 0, inr_extra: None }];
    let mut api = Api::new(Some(replay(Pace::None)));
    api.meter = Some(Arc::new(Meter::with_plans(pool.clone(), DAILY)));
    let at2 = serve(api).await;
    let (_, key) = account(&pool, "free").await;
    for _ in 0..2 {
        assert_eq!(chat(&at2, Some(&key), "replay/t/ok", false).await.0, 200);
    }
    let (s, h, v) = chat(&at2, Some(&key), "replay/t/ok", false).await;
    assert_eq!((s, v["error"]["type"].as_str()), (429, Some("daily_limit_reached")));
    let wait: i64 = h["retry-after"].to_str().unwrap().parse().unwrap();
    assert!((1..=86_400).contains(&wait), "until midnight UTC: {wait}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_key_has_its_requests_a_minute_and_its_streams_at_once() {
    let Some(pool) = pool().await else { return };
    static TIGHT: &[Plan] = &[Plan { name: "free", monthly: 1_000, daily: None, per_minute: 2, streams: 1, renders: 10, usd_month: 0, usd_year: 0, included: None, extra: None, inr_month: 0, inr_year: 0, inr_extra: None }];
    let mut api = Api::new(Some(replay(Pace::Recorded)));
    api.meter = Some(Arc::new(Meter::with_plans(pool.clone(), TIGHT)));
    let at = serve(api).await;
    let (_, key) = account(&pool, "free").await;
    // One answer streaming (the recording pauses ~3 s to think): a second at once is turned away.
    let first = reqwest::Client::new().post(format!("{at}/v1/chat/completions")).header("x-morphscreen-key", &key).body(json!({ "model": "replay/t/ok", "stream": true, "messages": [{ "role": "user", "content": "Hi" }] }).to_string()).send().await.unwrap();
    assert_eq!(first.status().as_u16(), 200);
    let (s, _, v) = chat(&at, Some(&key), "replay/t/ok", false).await;
    assert_eq!((s, v["error"]["type"].as_str()), (429, Some("too_many_streams")));
    // Two requests used this minute's two: the next waits for the bucket to refill.
    let (s, h, v) = chat(&at, Some(&key), "replay/t/ok", false).await;
    assert_eq!((s, v["error"]["type"].as_str()), (429, Some("rate_limited")), "{v}");
    assert!(h.contains_key("retry-after"));
    let text = first.text().await.unwrap();
    assert_eq!(events(&text).last().unwrap().1, "[DONE]", "the first stream ran to its end");
}

#[tokio::test(flavor = "multi_thread")]
async fn the_count_and_the_call_log_agree_over_a_busy_week() {
    let Some(pool) = pool().await else { return };
    let at = server(&pool, Pace::None).await;
    let (email, key) = account(&pool, "build").await;
    // Forty calls at once.
    let codes: Vec<u16> = futures::stream::iter(0..40).map(|_| { let (at, key) = (at.clone(), key.clone()); async move { chat(&at, Some(&key), "replay/t/ok", false).await.0 } }).buffer_unordered(40).collect().await;
    assert!(codes.iter().all(|c| *c == 200), "{codes:?}");
    assert_eq!((one(&pool, USED, &email).await, one(&pool, COUNTED, &email).await), (40, 40));
    // A week of calls, each day some counted and some not, recorded as of their own day.
    let meter = Arc::new(Meter::with_plans(pool.clone(), PLANS));
    let caller = accounts::caller(&pool, &key).await.unwrap().unwrap();
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs_f64();
    for day in 1..=7 {
        for i in 0..(day * 3) {
            let a = meter.admit(caller.clone(), Kind::Call).await.unwrap();
            let outcome = if i % 3 == 0 { "failed" } else { "done" };
            let o = Outcome { endpoint: "chat", model: "replay/t/ok", outcome, counted: outcome == "done", valid: Some(true), ..Outcome::default() };
            a.record_at(o, now - day as f64 * 86_400.0).await.unwrap();
        }
    }
    let c = pool.get().await.unwrap();
    let rows = c
        .query(
            "SELECT d.day, d.calls, (SELECT count(*) FROM calls c WHERE c.account_id = d.account_id AND c.counted AND (c.at AT TIME ZONE 'utc')::date = d.day)
             FROM usage_daily d JOIN accounts a ON a.id = d.account_id WHERE a.email = $1",
            &[&email],
        )
        .await
        .unwrap();
    assert_eq!(rows.len(), 8, "today and the seven days before");
    for r in rows {
        let (calls, logged): (i32, i64) = (r.get(1), r.get(2));
        assert_eq!(calls as i64, logged, "day {:?}", r.get::<_, chrono_free::Date>(0));
    }
}

/// Postgres dates without a date crate: the day as text, for messages.
mod chrono_free {
    use tokio_postgres::types::{FromSql, Type};
    #[derive(Debug)]
    pub struct Date(#[allow(dead_code)] i32);
    impl<'a> FromSql<'a> for Date {
        fn from_sql(_: &Type, raw: &'a [u8]) -> Result<Self, Box<dyn std::error::Error + Sync + Send>> {
            Ok(Date(i32::from_be_bytes(raw.try_into()?)))
        }
        fn accepts(ty: &Type) -> bool {
            *ty == Type::DATE
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn prompts_and_answers_are_kept_only_when_a_project_opts_in_and_only_for_seven_days() {
    let Some(pool) = pool().await else { return };
    let at = server(&pool, Pace::None).await;
    let (email, key) = account(&pool, "build").await;
    chat(&at, Some(&key), "replay/t/ok", false).await;
    let logs = "SELECT count(*) FROM debug_logs d JOIN calls c ON c.id = d.call_id JOIN accounts a ON a.id = c.account_id WHERE a.email = $1";
    assert_eq!(one(&pool, logs, &email).await, 0, "off by default: nothing kept");
    accounts::set_debug(&pool, &email, "app", true, "admin").await.unwrap();
    chat(&at, Some(&key), "replay/t/ok", false).await;
    assert_eq!(one(&pool, logs, &email).await, 1);
    let c = pool.get().await.unwrap();
    let r = c.query_one("SELECT d.request, d.answer, d.call_id FROM debug_logs d JOIN calls c ON c.id = d.call_id JOIN accounts a ON a.id = c.account_id WHERE a.email = $1", &[&email]).await.unwrap();
    let (request, answer, call): (String, String, i64) = (r.get(0), r.get(1), r.get(2));
    assert!(request.contains("\"Hi\"") && answer.contains("<Card title=\"Hi\">"), "{request} {answer}");
    // Eight days old goes; six days old stays.
    c.execute("INSERT INTO debug_logs (call_id, at, request, answer) VALUES ($1, now() - interval '8 days', 'old', 'old'), ($1, now() - interval '6 days', 'recent', 'recent')", &[&call]).await.unwrap();
    db::retention(&pool).await.unwrap();
    let left: Vec<String> = c.query("SELECT request FROM debug_logs WHERE call_id = $1 ORDER BY at", &[&call]).await.unwrap().iter().map(|r| r.get(0)).collect();
    assert_eq!(left.len(), 2, "{left:?}");
    assert!(!left.contains(&"old".to_string()) && left.contains(&"recent".to_string()), "{left:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn migrations_apply_once() {
    let Some(pool) = pool().await else { return };
    assert!(db::migrate(&pool).await.unwrap().is_empty(), "already applied: none again");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_change_is_one_event_and_no_change_is_none() {
    let Some(pool) = pool().await else { return };
    let (email, _) = account(&pool, "free").await;
    accounts::set_plan(&pool, &email, "build", false, "admin").await.unwrap();
    accounts::set_plan(&pool, &email, "build", false, "admin").await.unwrap();
    accounts::set_plan(&pool, &email, "build", true, "admin").await.unwrap();
    for (on, times) in [(true, 2), (false, 1)] {
        for _ in 0..times {
            accounts::set_suspended(&pool, &email, on, "admin").await.unwrap();
            accounts::set_debug(&pool, &email, "app", on, "admin").await.unwrap();
        }
    }
    let c = pool.get().await.unwrap();
    let rows = c.query("SELECT e.name, e.props, e.project_id FROM events e JOIN accounts a ON a.id = e.account_id WHERE a.email = $1 ORDER BY e.id", &[&email]).await.unwrap();
    let names: Vec<String> = rows.iter().map(|r| r.get(0)).collect();
    assert_eq!(names, ["plan_changed", "plan_changed", "account_suspended", "debug_logs_changed", "account_restored", "debug_logs_changed"]);
    assert_eq!(rows[0].get::<_, Value>(1), json!({ "from": "free", "to": "build", "was_yearly": false, "yearly": false, "by": "admin" }));
    assert_eq!(rows[1].get::<_, Value>(1)["yearly"], json!(true), "a move to yearly billing is a change");
    assert!(rows[3].get::<_, Option<i64>>(2).is_some(), "debug logs are a project's");
    assert_eq!(rows[5].get::<_, Value>(1)["on"], json!(false));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_calls_line_says_what_its_answer_was_like_and_never_what_it_said() {
    let Some(pool) = pool().await else { return };
    let at = server(&pool, Pace::None).await;
    let (email, key) = account(&pool, "build").await;
    let streamed = reqwest::Client::new().post(format!("{at}/v1/chat/completions")).header("x-morphscreen-key", &key).body(json!({ "model": "replay/t/ok", "stream": true, "messages": [{ "role": "user", "content": "Hi" }] }).to_string()).send().await.unwrap();
    assert_eq!(events(&streamed.text().await.unwrap()).last().unwrap().1, "[DONE]");
    assert_eq!(chat(&at, Some(&key), "replay/t/broken", false).await.0, 200);
    let c = pool.get().await.unwrap();
    let rows = c
        .query("SELECT c.prompt, c.model_valid, c.model_errors, c.first_ms, c.ms, c.repair_rounds, c.answered_by FROM calls c JOIN accounts a ON a.id = c.account_id WHERE a.email = $1 ORDER BY c.id", &[&email])
        .await
        .unwrap();
    assert_eq!(rows.len(), 2);
    let prompt: String = rows[0].get(0);
    assert!(prompt.len() == 12 && prompt.chars().all(|ch| ch.is_ascii_hexdigit()), "the prompt's version: {prompt}");
    assert_eq!(rows[1].get::<_, String>(0), prompt, "one kit, one version");
    // Streamed and valid: the time to its first component, no errors.
    assert_eq!((rows[0].get::<_, Option<bool>>(1), rows[0].get::<_, Value>(2)), (Some(true), json!([])));
    let (first, ms): (Option<i32>, i32) = (rows[0].get(3), rows[0].get(4));
    assert!(first.is_some_and(|f| f <= ms), "first {first:?} of {ms} ms");
    // Read whole and broken: the error, in its component; no time to a first component.
    assert_eq!(rows[1].get::<_, Option<bool>>(1), Some(false));
    let errors: Value = rows[1].get(2);
    assert!(errors.as_array().unwrap().iter().any(|e| e["component"] == "Card"), "{errors}");
    assert_eq!(rows[1].get::<_, Option<i32>>(3), None);
    // A recording: no repair asked of it, no model behind it.
    assert_eq!((rows[1].get::<_, Option<i16>>(5), rows[1].get::<_, Option<String>>(6)), (None, None));
}

/// Limits are an account's, however many keys it has: a second key used to
/// bring a second minute's requests and a second set of streams (and with
/// 20 keys, twenty).
#[tokio::test(flavor = "multi_thread")]
async fn limits_are_the_accounts_however_many_keys_it_has() {
    let Some(pool) = pool().await else { return };
    static TIGHT: &[Plan] = &[Plan { name: "free", monthly: 1_000, daily: None, per_minute: 2, streams: 1, renders: 10, usd_month: 0, usd_year: 0, included: None, extra: None, inr_month: 0, inr_year: 0, inr_extra: None }];
    let mut api = Api::new(Some(replay(Pace::Recorded)));
    api.meter = Some(Arc::new(Meter::with_plans(pool.clone(), TIGHT)));
    let at = serve(api).await;
    let (email, key) = account(&pool, "free").await;
    let second = accounts::create_key(&pool, &email, "app").await.unwrap();
    let first = reqwest::Client::new().post(format!("{at}/v1/chat/completions")).header("x-morphscreen-key", &key).body(json!({ "model": "replay/t/ok", "stream": true, "messages": [{ "role": "user", "content": "Hi" }] }).to_string()).send().await.unwrap();
    assert_eq!(first.status().as_u16(), 200);
    let (s, _, v) = chat(&at, Some(&second), "replay/t/ok", false).await;
    assert_eq!((s, v["error"]["type"].as_str()), (429, Some("too_many_streams")), "the other key shares the account's one stream: {v}");
    let (s, _, v) = chat(&at, Some(&second), "replay/t/ok", false).await;
    assert_eq!((s, v["error"]["type"].as_str()), (429, Some("rate_limited")), "and its two requests a minute, one used by each key: {v}");
    drop(first);
}

/// A plan's month counts from when the account moved to it: calls made on
/// the free plan earlier in the month don't use up the new plan's month (or
/// make its first calls extra).
#[tokio::test(flavor = "multi_thread")]
async fn a_plans_month_counts_from_when_the_account_moved_to_it() {
    let Some(pool) = pool().await else { return };
    let at = server(&pool, Pace::None).await;
    let (email, key) = account(&pool, "free").await;
    for _ in 0..2 {
        assert_eq!(chat(&at, Some(&key), "replay/t/ok", false).await.0, 200);
    }
    // To the test's "scale", a month of 2: both still to use.
    accounts::set_plan(&pool, &email, "scale", false, "admin").await.unwrap();
    for k in 0..2 {
        let (s, _, v) = chat(&at, Some(&key), "replay/t/ok", false).await;
        assert_eq!(s, 200, "call {} on the new plan: {v}", k + 1);
    }
    let (s, _, v) = chat(&at, Some(&key), "replay/t/ok", false).await;
    assert_eq!((s, v["error"]["type"].as_str()), (402, Some("plan_quota_reached")), "{v}");
    assert_eq!(one(&pool, USED, &email).await, 4, "every call still counted for the month");
}

/// The month's warnings count the calls an admin gave on top: an account
/// with 2 and 8 more isn't told at 2 that its month is used.
#[tokio::test(flavor = "multi_thread")]
async fn the_warnings_count_calls_given_on_top() {
    let Some(pool) = pool().await else { return };
    let at = server(&pool, Pace::None).await;
    let (email, key) = account(&pool, "scale").await;
    pool.get().await.unwrap().execute("UPDATE accounts SET bonus_calls = 8 WHERE email = $1", &[&email]).await.unwrap();
    let warned = || one(&pool, "SELECT count(*) FROM quota_warnings w JOIN accounts a ON a.id = w.account_id WHERE a.email = $1", &email);
    for _ in 0..2 {
        assert_eq!(chat(&at, Some(&key), "replay/t/ok", false).await.0, 200);
    }
    assert_eq!(warned().await, 0, "2 of 10: no warning yet");
    for _ in 0..6 {
        assert_eq!(chat(&at, Some(&key), "replay/t/ok", false).await.0, 200);
    }
    assert_eq!(warned().await, 1, "8 of 10: the 80% one");
}
