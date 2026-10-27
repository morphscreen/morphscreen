//! The model included on paid plans (roadmap P8), on a real database
//! (MORPHSCREEN_DATABASE_URL; skipped without it) and a stand-in for
//! OpenRouter that keeps every request it gets.

mod common;

use axum::body::Bytes;
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::Router;
use futures::StreamExt;
use common::serve;
use morphscreen_api::included::{FALLBACK, MODEL};
use morphscreen_api::meter::Meter;
use morphscreen_api::openrouter::OpenRouter;
use morphscreen_api::plans::Plan;
use morphscreen_api::{accounts, db, Api};
use serde_json::{json, Value};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

/// Our key, as the server holds it.
const OURS: &str = "sk-or-v1-ours0000000000000000000";
/// Our key on an account out of credit: OpenRouter names it in its refusal.
const OURS_BROKE: &str = "sk-or-v1-oursbroke00000000000000";
/// A customer's own key.
const THEIRS: &str = "sk-or-v1-theirs000000000000000000";

/// Plans small enough to reach: free with 2 calls on our key, build with a month of 2 and extra after.
static PLANS: &[Plan] = &[
    Plan { name: "free", monthly: 1_000, daily: None, per_minute: 1_000, streams: 50, renders: 1_000, usd_month: 0, usd_year: 0, included: Some(2), extra: None, inr_month: 0, inr_year: 0, inr_extra: None },
    Plan { name: "build", monthly: 2, daily: None, per_minute: 1_000, streams: 50, renders: 1_000, usd_month: 49, usd_year: 470, included: None, extra: Some(0.002), inr_month: 0, inr_year: 0, inr_extra: None },
];

type Seen = Arc<Mutex<Vec<(String, Value)>>>;

const ANSWER: &str = "<Card title=\"Hi\">\nThere.\n</Card>\n";

async fn completions(State(seen): State<Seen>, headers: HeaderMap, body: Bytes) -> Response {
    let auth = headers.get("authorization").and_then(|v| v.to_str().ok()).unwrap_or("").to_string();
    let body: Value = serde_json::from_slice(&body).unwrap();
    seen.lock().unwrap().push((auth.clone(), body.clone()));
    if auth == format!("Bearer {OURS_BROKE}") {
        return (StatusCode::PAYMENT_REQUIRED, axum::Json(json!({ "error": { "code": 402, "message": format!("Insufficient credits on {OURS_BROKE}") } }))).into_response();
    }
    let model = body["model"].as_str().unwrap_or("").to_string();
    // V4.1 busy on its provider, for a question that says so.
    if model == MODEL && body["messages"].as_array().and_then(|m| m.last()).is_some_and(|m| m["content"] == "busy") {
        return (StatusCode::SERVICE_UNAVAILABLE, axum::Json(json!({ "error": { "code": 503, "message": "No allowed providers are available for the selected model." } }))).into_response();
    }
    let chunk = |delta: &str, finish: Option<&str>| format!("data: {}\n\n", json!({ "id": "gen-1", "provider": "GMICloud", "model": model, "object": "chat.completion.chunk", "created": 1, "choices": [{ "index": 0, "delta": { "content": delta }, "finish_reason": finish }] }));
    // A slow answer: its start at once, the rest seconds later (a reader can leave between).
    if body["messages"].as_array().and_then(|m| m.last()).is_some_and(|m| m["content"] == "slow") {
        let start = chunk("<Card title=\"Hi\">\n", None);
        let rest = [chunk("There.\n</Card>\n", None), chunk("", Some("stop")), "data: [DONE]\n\n".to_string()].concat();
        let stream = futures::stream::iter([Ok::<_, std::io::Error>(start)]).chain(futures::stream::once(async move {
            tokio::time::sleep(std::time::Duration::from_secs(2)).await;
            Ok(rest)
        }));
        return ([("content-type", "text/event-stream")], axum::body::Body::from_stream(stream)).into_response();
    }
    let mut events = vec![chunk(ANSWER, None), chunk("", Some("stop"))];
    events.push(format!("data: {}\n\n", json!({ "id": "gen-1", "object": "chat.completion.chunk", "choices": [], "usage": { "prompt_tokens": 2900, "completion_tokens": 40, "total_tokens": 2940, "cost": 0.0004 } })));
    events.push("data: [DONE]\n\n".into());
    ([("content-type", "text/event-stream")], events.concat()).into_response()
}

