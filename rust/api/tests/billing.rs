//! Billing (roadmap G11) on a real database (MORPHSCREEN_DATABASE_URL;
//! skipped without it) and a stand-in for Razorpay's API that keeps every
//! call. Each flow's webhooks are signed as Razorpay signs them and each is
//! sent twice: subscribe, renew, fail and recover, the end of retries,
//! cancel, change plan, refund, and a month's extra calls.

mod common;

use axum::body::Bytes;
use axum::extract::{Path, State};
use axum::http::Method;
use axum::routing::any;
use axum::{Json, Router};
use common::{mail_server, mails_to, serve, Mails};
use hmac::{Hmac, Mac};
use morphscreen_api::billing::{bill_extra, Billing};
use morphscreen_api::mail::Mailer;
use morphscreen_api::meter::Meter;
use morphscreen_api::{accounts, db, Api};
use serde_json::{json, Value};
use sha2::Sha256;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

const SECRET: &str = "whsec_test";
/// While set, the stand-in says a subscription is authenticated (a UPI mandate set up, its first charge still on its way).
static AUTHENTICATED: AtomicBool = AtomicBool::new(false);

type Calls = Arc<Mutex<Vec<(String, String, Value)>>>;

async fn pool() -> Option<deadpool_postgres::Pool> {
    let Ok(url) = std::env::var("MORPHSCREEN_DATABASE_URL") else {
        eprintln!("skipped: set MORPHSCREEN_DATABASE_URL to run the billing tests");
        return None;
    };
    let pool = db::pool(&url).unwrap();
    db::migrate(&pool).await.unwrap();
    Some(pool)
}

/// Razorpay's API as far as billing uses it, each call kept.
async fn razorpay() -> (String, Calls) {
    let calls: Calls = Arc::default();
    async fn answer(State(calls): State<Calls>, method: Method, Path(path): Path<String>, body: Bytes) -> Json<Value> {
        static N: AtomicU32 = AtomicU32::new(0);
        let n = N.fetch_add(1, Ordering::Relaxed);
        let b: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);
        calls.lock().unwrap().push((method.to_string(), format!("/{path}"), b.clone()));
        let p: Vec<&str> = path.split('/').collect();
        Json(match (method.as_str(), p.as_slice()) {
            ("POST", ["plans"]) => json!({ "id": format!("plan_t{}{n}", std::process::id()), "item": b["item"] }),
            ("POST", ["subscriptions"]) => json!({ "id": format!("sub_t{}{n}", std::process::id()), "status": "created", "short_url": "https://rzp.test/pay" }),
            ("PATCH", ["subscriptions", id]) => json!({ "id": id, "status": "active" }),
            ("GET", ["subscriptions", id]) => json!({ "id": id, "status": if AUTHENTICATED.load(Ordering::Relaxed) { "authenticated" } else { "active" }, "plan_id": "plan_not_ours", "current_end": 1_792_600_000 }),
            ("POST", ["subscriptions", id, "cancel"]) => json!({ "id": id, "status": "active", "current_end": 1_900_000_000 }),
            ("POST", ["subscriptions", _, "addons"]) => json!({ "id": format!("ao_t{n}"), "item": b["item"] }),
            ("POST", ["payments", id, "refund"]) => json!({ "id": format!("rfnd_t{n}"), "payment_id": id, "status": "processed" }),
            _ => json!({ "error": { "description": "not in the stand-in" } }),
        })
    }
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let at = format!("http://{}/v1", l.local_addr().unwrap());
    let router = Router::new().route("/v1/{*path}", any(answer)).with_state(calls.clone());
    tokio::spawn(async move { axum::serve(l, router).await.unwrap() });
    (at, calls)
}

struct World {
    at: String,
    pool: deadpool_postgres::Pool,
    calls: Calls,
    mails: Mails,
    billing: Arc<Billing>,
}

async fn world(pool: deadpool_postgres::Pool) -> World {
    let (base, calls) = razorpay().await;
    let (smtp, mails) = mail_server(Arc::new(AtomicBool::new(false))).await;
    let mut b = Billing::new("rzp_test_k", "s", SECRET);
    b.base = base;
    let billing = Arc::new(b);
    let mut api = Api::new(None);
    api.meter = Some(Arc::new(Meter::new(pool.clone())));
    api.mailer = Some(Arc::new(Mailer::new(&smtp, "MorphScreen <support@morphscreen.com>").unwrap()));
    api.billing = Some(billing.clone());
    World { at: serve(api).await, pool, calls, mails, billing }
}

