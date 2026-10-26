//! One customer from the sign-up form to a refund (roadmap V1), on a real
//! database (MORPHSCREEN_DATABASE_URL; skipped without it) with the stand-ins
//! the other tests use: Cloudflare Turnstile, the mail server, a recorded
//! model and Razorpay's API. Each step leaves what the tracking plan
//! (docs/tracking.md) reads, and the plan's own numbers count it at the end.

mod common;

use axum::body::Bytes;
use axum::extract::{Path, State};
use axum::http::Method;
use axum::routing::{any, post};
use axum::{Json, Router};
use common::{mail_server, mails_to, serve};
use hmac::{Hmac, Mac};
use morphscreen_api::billing::Billing;
use morphscreen_api::mail::Mailer;
use morphscreen_api::meter::Meter;
use morphscreen_api::replay::{Pace, Recording, Replay};
use morphscreen_api::signup::Signup;
use morphscreen_api::{analytics, db, Api};
use serde_json::{json, Value};
use sha2::Sha256;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

const WEBHOOK_SECRET: &str = "whsec_journey";

type Calls = Arc<Mutex<Vec<(String, String, Value)>>>;

async fn turnstile() -> String {
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let at = format!("http://{}/siteverify", l.local_addr().unwrap());
    let router = Router::new().route("/siteverify", post(|body: String| async move { Json(json!({ "success": body.contains("secret=ts") && body.contains("response=pass") })) }));
    tokio::spawn(async move { axum::serve(l, router).await.unwrap() });
    at
}

/// Razorpay's API, as far as a subscription and a refund use it.
async fn razorpay() -> (String, Calls) {
    let calls: Calls = Arc::default();
    async fn answer(State(calls): State<Calls>, method: Method, Path(path): Path<String>, body: Bytes) -> Json<Value> {
        static N: AtomicU32 = AtomicU32::new(0);
        let n = N.fetch_add(1, Ordering::Relaxed);
        let b: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);
        calls.lock().unwrap().push((method.to_string(), format!("/{path}"), b.clone()));
        let p: Vec<&str> = path.split('/').collect();
        Json(match (method.as_str(), p.as_slice()) {
            ("POST", ["plans"]) => json!({ "id": format!("plan_j{}{n}", std::process::id()), "item": b["item"] }),
            ("POST", ["subscriptions"]) => json!({ "id": format!("sub_j{}{n}", std::process::id()), "status": "created", "short_url": "https://rzp.test/pay" }),
            ("POST", ["payments", id, "refund"]) => json!({ "id": format!("rfnd_j{n}"), "payment_id": id, "status": "processed" }),
            _ => json!({ "error": { "description": "not in the stand-in" } }),
        })
    }
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let at = format!("http://{}/v1", l.local_addr().unwrap());
    let router = Router::new().route("/v1/{*path}", any(answer)).with_state(calls.clone());
    tokio::spawn(async move { axum::serve(l, router).await.unwrap() });
    (at, calls)
}

/// A webhook as Razorpay signs and sends it.
async fn hook(at: &str, id: &str, event: &str, payload: Value) {
    let body = json!({ "entity": "event", "event": event, "contains": payload.as_object().unwrap().keys().collect::<Vec<_>>(), "payload": payload, "created_at": 1_790_000_000 }).to_string();
    let mut mac = Hmac::<Sha256>::new_from_slice(WEBHOOK_SECRET.as_bytes()).unwrap();
    mac.update(body.as_bytes());
    let signature: String = mac.finalize().into_bytes().iter().map(|x| format!("{x:02x}")).collect();
    let res = reqwest::Client::new().post(format!("{at}/v1/billing/razorpay")).header("x-razorpay-signature", signature).header("x-razorpay-event-id", format!("evt_j{}_{id}", std::process::id())).body(body).send().await.unwrap();
    assert_eq!(res.status().as_u16(), 200, "{event}");
}

async fn send(method: &str, url: String, session: Option<&str>, body: Option<Value>) -> (u16, Value, reqwest::header::HeaderMap) {
    let c = reqwest::Client::new();
    let mut r = if method == "GET" { c.get(url) } else { c.post(url) };
    r = r.header("x-forwarded-for", "203.0.113.77");
    if let Some(s) = session {
        r = r.header("cookie", format!("ms_session={s}"));
    }
    if let Some(b) = body {
        r = r.body(b.to_string());
    }
    let res = r.send().await.unwrap();
    let (status, headers) = (res.status().as_u16(), res.headers().clone());
    (status, res.json().await.unwrap_or(Value::Null), headers)
}