/// $0.50 left on the account, under any warning worth having.
async fn credits() -> Response {
    axum::Json(json!({ "data": { "total_credits": 5.0, "total_usage": 4.5 } })).into_response()
}

async fn stand_in() -> (String, Seen) {
    let seen: Seen = Arc::default();
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let at = format!("http://{}/api/v1", l.local_addr().unwrap());
    let router = Router::new().route("/api/v1/chat/completions", post(completions)).route("/api/v1/credits", get(credits)).with_state(seen.clone());
    tokio::spawn(async move { axum::serve(l, router).await.unwrap() });
    (at, seen)
}

async fn pool() -> Option<deadpool_postgres::Pool> {
    let Ok(url) = std::env::var("MORPHSCREEN_DATABASE_URL") else {
        eprintln!("skipped: set MORPHSCREEN_DATABASE_URL to run the included-model tests");
        return None;
    };
    let pool = db::pool(&url).unwrap();
    db::migrate(&pool).await.unwrap();
    Some(pool)
}

async fn account(pool: &deadpool_postgres::Pool, plan: &str) -> (String, String) {
    static N: AtomicU32 = AtomicU32::new(0);
    let email = format!("inc{}-{}-{}@test.morphscreen.com", std::process::id(), N.fetch_add(1, Ordering::Relaxed), accounts::new_key().get(8..16).unwrap());
    accounts::create_account(pool, &email, plan).await.unwrap();
    accounts::create_project(pool, &email, "app").await.unwrap();
    let key = accounts::create_key(pool, &email, "app").await.unwrap();
    (email, key)
}

async fn server(pool: &deadpool_postgres::Pool, base: &str, ours: &str) -> String {
    server_with(pool, base, ours, false).await
}

async fn server_with(pool: &deadpool_postgres::Pool, base: &str, ours: &str, trial_paused: bool) -> String {
    server_full(pool, base, ours, trial_paused, false).await
}

/// With the free plan's budget spent or not; behind a proxy, so X-Forwarded-For is believed.
async fn server_full(pool: &deadpool_postgres::Pool, base: &str, ours: &str, trial_paused: bool, budget_spent: bool) -> String {
    let mut api = Api::new(None);
    api.trust_proxy = true;
    api.free.spent.store(budget_spent, std::sync::atomic::Ordering::Relaxed);
    api.trial_paused.store(trial_paused, std::sync::atomic::Ordering::Relaxed);
    api.meter = Some(Arc::new(Meter::with_plans(pool.clone(), PLANS)));
    let mut or = OpenRouter::new(base);
    or.waits = Vec::new();
    api.openrouter = Some(or);
    api.included = Some(ours.to_string());
    serve(api).await
}

/// A chat completion: our key in X-MorphScreen-Key, the customer's OpenRouter key if given.
async fn chat(at: &str, key: &str, theirs: Option<&str>, model: &str, words: &str) -> (u16, String) {
    let mut r = reqwest::Client::new().post(format!("{at}/v1/chat/completions")).header("x-morphscreen-key", key).body(
        json!({ "model": model, "messages": [{ "role": "user", "content": words }], "max_tokens": 9000, "reasoning": { "effort": "high" }, "models": ["openai/gpt-x"], "temperature": 0.2, "morphscreen": { "packs": [] } }).to_string(),
    );
    if let Some(t) = theirs {
        r = r.header("authorization", format!("Bearer {t}"));
    }
    let res = r.send().await.unwrap();
    (res.status().as_u16(), res.text().await.unwrap())
}