/// A free account signed in to the dashboard: (id, email, session).
async fn customer(pool: &deadpool_postgres::Pool) -> (i64, String, String) {
    static N: AtomicU32 = AtomicU32::new(0);
    let email = format!("pay{}x{}@test.morphscreen.com", std::process::id(), N.fetch_add(1, Ordering::Relaxed));
    let id = accounts::create_account(pool, &email, "free").await.unwrap();
    let session = format!("{id:064}");
    pool.get().await.unwrap().execute("INSERT INTO sessions (hash, account_id, kind, expires_at) VALUES ($1, $2, 'dashboard', now() + interval '1 day')", &[&accounts::hash(&session), &id]).await.unwrap();
    (id, email, session)
}

async fn ask(w: &World, method: &str, path: &str, session: &str, body: Value) -> (u16, Value) {
    let c = reqwest::Client::new();
    let r = if method == "GET" { c.get(format!("{}{path}", w.at)) } else { c.post(format!("{}{path}", w.at)).body(body.to_string()) };
    let res = r.header("cookie", format!("ms_session={session}")).send().await.unwrap();
    (res.status().as_u16(), res.json().await.unwrap_or(Value::Null))
}

fn sign(body: &str) -> String {
    let mut mac = Hmac::<Sha256>::new_from_slice(SECRET.as_bytes()).unwrap();
    mac.update(body.as_bytes());
    mac.finalize().into_bytes().iter().map(|x| format!("{x:02x}")).collect()
}

/// A webhook as Razorpay sends it, sent twice; the second answer.
async fn hook(w: &World, id: &str, event: &str, payload: Value) -> Value {
    let body = json!({ "entity": "event", "account_id": "acc_test", "event": event, "contains": payload.as_object().unwrap().keys().collect::<Vec<_>>(), "payload": payload, "created_at": 1_790_000_000 }).to_string();
    let mut last = Value::Null;
    for _ in 0..2 {
        let res = reqwest::Client::new()
            .post(format!("{}/v1/billing/razorpay", w.at))
            .header("x-razorpay-signature", sign(&body))
            .header("x-razorpay-event-id", format!("evt_{}_{id}", std::process::id()))
            .body(body.clone())
            .send()
            .await
            .unwrap();
        assert_eq!(res.status().as_u16(), 200);
        last = res.json().await.unwrap();
    }
    assert_eq!(last, json!({ "handled": "before" }), "the second delivery of {event} changed nothing");
    last
}

fn subscription(id: &str, plan: &str, status: &str, paid: i64) -> Value {
    json!({ "entity": { "id": id, "entity": "subscription", "plan_id": plan, "status": status, "current_start": 1_790_000_000, "current_end": 1_792_600_000, "paid_count": paid, "notes": {} } })
}

fn payment(id: &str, amount: i64) -> Value {
    json!({ "entity": { "id": id, "entity": "payment", "amount": amount, "currency": "INR", "status": "captured" } })
}

async fn plan_of(w: &World, account: i64) -> (String, bool) {
    let r = w.pool.get().await.unwrap().query_one("SELECT plan, yearly FROM accounts WHERE id = $1", &[&account]).await.unwrap();
    (r.get(0), r.get(1))
}

async fn events(w: &World, account: i64) -> Vec<String> {
    w.pool.get().await.unwrap().query("SELECT name FROM events WHERE account_id = $1 ORDER BY id", &[&account]).await.unwrap().iter().map(|r| r.get(0)).collect()
}