/// The tracking plan's number by its name, as the admin reads it.
async fn number(pool: &deadpool_postgres::Pool, title: &str) -> Value {
    let n = analytics::numbers().into_iter().find(|n| n.title == title).unwrap_or_else(|| panic!("no number called {title}"));
    let c = pool.get().await.unwrap();
    analytics::run(&c, &n).await.unwrap()
}

/// The row whose column `key` is `value`, as column -> value.
fn row(v: &Value, key: &str, value: &Value) -> Option<serde_json::Map<String, Value>> {
    let cols: Vec<&str> = v["columns"].as_array().unwrap().iter().map(|c| c.as_str().unwrap()).collect();
    let k = cols.iter().position(|c| *c == key)?;
    v["rows"].as_array().unwrap().iter().find(|r| &r[k] == value).map(|r| cols.iter().zip(r.as_array().unwrap()).map(|(c, x)| (c.to_string(), x.clone())).collect())
}

#[tokio::test(flavor = "multi_thread")]
async fn from_the_sign_up_form_to_a_refund() {
    let Ok(url) = std::env::var("MORPHSCREEN_DATABASE_URL") else {
        eprintln!("skipped: set MORPHSCREEN_DATABASE_URL to run the journey");
        return;
    };
    let pool = db::pool(&url).unwrap();
    db::migrate(&pool).await.unwrap();
    let (smtp, mails) = mail_server(Arc::new(AtomicBool::new(false))).await;
    let (rzp, rzp_calls) = razorpay().await;
    let mut replay = Replay::new(Pace::None);
    replay.add("j/ok", Recording { text: "<Card title=\"Lisbon\">\nTwo days.\n</Card>\n".into(), ms: 0, tokens: 12, prompt_tokens: 20, truncated: false, packs: Vec::new() });
    let mut api = Api::new(Some(replay));
    api.trust_proxy = true;
    api.meter = Some(Arc::new(Meter::new(pool.clone())));
    api.mailer = Some(Arc::new(Mailer::new(&smtp, "MorphScreen <support@morphscreen.com>").unwrap()));
    let mut s = Signup::default();
    s.turnstile = Some(("ts".into(), turnstile().await));
    s.app_url = "https://app.morphscreen.test".into();
    s.takes_mail = Arc::new(|_| Box::pin(async { true }));
    api.signup = Arc::new(s);
    let mut b = Billing::new("rzp_test_j", "s", WEBHOOK_SECRET);
    b.base = rzp;
    let billing = Arc::new(b);
    api.billing = Some(billing.clone());
    let at = serve(api).await;
    let source = format!("journey{}", std::process::id());
    let email = format!("journey{}@example.org", std::process::id());

    // 1. The form: a link by mail.
    let form = json!({ "email": email, "consent": "2026-10-26", "turnstile": "pass", "device": format!("journey-device-{}", std::process::id()), "from": { "utm_source": source } });
    assert_eq!(send("POST", format!("{at}/v1/signup"), None, Some(form)).await.0, 202);
    let mail = mails_to(&mails, &email, 1).await.pop().expect("the link");
    let token: String = mail.split("/verify#t=").nth(1).unwrap().chars().take(64).collect();

    // 2. The link opened: the account, its first key, a session.
    let (st, v, headers) = send("POST", format!("{at}/v1/signup/verify"), None, Some(json!({ "token": token }))).await;
    assert_eq!(st, 200, "{v}");
    let key = v["key"].as_str().unwrap().to_string();
    let session = headers.get_all("set-cookie").iter().find_map(|c| c.to_str().ok()?.strip_prefix("ms_session=").map(|r| r.split(';').next().unwrap().to_string())).unwrap();
    assert!(mails_to(&mails, &email, 2).await[1].contains("Subject: Your first MorphScreen call"));

    // 3. The first call, on that key.
    let res = reqwest::Client::new().post(format!("{at}/v1/chat/completions")).header("x-morphscreen-key", &key).body(json!({ "model": "replay/j/ok", "messages": [{ "role": "user", "content": "Plan a weekend in Lisbon" }] }).to_string()).send().await.unwrap();
    assert_eq!(res.status().as_u16(), 200);
    let (_, a, _) = send("GET", format!("{at}/v1/account"), Some(&session), None).await;
    assert_eq!((&a["usage"]["month_calls"], &a["plan"]), (&json!(1), &json!("free")), "{a}");
    let (_, calls, _) = send("GET", format!("{at}/v1/account/calls"), Some(&session), None).await;
    assert_eq!((&calls["calls"][0]["outcome"], &calls["calls"][0]["valid"]), (&json!("done"), &json!(true)));

    // 4. Subscribing: Razorpay's page, then its webhooks start the plan.
    let (st, v, _) = send("POST", format!("{at}/v1/billing/subscribe"), Some(&session), Some(json!({ "plan": "build", "currency": "INR" }))).await;
    assert_eq!((st, &v["pay_at"]), (200, &json!("https://rzp.test/pay")), "{v}");
    let sub = v["subscription"].as_str().unwrap().to_string();
    let plan = rzp_calls.lock().unwrap().iter().find(|(m, p, _)| m == "POST" && p == "/subscriptions").map(|(_, _, b)| b["plan_id"].as_str().unwrap().to_string()).unwrap();
    let subscription = |status: &str, paid: i64| json!({ "entity": { "id": sub, "entity": "subscription", "plan_id": plan, "status": status, "current_start": 1_790_000_000, "current_end": 1_792_600_000, "paid_count": paid, "notes": {} } });
    let pay = format!("pay_{sub}");
    hook(&at, "act", "subscription.activated", json!({ "subscription": subscription("active", 0) })).await;
    hook(&at, "c1", "subscription.charged", json!({ "subscription": subscription("active", 1), "payment": { "entity": { "id": pay, "entity": "payment", "amount": 399_900, "currency": "INR", "status": "captured" } } })).await;
    let (_, b, _) = send("GET", format!("{at}/v1/billing"), Some(&session), None).await;
    assert_eq!((&b["plan"], &b["subscription"]["status"]), (&json!("build"), &json!("active")), "{b}");
    assert_eq!(send("GET", format!("{at}/v1/account"), Some(&session), None).await.1["limits"]["monthly"], json!(25_000), "the quota follows the plan");

    // 5. A refund, as the admin makes it, and Razorpay's word that it went through.
    billing.refund(&pay, None).await.unwrap();
    assert!(rzp_calls.lock().unwrap().iter().any(|(m, p, _)| m == "POST" && *p == format!("/payments/{pay}/refund")));
    hook(&at, "rf", "refund.processed", json!({ "refund": { "entity": { "id": format!("rfnd_{sub}"), "payment_id": pay, "amount": 399_900, "currency": "INR" } } })).await;

    // What the tracking plan reads: the events, in order, and its numbers.
    let c = pool.get().await.unwrap();
    let names: Vec<String> = c.query("SELECT e.name FROM events e JOIN accounts a ON a.id = e.account_id WHERE a.email = $1 ORDER BY e.id", &[&email]).await.unwrap().iter().map(|r| r.get(0)).collect();
    assert_eq!(names, ["signed_up", "email_verified", "plan_changed", "plan_started", "refunded"]);
    let funnel = number(&pool, "The funnel").await;
    let r = row(&funnel, "source", &json!(source)).expect("this sign-up's source in the funnel");
    for step in ["signed_up", "verified", "made_a_key", "called_in_week_1", "paid"] {
        assert_eq!(r[step], json!(1), "{step}: {r:?}");
    }
    assert_eq!(r["called_in_week_2"], json!(0));
    let signups = number(&pool, "Sign-ups").await;
    assert!(row(&signups, "source", &json!(source)).is_some(), "the sign-up by its source");
    let payments = number(&pool, "Payments").await;
    let cols: Vec<&str> = payments["columns"].as_array().unwrap().iter().map(|c| c.as_str().unwrap()).collect();
    let name = cols.iter().position(|c| *c == "name").unwrap();
    for event in ["plan_started", "refunded"] {
        assert!(payments["rows"].as_array().unwrap().iter().any(|r| r[name] == json!(event)), "{event} in the payments");
    }
}