fn reason(body: &str) -> String {
    serde_json::from_str::<Value>(body).ok().and_then(|v| v["error"]["type"].as_str().map(String::from)).unwrap_or_default()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_call_without_the_customers_key_runs_the_included_model_on_ours() {
    let Some(pool) = pool().await else { return };
    let (base, seen) = stand_in().await;
    let at = server(&pool, &base, OURS).await;
    let (email, key) = account(&pool, "build").await;
    let (s, out) = chat(&at, &key, None, MODEL, "Hi").await;
    assert_eq!(s, 200, "{out}");
    let (auth, sent) = seen.lock().unwrap()[0].clone();
    assert_eq!(auth, format!("Bearer {OURS}"));
    assert_eq!(sent["model"], MODEL);
    assert_eq!(sent["max_tokens"], 4000, "the app's 9,000 capped");
    assert_eq!(sent["reasoning"], json!({ "effort": "none" }), "reasoning off whatever the app asked");
    assert_eq!(sent["provider"], json!({ "order": ["baidu"], "allow_fallbacks": false, "data_collection": "deny" }), "V4.1 on Baidu only, keeping no prompts");
    assert!(sent.get("models").is_none(), "none of the app's fallbacks");
    assert_eq!(sent["temperature"], 0.2, "the app's own settings go through");
    // Its line says whose key paid and what it cost; the day's count of calls on ours.
    let c = pool.get().await.unwrap();
    let r = c.query_one("SELECT c.ours, c.cost, u.included FROM calls c JOIN accounts a ON a.id = c.account_id JOIN usage_daily u ON u.account_id = a.id WHERE a.email = $1", &[&email]).await.unwrap();
    assert_eq!((r.get::<_, bool>(0), r.get::<_, Option<f64>>(1), r.get::<_, i32>(2)), (true, Some(0.0004), 1));
    assert!(!out.contains(OURS), "our key never in a response");
}

/// V4.1 busy on Baidu: V4 answers, on Baidu or the providers after it, and
/// it's still one call.
#[tokio::test(flavor = "multi_thread")]
async fn when_the_first_model_cant_serve_a_call_the_fallback_does() {
    let Some(pool) = pool().await else { return };
    let (base, seen) = stand_in().await;
    let at = server(&pool, &base, OURS).await;
    let (email, key) = account(&pool, "build").await;
    let (s, out) = chat(&at, &key, None, FALLBACK, "busy").await;
    assert_eq!(s, 200, "{out}");
    let sent: Vec<Value> = seen.lock().unwrap().iter().map(|(_, b)| b.clone()).collect();
    assert_eq!(sent.iter().map(|b| b["model"].as_str().unwrap()).collect::<Vec<_>>(), [MODEL, FALLBACK], "V4.1 first even when the app named V4");
    assert_eq!(sent[1]["provider"], json!({ "order": ["baidu", "gmicloud", "relace"], "ignore": ["streamlake"], "data_collection": "deny" }));
    assert_eq!((&sent[1]["max_tokens"], &sent[1]["reasoning"]), (&json!(4000), &json!({ "effort": "none" })), "within the same limits");
    let c = pool.get().await.unwrap();
    let r = c.query_one("SELECT c.answered_by, u.included FROM calls c JOIN accounts a ON a.id = c.account_id JOIN usage_daily u ON u.account_id = a.id WHERE a.email = $1", &[&email]).await.unwrap();
    assert_eq!((r.get::<_, Option<String>>(0).as_deref(), r.get::<_, i32>(1)), (Some(FALLBACK), 1));
}

#[tokio::test(flavor = "multi_thread")]
async fn another_model_needs_the_customers_key_which_runs_any() {
    let Some(pool) = pool().await else { return };
    let (base, seen) = stand_in().await;
    let at = server(&pool, &base, OURS).await;
    let (email, key) = account(&pool, "build").await;
    let (s, out) = chat(&at, &key, None, "openai/gpt-x", "Hi").await;
    assert_eq!((s, reason(&out)), (400, "model_needs_your_key".into()), "{out}");
    assert!(seen.lock().unwrap().is_empty(), "nothing reached the model");
    let (s, out) = chat(&at, &key, Some(THEIRS), "openai/gpt-x", "Hi").await;
    assert_eq!(s, 200, "{out}");
    let (auth, sent) = seen.lock().unwrap()[0].clone();
    assert_eq!((auth, sent["model"].as_str().unwrap()), (format!("Bearer {THEIRS}"), "openai/gpt-x"));
    assert_eq!(sent["max_tokens"], 9000, "on their key, their limits");
    let c = pool.get().await.unwrap();
    let ours: Vec<bool> = c.query("SELECT c.ours FROM calls c JOIN accounts a ON a.id = c.account_id WHERE a.email = $1 AND c.counted", &[&email]).await.unwrap().iter().map(|r| r.get(0)).collect();
    assert_eq!(ours, [false]);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_free_account_gets_its_included_calls_then_needs_its_own_key() {
    let Some(pool) = pool().await else { return };
    let (base, _) = stand_in().await;
    let at = server(&pool, &base, OURS).await;
    let (_, key) = account(&pool, "free").await;
    for _ in 0..2 {
        assert_eq!(chat(&at, &key, None, MODEL, "Hi").await.0, 200);
    }
    let (s, out) = chat(&at, &key, None, MODEL, "Hi").await;
    assert_eq!((s, reason(&out)), (402, "included_calls_used".into()), "{out}");
    assert_eq!(chat(&at, &key, Some(THEIRS), MODEL, "Hi").await.0, 200, "its own key still runs");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_paid_plan_runs_past_its_month_up_to_twice_it() {
    let Some(pool) = pool().await else { return };
    let (base, _) = stand_in().await;
    let at = server(&pool, &base, OURS).await;
    let (email, key) = account(&pool, "build").await;
    let c = pool.get().await.unwrap();
    let id: i64 = c.query_one("SELECT id FROM accounts WHERE email = $1", &[&email]).await.unwrap().get(0);
    c.execute("INSERT INTO subscriptions (id, account_id, plan, yearly, currency, status) VALUES ($1, $2, 'build', false, 'USD', 'active')", &[&format!("sub_inc{}{id}", std::process::id()), &id]).await.unwrap();
    // A month of 2: two more as extra, then a stop.
    for k in 0..4 {
        let (s, out) = chat(&at, &key, None, MODEL, "Hi").await;
        assert_eq!(s, 200, "call {}: {out}", k + 1);
    }
    let (s, out) = chat(&at, &key, None, MODEL, "Hi").await;
    assert_eq!((s, reason(&out)), (402, "extra_limit_reached".into()), "{out}");
    let extra: i32 = c.query_one("SELECT coalesce(sum(calls), 0)::int FROM extra_calls WHERE account_id = $1 AND plan = 'build'", &[&id]).await.unwrap().get(0);
    assert_eq!(extra, 2, "the two past the month, counted as extra under the plan they were made on");
}

/// A plan the admin gave, with no subscription paying for it, stops at its
/// month: there's no invoice to put extra calls on (it used to run on to
/// twice its month, never billed).
#[tokio::test(flavor = "multi_thread")]
async fn a_plan_given_without_a_subscription_stops_at_its_month() {
    let Some(pool) = pool().await else { return };
    let (base, _) = stand_in().await;
    let at = server(&pool, &base, OURS).await;
    let (_, key) = account(&pool, "build").await;
    for k in 0..2 {
        assert_eq!(chat(&at, &key, None, MODEL, "Hi").await.0, 200, "call {}", k + 1);
    }
    let (s, out) = chat(&at, &key, None, MODEL, "Hi").await;
    assert_eq!((s, reason(&out)), (402, "plan_quota_reached".into()), "{out}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_long_conversation_is_turned_away_on_our_key_only() {
    let Some(pool) = pool().await else { return };
    let (base, _) = stand_in().await;
    let at = server(&pool, &base, OURS).await;
    let (_, key) = account(&pool, "build").await;
    let long = "word ".repeat(7_000);
    let (s, out) = chat(&at, &key, None, MODEL, &long).await;
    assert_eq!((s, reason(&out)), (413, "conversation_too_long".into()), "{out}");
    assert_eq!(chat(&at, &key, Some(THEIRS), MODEL, &long).await.0, 200, "on their own key, theirs to spend");
}

#[tokio::test(flavor = "multi_thread")]
async fn our_key_never_shows_in_a_refusal() {
    let Some(pool) = pool().await else { return };
    let (base, _) = stand_in().await;
    let at = server(&pool, &base, OURS_BROKE).await;
    let (_, key) = account(&pool, "build").await;
    let (s, out) = chat(&at, &key, None, MODEL, "Hi").await;
    assert_eq!((s, reason(&out)), (402, "openrouter_out_of_credit".into()), "{out}");
    assert!(!out.contains(OURS_BROKE), "{out}");
}

#[tokio::test(flavor = "multi_thread")]
async fn while_our_key_is_low_the_free_trial_waits_and_paying_customers_go_on() {
    let Some(pool) = pool().await else { return };
    let (base, _) = stand_in().await;
    let at = server_with(&pool, &base, OURS, true).await;
    let (_, free) = account(&pool, "free").await;
    let (_, paid) = account(&pool, "build").await;
    let (s, out) = chat(&at, &free, None, MODEL, "Hi").await;
    assert_eq!((s, reason(&out)), (402, "included_calls_paused".into()), "{out}");
    assert_eq!(chat(&at, &free, Some(THEIRS), MODEL, "Hi").await.0, 200, "its own key still runs");
    assert_eq!(chat(&at, &paid, None, MODEL, "Hi").await.0, 200, "a paying customer's call goes on");
}

/// The free plan's month on our key spent (G7): it waits, as when our key
/// is low; its own key and paying customers go on.
#[tokio::test(flavor = "multi_thread")]
async fn while_the_free_budget_is_spent_the_free_trial_waits() {
    let Some(pool) = pool().await else { return };
    let (base, _) = stand_in().await;
    let at = server_full(&pool, &base, OURS, false, true).await;
    let (_, free) = account(&pool, "free").await;
    let (_, paid) = account(&pool, "build").await;
    let (s, out) = chat(&at, &free, None, MODEL, "Hi").await;
    assert_eq!((s, reason(&out)), (402, "included_calls_paused".into()), "{out}");
    assert_eq!(chat(&at, &free, Some(THEIRS), MODEL, "Hi").await.0, 200, "its own key still runs");
    assert_eq!(chat(&at, &paid, None, MODEL, "Hi").await.0, 200, "a paying customer's call goes on");
}

/// Three free accounts a day on our key from one network, told by the
/// address the proxy forwarded; the fourth runs on its own key or not at all.
#[tokio::test(flavor = "multi_thread")]
async fn a_network_gets_three_free_accounts_on_our_key() {
    let Some(pool) = pool().await else { return };
    let (base, _) = stand_in().await;
    let at = server(&pool, &base, OURS).await;
    let from = |key: &str, ip: &str, theirs: Option<&str>| {
        let mut r = reqwest::Client::new()
            .post(format!("{at}/v1/chat/completions"))
            .header("x-morphscreen-key", key)
            .header("x-forwarded-for", ip)
            .body(json!({ "model": MODEL, "messages": [{ "role": "user", "content": "Hi" }], "morphscreen": { "packs": [] } }).to_string());
        if let Some(t) = theirs {
            r = r.header("authorization", format!("Bearer {t}"));
        }
        async move {
            let res = r.send().await.unwrap();
            (res.status().as_u16(), res.text().await.unwrap())
        }
    };
    let mut keys = Vec::new();
    for _ in 0..4 {
        keys.push(account(&pool, "free").await.1);
    }
    let paid = account(&pool, "build").await.1;
    for (k, ip) in keys[..3].iter().zip(["198.51.100.4", "198.51.100.50", "198.51.100.199"]) {
        assert_eq!(from(k, ip, None).await.0, 200);
    }
    let (s, out) = from(&keys[3], "198.51.100.8", None).await;
    assert_eq!((s, reason(&out)), (429, "included_calls_network_limit".into()), "{out}");
    assert_eq!(from(&keys[3], "198.51.100.8", Some(THEIRS)).await.0, 200, "on its own key");
    assert_eq!(from(&keys[0], "198.51.100.4", None).await.0, 200, "one already counted goes on");
    assert_eq!(from(&paid, "198.51.100.8", None).await.0, 200, "paying customers aren't counted");
}

/// A second free account from one device (signup.rs) runs on its own key only.
#[tokio::test(flavor = "multi_thread")]
async fn a_second_account_from_a_device_runs_on_its_own_key_only() {
    let Some(pool) = pool().await else { return };
    let (base, _) = stand_in().await;
    let at = server(&pool, &base, OURS).await;
    let (email, key) = account(&pool, "free").await;
    pool.get().await.unwrap().execute("UPDATE accounts SET included_off = true WHERE email = $1", &[&email]).await.unwrap();
    let (s, out) = chat(&at, &key, None, MODEL, "Hi").await;
    assert_eq!((s, reason(&out)), (402, "included_calls_device".into()), "{out}");
    assert_eq!(chat(&at, &key, Some(THEIRS), MODEL, "Hi").await.0, 200, "its own key runs");
}

/// What the free plan spent on our key this month, and the accounts that pay.
#[tokio::test(flavor = "multi_thread")]
async fn the_free_spend_counts_free_calls_on_our_key() {
    let Some(pool) = pool().await else { return };
    let (spent, paying) = morphscreen_api::included::free_spend(&pool).await.unwrap();
    let (email, _) = account(&pool, "free").await;
    let c = pool.get().await.unwrap();
    c.execute(
        "INSERT INTO calls (account_id, project_id, key_id, at, endpoint, model, outcome, counted, ms, ours, cost)
         SELECT a.id, p.id, k.id, now(), 'chat', 'deepseek/deepseek-v4.1-flash', 'done', true, 900, true, 1.25
         FROM accounts a JOIN projects p ON p.account_id = a.id JOIN api_keys k ON k.project_id = p.id WHERE a.email = $1",
        &[&email],
    )
    .await
    .unwrap();
    // A Build plan given by the admin pays nothing, so it raises nothing; one a subscription pays for does.
    let (given, _) = account(&pool, "build").await;
    assert_eq!(morphscreen_api::included::free_spend(&pool).await.unwrap().1, paying, "a plan given, not paid for");
    let id: i64 = c.query_one("SELECT id FROM accounts WHERE email = $1", &[&given]).await.unwrap().get(0);
    c.execute("INSERT INTO subscriptions (id, account_id, plan, yearly, currency, status) VALUES ($1, $2, 'build', false, 'USD', 'active')", &[&format!("sub_spend{}{id}", std::process::id()), &id]).await.unwrap();
    let (after, paying_after) = morphscreen_api::included::free_spend(&pool).await.unwrap();
    assert!((after - spent - 1.25).abs() < 0.01 || after - spent > 1.25, "{spent} then {after}");
    assert!(paying_after > paying, "a Build account a subscription pays for: {paying} then {paying_after}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_low_balance_on_our_key_is_said_once_and_pauses_the_trial() {
    let Some(pool) = pool().await else { return };
    let (base, _) = stand_in().await;
    let before: i64 = pool.get().await.unwrap().query_one("SELECT count(*) FROM events WHERE name = 'credit_low'", &[]).await.unwrap().get(0);
    let paused = Arc::new(std::sync::atomic::AtomicBool::new(false));
    morphscreen_api::included::keep_watch(base, OURS.into(), 10.0, 3.0, paused.clone(), Some(pool.clone()));
    let mut after = before;
    for _ in 0..50 {
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        after = pool.get().await.unwrap().query_one("SELECT count(*) FROM events WHERE name = 'credit_low'", &[]).await.unwrap().get(0);
        if after > before {
            break;
        }
    }
    assert_eq!(after, before + 1, "$0.50 left, under the $10 warning");
    assert!(paused.load(std::sync::atomic::Ordering::Relaxed), "and under the $3 reserve: the trial waits");
}

/// A call on our key that its reader leaves once the answer has started
/// counts, as one on our model: we paid for it, and hanging up just before
/// the end used to make the included model free (and unlimited). One on the
/// customer's own key, left the same way, still doesn't.
#[tokio::test(flavor = "multi_thread")]
async fn a_call_on_our_key_left_part_way_still_counts() {
    let Some(pool) = pool().await else { return };
    let (base, _) = stand_in().await;
    let at = server(&pool, &base, OURS).await;
    let (email, key) = account(&pool, "free").await;
    let leave = |theirs: Option<&'static str>| {
        let (at, key) = (at.clone(), key.clone());
        async move {
            let mut r = reqwest::Client::new().post(format!("{at}/v1/chat/completions")).header("x-morphscreen-key", &key).body(json!({ "model": MODEL, "stream": true, "messages": [{ "role": "user", "content": "slow" }], "morphscreen": { "packs": [] } }).to_string());
            if let Some(t) = theirs {
                r = r.header("authorization", format!("Bearer {t}"));
            }
            let mut res = r.send().await.unwrap();
            // Read until the answer's first words arrive, then hang up.
            let mut got = String::new();
            while !got.contains("Card") {
                got.push_str(&String::from_utf8_lossy(&res.chunk().await.unwrap().unwrap()));
            }
            drop(res);
        }
    };
    leave(None).await;
    leave(Some(THEIRS)).await;
    tokio::time::sleep(std::time::Duration::from_secs(4)).await;
    let c = pool.get().await.unwrap();
    let rows: Vec<(String, bool, bool)> = c
        .query("SELECT c.outcome, c.counted, c.ours FROM calls c JOIN accounts a ON a.id = c.account_id WHERE a.email = $1 ORDER BY c.id", &[&email])
        .await
        .unwrap()
        .iter()
        .map(|r| (r.get(0), r.get(1), r.get(2)))
        .collect();
    assert_eq!(rows, [("gone".to_string(), true, true), ("gone".to_string(), false, false)], "ours counted, theirs not");
    let included: i64 = c.query_one("SELECT coalesce(sum(u.included), 0)::bigint FROM usage_daily u JOIN accounts a ON a.id = u.account_id WHERE a.email = $1", &[&email]).await.unwrap().get(0);
    assert_eq!(included, 1, "one of the month's calls on our model used");
}