/// Subscribes an account to Build in rupees and walks it to active: (subscription, Razorpay's plan).
async fn subscribed(w: &World, account: i64, session: &str) -> (String, String) {
    let (s, v) = ask(w, "POST", "/v1/billing/subscribe", session, json!({ "plan": "build", "yearly": false, "currency": "INR" })).await;
    assert_eq!((s, &v["pay_at"]), (200, &json!("https://rzp.test/pay")), "{v}");
    let sub = v["subscription"].as_str().unwrap().to_string();
    let calls = w.calls.lock().unwrap().clone();
    let made = calls.iter().find(|(m, p, b)| m == "POST" && p == "/subscriptions" && b["notes"]["account"] == json!(account.to_string())).expect("the subscription");
    let plan = made.2["plan_id"].as_str().unwrap().to_string();
    assert_eq!(made.2["total_count"], json!(120));
    hook(w, &format!("{sub}-auth"), "subscription.authenticated", json!({ "subscription": subscription(&sub, &plan, "authenticated", 0) })).await;
    hook(w, &format!("{sub}-act"), "subscription.activated", json!({ "subscription": subscription(&sub, &plan, "active", 0) })).await;
    hook(w, &format!("{sub}-c1"), "subscription.charged", json!({ "subscription": subscription(&sub, &plan, "active", 1), "payment": payment(&format!("pay_{sub}1"), 399_900) })).await;
    (sub, plan)
}

#[tokio::test(flavor = "multi_thread")]
async fn subscribe_renew_fail_recover_and_cancel() {
    let Some(pool) = pool().await else { return };
    let w = world(pool).await;
    let (account, email, session) = customer(&w.pool).await;
    let (s, v) = ask(&w, "GET", "/v1/billing", &session, json!({})).await;
    assert_eq!((s, &v["plan"], &v["prices"][0]["INR"]["month"]), (200, &json!("free"), &json!(399_900)), "{v}");
    assert_eq!(ask(&w, "GET", "/v1/billing", "nobody", json!({})).await.0, 401, "signed in or nothing");

    let (sub, plan) = subscribed(&w, account, &session).await;
    let kept: (String, i64) = {
        let r = w.pool.get().await.unwrap().query_one("SELECT currency, amount FROM razorpay_plans WHERE id = $1", &[&plan]).await.unwrap();
        (r.get(0), r.get(1))
    };
    assert_eq!(kept, ("INR".into(), 399_900), "₹3,999 in paise, the plan everyone's subscription uses");
    assert_eq!(plan_of(&w, account).await, ("build".into(), false), "the plan starts with the payment");
    assert_eq!(ask(&w, "POST", "/v1/billing/subscribe", &session, json!({ "plan": "scale" })).await.0, 409, "one plan at a time");

    hook(&w, &format!("{sub}-c2"), "subscription.charged", json!({ "subscription": subscription(&sub, &plan, "active", 2), "payment": payment(&format!("pay_{sub}2"), 399_900) })).await;
    hook(&w, &format!("{sub}-p"), "subscription.pending", json!({ "subscription": subscription(&sub, &plan, "pending", 2) })).await;
    assert!(mails_to(&w.mails, &email, 1).await[0].contains("Subject: MorphScreen: your payment didn't go through"));
    assert_eq!(plan_of(&w, account).await.0, "build", "the plan goes on while Razorpay retries");
    hook(&w, &format!("{sub}-c3"), "subscription.charged", json!({ "subscription": subscription(&sub, &plan, "active", 3), "payment": payment(&format!("pay_{sub}3"), 399_900) })).await;

    let (s, v) = ask(&w, "POST", "/v1/billing/cancel", &session, json!({})).await;
    assert_eq!((s, &v["cancelled"]), (200, &json!(true)));
    assert!(w.calls.lock().unwrap().iter().any(|(m, p, b)| m == "POST" && *p == format!("/subscriptions/{sub}/cancel") && b["cancel_at_cycle_end"] == json!(1)), "at the end of what's paid");
    assert_eq!(plan_of(&w, account).await.0, "build", "until then");
    hook(&w, &format!("{sub}-x"), "subscription.cancelled", json!({ "subscription": subscription(&sub, &plan, "cancelled", 3) })).await;
    assert_eq!(plan_of(&w, account).await.0, "free");
    assert!(mails_to(&w.mails, &email, 2).await[1].contains("Subject: MorphScreen: your plan has ended"));
    assert_eq!(
        events(&w, account).await,
        ["plan_changed", "plan_started", "plan_renewed", "payment_failed", "plan_renewed", "plan_changed", "plan_cancelled"],
        "each once, however often Razorpay sent it"
    );
    let paid: i64 = w.pool.get().await.unwrap().query_one("SELECT count(*) FROM payments WHERE account_id = $1", &[&account]).await.unwrap().get(0);
    assert_eq!(paid, 3);
}

#[tokio::test(flavor = "multi_thread")]
async fn when_retries_run_out_the_plan_goes_back_to_free() {
    let Some(pool) = pool().await else { return };
    let w = world(pool).await;
    let (account, email, session) = customer(&w.pool).await;
    let (sub, plan) = subscribed(&w, account, &session).await;
    hook(&w, &format!("{sub}-p"), "subscription.pending", json!({ "subscription": subscription(&sub, &plan, "pending", 1) })).await;
    hook(&w, &format!("{sub}-h"), "subscription.halted", json!({ "subscription": subscription(&sub, &plan, "halted", 1) })).await;
    assert_eq!(plan_of(&w, account).await.0, "free");
    assert!(mails_to(&w.mails, &email, 2).await[1].contains("Subject: MorphScreen: your plan has stopped"));
    // Paid again later: the plan comes back.
    hook(&w, &format!("{sub}-back"), "subscription.charged", json!({ "subscription": subscription(&sub, &plan, "active", 2), "payment": payment(&format!("pay_{sub}9"), 399_900) })).await;
    assert_eq!(plan_of(&w, account).await.0, "build");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_plan_change_takes_effect_at_once() {
    let Some(pool) = pool().await else { return };
    let w = world(pool).await;
    let (account, _, session) = customer(&w.pool).await;
    let (sub, _) = subscribed(&w, account, &session).await;
    let (s, v) = ask(&w, "POST", "/v1/billing/change", &session, json!({ "plan": "scale", "yearly": true })).await;
    assert_eq!(s, 200, "{v}");
    assert_eq!(plan_of(&w, account).await, ("scale".into(), true), "at once, the quota with it");
    let calls = w.calls.lock().unwrap().clone();
    let patch = calls.iter().find(|(m, p, _)| m == "PATCH" && *p == format!("/subscriptions/{sub}")).expect("the update");
    assert_eq!(patch.2["schedule_change_at"], json!("now"));
    let new_plan = patch.2["plan_id"].as_str().unwrap();
    let r = w.pool.get().await.unwrap().query_one("SELECT plan, yearly, amount FROM razorpay_plans WHERE id = $1", &[&new_plan]).await.unwrap();
    assert_eq!((r.get::<_, String>(0), r.get::<_, bool>(1), r.get::<_, i64>(2)), ("scale".into(), true, 38_399_000), "Scale, yearly, in paise");
    assert_eq!(ask(&w, "POST", "/v1/billing/change", &customer(&w.pool).await.2, json!({ "plan": "build" })).await.0, 409, "nothing to change without a plan");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_refund_is_recorded_once_and_a_forged_webhook_does_nothing() {
    let Some(pool) = pool().await else { return };
    let w = world(pool).await;
    let (account, _, session) = customer(&w.pool).await;
    let (sub, _) = subscribed(&w, account, &session).await;
    let pay = format!("pay_{sub}1");
    let r = w.billing.refund(&pay, Some(100_000)).await.unwrap();
    assert_eq!(r["status"], json!("processed"));
    assert!(w.billing.refund("not-a-payment", None).await.is_err());
    hook(&w, &format!("{sub}-r"), "refund.processed", json!({ "refund": { "entity": { "id": "rfnd_1", "payment_id": pay, "amount": 100_000, "currency": "INR" } } })).await;
    assert_eq!(events(&w, account).await.iter().filter(|e| *e == "refunded").count(), 1);

    let body = json!({ "event": "subscription.cancelled", "payload": { "subscription": subscription(&sub, "plan_x", "cancelled", 1) } }).to_string();
    let res = reqwest::Client::new().post(format!("{}/v1/billing/razorpay", w.at)).header("x-razorpay-signature", "00".repeat(32)).body(body).send().await.unwrap();
    assert_eq!(res.status().as_u16(), 400, "not Razorpay's signature");
    assert_eq!(plan_of(&w, account).await.0, "build", "and nothing changed");
}

/// Last month's calls past the plan: one add-on for the total, once.
#[tokio::test(flavor = "multi_thread")]
async fn a_months_extra_calls_are_billed_once() {
    let Some(pool) = pool().await else { return };
    let w = world(pool).await;
    let (account, _, session) = customer(&w.pool).await;
    let (sub, _) = subscribed(&w, account, &session).await;
    w.pool
        .get()
        .await
        .unwrap()
        .execute("INSERT INTO usage_daily (account_id, day, calls) VALUES ($1, (date_trunc('month', now() AT TIME ZONE 'utc') - interval '1 month')::date + 5, 26500)", &[&account])
        .await
        .unwrap();
    bill_extra(&w.billing, &w.pool).await.unwrap();
    bill_extra(&w.billing, &w.pool).await.unwrap();
    let addons: Vec<Value> = w.calls.lock().unwrap().iter().filter(|(_, p, _)| *p == format!("/subscriptions/{sub}/addons")).map(|c| c.2.clone()).collect();
    assert_eq!(addons.len(), 1, "once");
    assert_eq!((&addons[0]["item"]["amount"], &addons[0]["item"]["currency"], &addons[0]["quantity"]), (&json!(30_000), &json!("INR"), &json!(1)), "1,500 calls at ₹0.20");
    assert!(addons[0]["item"]["name"].as_str().unwrap().starts_with("1,500 calls past "));
}

/// A deletion stops the plan being charged first.
#[tokio::test(flavor = "multi_thread")]
async fn deleting_an_account_cancels_its_plan_first() {
    let Some(pool) = pool().await else { return };
    let w = world(pool).await;
    let (account, _, session) = customer(&w.pool).await;
    let (sub, _) = subscribed(&w, account, &session).await;
    w.billing.cancel_now(&w.pool, account).await.unwrap();
    assert!(w.calls.lock().unwrap().iter().any(|(m, p, b)| m == "POST" && *p == format!("/subscriptions/{sub}/cancel") && b["cancel_at_cycle_end"] == json!(0)), "at once");
    let status: String = w.pool.get().await.unwrap().query_one("SELECT status FROM subscriptions WHERE id = $1", &[&sub]).await.unwrap().get(0);
    assert_eq!(status, "cancelled");
}

/// Checkout's answer on the dashboard (it used to send people to Razorpay's
/// own page, which never came back): a forged answer or another account's
/// changes nothing; a real one starts the plan as soon as Razorpay says the
/// subscription is active, without waiting for the webhook.
#[tokio::test]
async fn checkout_answers_on_the_dashboard_and_the_plan_starts_at_once() {
    let Some(pool) = pool().await else { return };
    let w = world(pool).await;
    let (id, _, session) = customer(&w.pool).await;
    let (_, _, other) = customer(&w.pool).await;
    let (st, v) = ask(&w, "POST", "/v1/billing/subscribe", &session, json!({ "plan": "build" })).await;
    assert_eq!((st, &v["key"]), (200, &json!("rzp_test_k")), "{v}");
    let sub = v["subscription"].as_str().unwrap().to_string();
    let pay = format!("pay_t{}", std::process::id());
    let signed = |secret: &str| {
        let mut mac = Hmac::<Sha256>::new_from_slice(secret.as_bytes()).unwrap();
        mac.update(format!("{pay}|{sub}").as_bytes());
        mac.finalize().into_bytes().iter().map(|x| format!("{x:02x}")).collect::<String>()
    };
    let answer = |signature: String| json!({ "payment": pay, "subscription": sub, "signature": signature });

    let (st, v) = ask(&w, "POST", "/v1/billing/confirm", &session, answer(signed("not-the-key-secret"))).await;
    assert_eq!((st, v["error"]["type"].as_str()), (400, Some("invalid_signature")), "forged");
    assert_eq!(ask(&w, "POST", "/v1/billing/confirm", &other, answer(signed("s"))).await.0, 404, "another account's subscription");
    assert_eq!(plan_of(&w, id).await, ("free".into(), false));

    AUTHENTICATED.store(true, Ordering::Relaxed);
    assert_eq!(ask(&w, "POST", "/v1/billing/confirm", &session, answer(signed("s"))).await, (200, json!({ "status": "authenticated", "plan": "free" })), "the first charge still on its way");
    AUTHENTICATED.store(false, Ordering::Relaxed);
    assert_eq!(ask(&w, "POST", "/v1/billing/confirm", &session, answer(signed("s"))).await, (200, json!({ "status": "active", "plan": "build" })));
    assert_eq!(plan_of(&w, id).await, ("build".into(), false));
    assert!(w.calls.lock().unwrap().iter().any(|(m, p, _)| m == "GET" && *p == format!("/subscriptions/{sub}")), "Razorpay was asked where it stands");
    let (_, b) = ask(&w, "GET", "/v1/billing", &session, Value::Null).await;
    assert_eq!(b["subscription"]["status"], json!("active"));
}
