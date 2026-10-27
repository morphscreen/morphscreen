//! Billing (roadmap G11) on a real database (MORPHSCREEN_DATABASE_URL;
//! skipped without it) and a stand-in for Razorpay's API that keeps every
//! call and each subscription's state, as Razorpay would. Each flow's
//! webhooks are signed as Razorpay signs them and each is sent twice:
//! subscribe, renew, fail and recover, the end of retries, cancel and keep,
//! a change now or from the end of the period, refund, a month's extra
//! calls; and what the review of 2026-10-27 found: webhooks out of order,
//! two checkouts at once, a webhook that never came.

mod common;

use axum::body::Bytes;
use axum::extract::{Path, State};
use axum::http::{Method, StatusCode};
use axum::routing::any;
use axum::{Json, Router};
use common::{mail_server, mails_to, serve, Mails};
use hmac::{Hmac, Mac};
use morphscreen_api::billing::{bill_extra, in_step, Billing};
use morphscreen_api::mail::Mailer;
use morphscreen_api::meter::Meter;
use morphscreen_api::{accounts, db, Api};
use serde_json::{json, Value};
use sha2::Sha256;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

const SECRET: &str = "whsec_test";
/// The end of the stand-in's current period: 27 Nov 2026.
const PERIOD_END: i64 = 1_795_737_600;

type Calls = Arc<Mutex<Vec<(String, String, Value)>>>;
/// Razorpay's subscriptions, as the stand-in keeps them.
type Subs = Arc<Mutex<HashMap<String, Value>>>;

async fn pool() -> Option<deadpool_postgres::Pool> {
    let Ok(url) = std::env::var("MORPHSCREEN_DATABASE_URL") else {
        eprintln!("skipped: set MORPHSCREEN_DATABASE_URL to run the billing tests");
        return None;
    };
    let pool = db::pool(&url).unwrap();
    db::migrate(&pool).await.unwrap();
    Some(pool)
}

/// Razorpay's API as far as billing uses it, each call kept, each subscription's state too.
async fn razorpay() -> (String, Calls, Subs) {
    let calls: Calls = Arc::default();
    let subs: Subs = Arc::default();
    async fn answer(State((calls, subs)): State<(Calls, Subs)>, method: Method, Path(path): Path<String>, body: Bytes) -> (StatusCode, Json<Value>) {
        static N: AtomicU32 = AtomicU32::new(0);
        let n = N.fetch_add(1, Ordering::Relaxed);
        let b: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);
        calls.lock().unwrap().push((method.to_string(), format!("/{path}"), b.clone()));
        let p: Vec<&str> = path.split('/').collect();
        let mut subs = subs.lock().unwrap();
        let ok = |v: Value| (StatusCode::OK, Json(v));
        match (method.as_str(), p.as_slice()) {
            ("POST", ["plans"]) => ok(json!({ "id": format!("plan_t{}{n}", std::process::id()), "item": b["item"] })),
            ("POST", ["subscriptions"]) => {
                let id = format!("sub_t{}{n}", std::process::id());
                let s = json!({ "id": id, "entity": "subscription", "plan_id": b["plan_id"], "status": "created", "start_at": b["start_at"], "short_url": "https://rzp.test/pay", "payment_method": null, "current_start": null, "current_end": null });
                subs.insert(id, s.clone());
                ok(s)
            }
            // Another test's subscription (they share the database): this Razorpay doesn't know it.
            ("GET", ["subscriptions", id]) => match subs.get(*id) {
                Some(s) => ok(s.clone()),
                None => (StatusCode::NOT_FOUND, Json(json!({ "error": { "description": "The id provided does not exist" } }))),
            },
            ("PATCH", ["subscriptions", id]) => match subs.get_mut(*id) {
                Some(s) if s["payment_method"] == json!("upi") => (StatusCode::BAD_REQUEST, Json(json!({ "error": { "description": "subscriptions cannot be updated when payment mode is UPI" } }))),
                Some(s) => {
                    s["plan_id"] = b["plan_id"].clone();
                    ok(s.clone())
                }
                None => ok(json!({ "id": id, "status": "active" })),
            },
            ("POST", ["subscriptions", id, "cancel"]) => {
                let s = subs.entry(id.to_string()).or_insert_with(|| json!({ "id": id, "status": "active", "current_end": 1_900_000_000 }));
                if b["cancel_at_cycle_end"] != json!(1) {
                    s["status"] = json!("cancelled");
                }
                ok(s.clone())
            }
            ("POST", ["subscriptions", _, "addons"]) => ok(json!({ "id": format!("ao_t{n}"), "item": b["item"] })),
            ("POST", ["payments", id, "refund"]) => ok(json!({ "id": format!("rfnd_t{n}"), "payment_id": id, "status": "processed" })),
            _ => ok(json!({ "error": { "description": "not in the stand-in" } })),
        }
    }
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let at = format!("http://{}/v1", l.local_addr().unwrap());
    let router = Router::new().route("/v1/{*path}", any(answer)).with_state((calls.clone(), subs.clone()));
    tokio::spawn(async move { axum::serve(l, router).await.unwrap() });
    (at, calls, subs)
}

struct World {
    at: String,
    pool: deadpool_postgres::Pool,
    calls: Calls,
    subs: Subs,
    mails: Mails,
    billing: Arc<Billing>,
    mailer: Mailer,
}

async fn world(pool: deadpool_postgres::Pool) -> World {
    let (base, calls, subs) = razorpay().await;
    let (smtp, mails) = mail_server(Arc::new(AtomicBool::new(false))).await;
    let mut b = Billing::new("rzp_test_k", "s", SECRET);
    b.base = base;
    let billing = Arc::new(b);
    let mut api = Api::new(None);
    api.meter = Some(Arc::new(Meter::new(pool.clone())));
    api.mailer = Some(Arc::new(Mailer::new(&smtp, "MorphScreen <support@morphscreen.com>").unwrap()));
    api.billing = Some(billing.clone());
    World { at: serve(api).await, pool, calls, subs, mails, billing, mailer: Mailer::new(&smtp, "MorphScreen <support@morphscreen.com>").unwrap() }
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

/// A webhook as Razorpay sends it, made at `at`, sent twice; the second answer.
async fn hook_at(w: &World, id: &str, event: &str, payload: Value, at: i64) -> Value {
    let body = json!({ "entity": "event", "account_id": "acc_test", "event": event, "contains": payload.as_object().unwrap().keys().collect::<Vec<_>>(), "payload": payload, "created_at": at }).to_string();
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

async fn hook(w: &World, id: &str, event: &str, payload: Value) -> Value {
    hook_at(w, id, event, payload, 1_790_000_000).await
}

fn subscription(id: &str, plan: &str, status: &str, paid: i64) -> Value {
    json!({ "entity": { "id": id, "entity": "subscription", "plan_id": plan, "status": status, "current_start": 1_790_000_000, "current_end": PERIOD_END, "paid_count": paid, "notes": {} } })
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

/// The stand-in's subscription, as Razorpay would now say it is.
fn set(w: &World, id: &str, f: impl FnOnce(&mut Value)) {
    f(w.subs.lock().unwrap().get_mut(id).expect("a subscription the stand-in made"));
}

/// Subscribes an account to Build in rupees (by card) and walks it to active: (subscription, Razorpay's plan).
async fn subscribed(w: &World, account: i64, session: &str) -> (String, String) {
    let (s, v) = ask(w, "POST", "/v1/billing/subscribe", session, json!({ "plan": "build", "yearly": false, "currency": "INR" })).await;
    assert_eq!((s, &v["pay_at"]), (200, &json!("https://rzp.test/pay")), "{v}");
    let sub = v["subscription"].as_str().unwrap().to_string();
    let calls = w.calls.lock().unwrap().clone();
    let made = calls.iter().find(|(m, p, b)| m == "POST" && p == "/subscriptions" && b["notes"]["account"] == json!(account.to_string())).expect("the subscription");
    let plan = made.2["plan_id"].as_str().unwrap().to_string();
    assert_eq!(made.2["total_count"], json!(120));
    set(w, &sub, |s| {
        s["status"] = json!("active");
        s["payment_method"] = json!("card");
        s["current_start"] = json!(1_790_000_000);
        s["current_end"] = json!(PERIOD_END);
    });
    let mut active = subscription(&sub, &plan, "active", 1);
    active["entity"]["payment_method"] = json!("card");
    hook(w, &format!("{sub}-auth"), "subscription.authenticated", json!({ "subscription": subscription(&sub, &plan, "authenticated", 0) })).await;
    hook(w, &format!("{sub}-act"), "subscription.activated", json!({ "subscription": active.clone() })).await;
    hook(w, &format!("{sub}-c1"), "subscription.charged", json!({ "subscription": active, "payment": payment(&format!("pay_{sub}1"), 399_900) })).await;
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
    assert_eq!((s, &v["cancelled"], &v["until"]), (200, &json!(true), &json!("2026-11-27T00:00:00Z")), "{v}");
    assert!(w.calls.lock().unwrap().iter().any(|(m, p, b)| m == "POST" && *p == format!("/subscriptions/{sub}/cancel") && b["cancel_at_cycle_end"] == json!(1)), "at the end of what's paid");
    assert_eq!(plan_of(&w, account).await.0, "build", "until then");
    let (_, b) = ask(&w, "GET", "/v1/billing", &session, Value::Null).await;
    assert_eq!(b["subscription"]["ends_at"], json!("2026-11-27T00:00:00Z"), "the dashboard can say when it ends: {b}");
    assert_eq!(ask(&w, "POST", "/v1/billing/cancel", &session, json!({})).await.0, 409, "set to end already");
    hook(&w, &format!("{sub}-x"), "subscription.cancelled", json!({ "subscription": subscription(&sub, &plan, "cancelled", 3) })).await;
    assert_eq!(plan_of(&w, account).await.0, "free");
    assert!(mails_to(&w.mails, &email, 2).await[1].contains("Subject: MorphScreen: your plan has ended"));
    assert_eq!(
        events(&w, account).await,
        ["plan_changed", "plan_started", "plan_renewed", "payment_failed", "plan_renewed", "plan_cancelled", "plan_changed"],
        "each once, however often Razorpay sent it; the cancel when it was asked for"
    );
    let props: Value = w.pool.get().await.unwrap().query_one("SELECT props FROM events WHERE account_id = $1 AND name = 'plan_started'", &[&account]).await.unwrap().get(0);
    assert_eq!((&props["plan"], &props["yearly"], &props["amount"]), (&json!("build"), &json!(false), &json!(399_900)), "our plan's name, as the tracking plan says: {props}");
    let props: Value = w.pool.get().await.unwrap().query_one("SELECT props FROM events WHERE account_id = $1 AND name = 'plan_cancelled'", &[&account]).await.unwrap().get(0);
    assert_eq!((&props["plan"], &props["ends"]), (&json!("build"), &json!("2026-11-27T00:00:00Z")), "{props}");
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

/// Razorpay doesn't promise order. A late word about an old subscription
/// mustn't drop an account a newer one pays for, a late "activated" mustn't
/// undo a cancel, and billing never ends a plan the admin gave.
#[tokio::test(flavor = "multi_thread")]
async fn a_late_or_old_webhook_moves_nothing() {
    let Some(pool) = pool().await else { return };
    let w = world(pool).await;
    let (account, _, session) = customer(&w.pool).await;
    let (old, plan) = subscribed(&w, account, &session).await;
    hook_at(&w, &format!("{old}-x"), "subscription.cancelled", json!({ "subscription": subscription(&old, &plan, "cancelled", 1) }), 1_790_000_100).await;
    assert_eq!(plan_of(&w, account).await.0, "free");
    // A new subscription pays from here.
    let (new, _) = subscribed(&w, account, &session).await;
    hook_at(&w, &format!("{new}-c2"), "subscription.charged", json!({ "subscription": subscription(&new, &plan, "active", 1), "payment": payment(&format!("pay_{new}x"), 399_900) }), 1_790_000_300).await;
    assert_eq!(plan_of(&w, account).await.0, "build");
    // The old one's end, told again late: the new one still pays.
    hook_at(&w, &format!("{old}-done"), "subscription.completed", json!({ "subscription": subscription(&old, &plan, "completed", 1) }), 1_790_000_200).await;
    assert_eq!(plan_of(&w, account).await.0, "build", "an old subscription's end doesn't end the new one's plan");
    // The new one cancelled, then its activation arriving late: still cancelled.
    hook_at(&w, &format!("{new}-x"), "subscription.cancelled", json!({ "subscription": subscription(&new, &plan, "cancelled", 1) }), 1_790_000_500).await;
    assert_eq!(plan_of(&w, account).await.0, "free");
    hook_at(&w, &format!("{new}-late"), "subscription.activated", json!({ "subscription": subscription(&new, &plan, "active", 1) }), 1_790_000_400).await;
    assert_eq!(plan_of(&w, account).await.0, "free", "a word older than the cancel changes nothing");
    let status: String = w.pool.get().await.unwrap().query_one("SELECT status FROM subscriptions WHERE id = $1", &[&new]).await.unwrap().get(0);
    assert_eq!(status, "cancelled");

    // A plan the admin gave: billing's word about an old subscription leaves it.
    let c = w.pool.get().await.unwrap();
    let t_email: String = c.query_one("SELECT email FROM accounts WHERE id = $1", &[&account]).await.unwrap().get(0);
    accounts::set_plan(&w.pool, &t_email, "scale", false, "admin").await.unwrap();
    hook_at(&w, &format!("{old}-exp"), "subscription.expired", json!({ "subscription": subscription(&old, &plan, "expired", 1) }), 1_790_000_900).await;
    assert_eq!(plan_of(&w, account).await.0, "scale", "billing ends only a plan billing set");
}

/// Two checkouts at once make one subscription; a checkout left unpaid is
/// handed back rather than doubled, and one for another plan is cancelled;
/// if two get paid anyway, we're told.
#[tokio::test(flavor = "multi_thread")]
async fn two_checkouts_make_one_subscription() {
    let Some(pool) = pool().await else { return };
    let w = world(pool).await;
    let (account, _, session) = customer(&w.pool).await;
    let made = || w.calls.lock().unwrap().iter().filter(|(m, p, b)| m == "POST" && p == "/subscriptions" && b["notes"]["account"] == json!(account.to_string())).count();
    let body = json!({ "plan": "build", "currency": "INR" });
    let (a, b) = tokio::join!(ask(&w, "POST", "/v1/billing/subscribe", &session, body.clone()), ask(&w, "POST", "/v1/billing/subscribe", &session, body.clone()));
    assert_eq!((a.0, b.0), (200, 200));
    assert_eq!(a.1["subscription"], b.1["subscription"], "the same checkout, twice");
    assert_eq!(made(), 1, "one subscription made");
    // Another plan: a new checkout, and the unpaid one goes.
    let (_, c) = ask(&w, "POST", "/v1/billing/subscribe", &session, json!({ "plan": "scale", "currency": "INR" })).await;
    let first = a.1["subscription"].as_str().unwrap().to_string();
    assert!(w.calls.lock().unwrap().iter().any(|(m, p, b)| m == "POST" && *p == format!("/subscriptions/{first}/cancel") && b["cancel_at_cycle_end"] == json!(0)), "the unpaid Build checkout is cancelled");
    let status: String = w.pool.get().await.unwrap().query_one("SELECT status FROM subscriptions WHERE id = $1", &[&first]).await.unwrap().get(0);
    assert_eq!(status, "cancelled");

    // Two paid anyway (an old link from before this fix, say): the second's activation tells us.
    let second = c["subscription"].as_str().unwrap().to_string();
    let rogue = format!("sub_rogue{}{account}", std::process::id());
    w.pool.get().await.unwrap().execute("INSERT INTO subscriptions (id, account_id, plan, yearly, currency, status, price) VALUES ($1, $2, 'build', false, 'INR', 'active', 399900)", &[&rogue, &account]).await.unwrap();
    hook(&w, &format!("{second}-act"), "subscription.activated", json!({ "subscription": subscription(&second, "plan_x", "active", 1) })).await;
    assert!(events(&w, account).await.contains(&"subscription_duplicated".to_string()));
    assert!(mails_to(&w.mails, "support@morphscreen.com", 1).await.iter().any(|m| m.contains("Subject: MorphScreen: an account pays twice") && m.contains(&rogue)));
}

/// A cancel can be taken back: Razorpay can't undo one, so the plan kept is
/// a new subscription from the end of the period, authorised now, which
/// takes over when the old one ends, with nothing charged before then.
#[tokio::test(flavor = "multi_thread")]
async fn a_cancelled_plan_can_be_kept() {
    let Some(pool) = pool().await else { return };
    let w = world(pool).await;
    let (account, _, session) = customer(&w.pool).await;
    let (old, plan) = subscribed(&w, account, &session).await;
    assert_eq!(ask(&w, "POST", "/v1/billing/keep", &session, json!({})).await.0, 409, "nothing to keep: not cancelled");
    assert_eq!(ask(&w, "POST", "/v1/billing/cancel", &session, json!({})).await.0, 200);
    let (s, v) = ask(&w, "POST", "/v1/billing/keep", &session, json!({})).await;
    assert_eq!((s, &v["at"], &v["starts_at"]), (200, &json!("period_end"), &json!("2026-11-27T00:00:00Z")), "{v}");
    let new = v["checkout"]["subscription"].as_str().unwrap().to_string();
    let made = w.calls.lock().unwrap().iter().find(|(m, p, b)| m == "POST" && p == "/subscriptions" && b["notes"]["replaces"] == json!(old)).cloned().expect("the new subscription");
    assert_eq!(made.2["start_at"], json!(PERIOD_END), "starting when the paid period ends");
    // Authorised in checkout: it waits for its start; the plan goes on meanwhile.
    set(&w, &new, |s| s["status"] = json!("authenticated"));
    let pay = "pay_keep1";
    let mut mac = Hmac::<Sha256>::new_from_slice(b"s").unwrap();
    mac.update(format!("{pay}|{new}").as_bytes());
    let signature: String = mac.finalize().into_bytes().iter().map(|x| format!("{x:02x}")).collect();
    let (s, v) = ask(&w, "POST", "/v1/billing/confirm", &session, json!({ "payment": pay, "subscription": new, "signature": signature })).await;
    assert_eq!((s, &v["status"], &v["plan"], &v["starts_at"]), (200, &json!("authenticated"), &json!("build"), &json!("2026-11-27T00:00:00Z")), "{v}");
    let (_, b) = ask(&w, "GET", "/v1/billing", &session, Value::Null).await;
    assert_eq!((&b["subscription"]["id"], &b["next"]["id"]), (&json!(old), &json!(new)), "paying now, and to come: {b}");
    // The period ends (here, now): the old one is cancelled while the new one, started, waits
    // for its first charge; the plan stays through the gap, then the new one carries it.
    w.pool.get().await.unwrap().execute("UPDATE subscriptions SET starts_at = now() - interval '1 second' WHERE id = $1", &[&new]).await.unwrap();
    hook_at(&w, &format!("{old}-x"), "subscription.cancelled", json!({ "subscription": subscription(&old, &plan, "cancelled", 1) }), 1_795_737_600).await;
    assert_eq!(plan_of(&w, account).await.0, "build", "no gap between the old and the new");
    hook_at(&w, &format!("{new}-c1"), "subscription.charged", json!({ "subscription": subscription(&new, &plan, "active", 1), "payment": payment(&format!("pay_{new}1"), 399_900) }), 1_795_737_700).await;
    assert_eq!(plan_of(&w, account).await.0, "build", "kept");
}

/// A change: an upgrade on a card subscription now, with the difference for
/// the rest of the period on the next invoice; a downgrade, a switch to
/// yearly, or a UPI subscription (which Razorpay won't update) from the end
/// of the period. It used to change everything at once, free.
#[tokio::test(flavor = "multi_thread")]
async fn a_change_now_or_from_the_end_of_the_period() {
    let Some(pool) = pool().await else { return };
    let w = world(pool).await;
    let (account, _, session) = customer(&w.pool).await;
    let (sub, _) = subscribed(&w, account, &session).await;
    // Halfway through the period, as the stand-in tells it.
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs() as i64;
    set(&w, &sub, |s| {
        s["current_start"] = json!(now - 15 * 86_400);
        s["current_end"] = json!(now + 15 * 86_400);
    });
    let (s, v) = ask(&w, "POST", "/v1/billing/change", &session, json!({ "plan": "scale" })).await;
    assert_eq!((s, &v["at"]), (200, &json!("now")), "{v}");
    assert_eq!(plan_of(&w, account).await, ("scale".into(), false), "at once, the quota with it");
    let calls = w.calls.lock().unwrap().clone();
    assert!(calls.iter().any(|(m, p, b)| m == "PATCH" && *p == format!("/subscriptions/{sub}") && b["schedule_change_at"] == json!("now")));
    let addon = calls.iter().find(|(m, p, _)| m == "POST" && *p == format!("/subscriptions/{sub}/addons")).expect("the difference, on the next invoice");
    let diff = addon.2["item"]["amount"].as_i64().unwrap();
    assert!((1_790_000..=1_810_000).contains(&diff), "about half of ₹39,999 less ₹3,999: {diff}");
    assert_eq!(v["charged"], json!(diff));

    // Back down to Build, and Scale to yearly: from the end of the period, nothing charged now.
    for (plan, yearly) in [("build", false), ("scale", true)] {
        let before = w.calls.lock().unwrap().iter().filter(|(m, _, _)| m == "PATCH").count();
        let (s, v) = ask(&w, "POST", "/v1/billing/change", &session, json!({ "plan": plan, "yearly": yearly })).await;
        assert_eq!((s, &v["at"]), (200, &json!("period_end")), "{plan} yearly {yearly}: {v}");
        assert!(v["checkout"]["subscription"].is_string() && v["starts_at"].is_string(), "{v}");
        assert_eq!(w.calls.lock().unwrap().iter().filter(|(m, _, _)| m == "PATCH").count(), before, "Razorpay's subscription not touched until the new one is authorised");
        assert_eq!(plan_of(&w, account).await, ("scale".into(), false), "until then, the plan as it is");
    }
    assert_eq!(ask(&w, "POST", "/v1/billing/change", &session, json!({ "plan": "scale" })).await.0, 409, "on that plan already");
    assert_eq!(ask(&w, "POST", "/v1/billing/change", &customer(&w.pool).await.2, json!({ "plan": "build" })).await.0, 409, "nothing to change without a plan");

    // UPI: Razorpay won't update it, so even an upgrade waits for the period's end.
    let (upi_account, _, upi_session) = customer(&w.pool).await;
    let (upi, _) = subscribed(&w, upi_account, &upi_session).await;
    set(&w, &upi, |s| s["payment_method"] = json!("upi"));
    w.pool.get().await.unwrap().execute("UPDATE subscriptions SET payment_method = 'upi' WHERE id = $1", &[&upi]).await.unwrap();
    let (s, v) = ask(&w, "POST", "/v1/billing/change", &upi_session, json!({ "plan": "scale" })).await;
    assert_eq!((s, &v["at"]), (200, &json!("period_end")), "{v}");
    assert_eq!(plan_of(&w, upi_account).await.0, "build");
}

/// A webhook that never came (a deploy, an outage, an event not turned on)
/// is caught by the hourly look at each running subscription; a checkout
/// left unpaid for a day is cancelled.
#[tokio::test(flavor = "multi_thread")]
async fn the_hourly_look_puts_a_missed_webhook_right() {
    let Some(pool) = pool().await else { return };
    let w = world(pool).await;
    let (account, _, session) = customer(&w.pool).await;
    let (sub, _) = subscribed(&w, account, &session).await;
    // Razorpay ended it; no webhook said so.
    set(&w, &sub, |s| s["status"] = json!("cancelled"));
    // Another account paid on Razorpay's page; no webhook said so either.
    let (other, _, other_session) = customer(&w.pool).await;
    let (_, v) = ask(&w, "POST", "/v1/billing/subscribe", &other_session, json!({ "plan": "build", "currency": "INR" })).await;
    let paid = v["subscription"].as_str().unwrap().to_string();
    set(&w, &paid, |s| s["status"] = json!("active"));
    // And a third left its checkout a day ago.
    let (gone, _, gone_session) = customer(&w.pool).await;
    let (_, v) = ask(&w, "POST", "/v1/billing/subscribe", &gone_session, json!({ "plan": "build", "currency": "INR" })).await;
    let left = v["subscription"].as_str().unwrap().to_string();
    w.pool.get().await.unwrap().execute("UPDATE subscriptions SET created_at = now() - interval '25 hours' WHERE id = $1", &[&left]).await.unwrap();

    assert!(in_step(&w.billing, Some(&w.mailer), &w.pool).await.unwrap() >= 2);
    assert_eq!(plan_of(&w, account).await.0, "free", "the plan Razorpay ended, ended here");
    assert_eq!(plan_of(&w, other).await.0, "build", "the plan Razorpay charges, started here");
    let status: String = w.pool.get().await.unwrap().query_one("SELECT status FROM subscriptions WHERE id = $1", &[&left]).await.unwrap().get(0);
    assert_eq!(status, "cancelled", "a day's unpaid checkout goes");
    let _ = gone;
}

/// Billing shows the subscription paying now, not whichever is newest: an
/// abandoned checkout made after it used to hide it.
#[tokio::test(flavor = "multi_thread")]
async fn billing_shows_the_subscription_paying_now() {
    let Some(pool) = pool().await else { return };
    let w = world(pool).await;
    let (account, _, session) = customer(&w.pool).await;
    let (sub, _) = subscribed(&w, account, &session).await;
    w.pool.get().await.unwrap().execute("INSERT INTO subscriptions (id, account_id, plan, yearly, currency, status) VALUES ($1, $2, 'scale', false, 'INR', 'created')", &[&format!("sub_later{}{account}", std::process::id()), &account]).await.unwrap();
    let (_, b) = ask(&w, "GET", "/v1/billing", &session, Value::Null).await;
    assert_eq!((&b["subscription"]["id"], &b["subscription"]["status"]), (&json!(sub), &json!("active")), "{b}");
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
    let refunded: i64 = w.pool.get().await.unwrap().query_one("SELECT refunded FROM payments WHERE id = $1", &[&pay]).await.unwrap().get(0);
    assert_eq!(refunded, 100_000, "what's been refunded of the payment, kept on it");

    let body = json!({ "event": "subscription.cancelled", "payload": { "subscription": subscription(&sub, "plan_x", "cancelled", 1) } }).to_string();
    let res = reqwest::Client::new().post(format!("{}/v1/billing/razorpay", w.at)).header("x-razorpay-signature", "00".repeat(32)).body(body).send().await.unwrap();
    assert_eq!(res.status().as_u16(), 400, "not Razorpay's signature");
    assert_eq!(plan_of(&w, account).await.0, "build", "and nothing changed");
}

/// Last month's extra calls: each at the price of the plan it was made on,
/// one add-on for the total, once, however many runs at once; a run that
/// stopped part way isn't billed again; an amount carried isn't counted twice.
#[tokio::test(flavor = "multi_thread")]
async fn a_months_extra_calls_are_billed_once_at_the_plan_they_were_made_on() {
    let Some(pool) = pool().await else { return };
    let w = world(pool).await;
    let (account, _, session) = customer(&w.pool).await;
    let (sub, _) = subscribed(&w, account, &session).await;
    let c = w.pool.get().await.unwrap();
    let last = "(date_trunc('month', now() AT TIME ZONE 'utc') - interval '1 month')::date";
    // 1,500 past the month on Build, then 1,000 on Scale: ₹0.20 and ₹0.10 each.
    c.execute(&format!("INSERT INTO extra_calls (account_id, month, plan, calls) VALUES ($1, {last}, 'build', 1500), ($1, {last}, 'scale', 1000)"), &[&account]).await.unwrap();
    let (a, b) = tokio::join!(bill_extra(&w.billing, &w.pool), bill_extra(&w.billing, &w.pool));
    a.unwrap();
    b.unwrap();
    bill_extra(&w.billing, &w.pool).await.unwrap();
    let addons: Vec<Value> = w.calls.lock().unwrap().iter().filter(|(_, p, _)| *p == format!("/subscriptions/{sub}/addons")).map(|c| c.2.clone()).collect();
    assert_eq!(addons.len(), 1, "once, though two runs went at once and a third after");
    assert_eq!((&addons[0]["item"]["amount"], &addons[0]["item"]["currency"]), (&json!(40_000), &json!("INR")), "1,500 at ₹0.20 and 1,000 at ₹0.10, not all at today's plan's price");
    assert!(addons[0]["item"]["name"].as_str().unwrap().starts_with("2,500 calls past "));

    // A run that stopped part way (the add-on asked for, its row not marked) isn't billed again.
    let (other, _, other_session) = customer(&w.pool).await;
    subscribed(&w, other, &other_session).await;
    c.execute(&format!("INSERT INTO extra_calls (account_id, month, plan, calls) VALUES ($1, {last}, 'build', 900)"), &[&other]).await.unwrap();
    c.execute(&format!("INSERT INTO extra_billed (account_id, month, calls, amount, currency, state) VALUES ($1, {last}, 900, 18000, 'INR', 'billing')"), &[&other]).await.unwrap();
    let before = w.calls.lock().unwrap().iter().filter(|(_, p, _)| p.ends_with("/addons")).count();
    bill_extra(&w.billing, &w.pool).await.unwrap();
    assert_eq!(w.calls.lock().unwrap().iter().filter(|(_, p, _)| p.ends_with("/addons")).count(), before, "left for a person to check, not billed twice");

    // Under ₹1: carried on into this month's row, and the earlier one emptied, so it's never counted twice.
    let (small, _, small_session) = customer(&w.pool).await;
    subscribed(&w, small, &small_session).await;
    c.execute("INSERT INTO extra_billed (account_id, month, calls, amount, currency, carried, state) VALUES ($1, (date_trunc('month', now() AT TIME ZONE 'utc') - interval '2 month')::date, 2, 40, 'INR', 40, 'carried')", &[&small]).await.unwrap();
    c.execute(&format!("INSERT INTO extra_calls (account_id, month, plan, calls) VALUES ($1, {last}, 'build', 2)"), &[&small]).await.unwrap();
    bill_extra(&w.billing, &w.pool).await.unwrap();
    let rows: Vec<(String, i64)> = c.query("SELECT state, carried FROM extra_billed WHERE account_id = $1 ORDER BY month", &[&small]).await.unwrap().iter().map(|r| (r.get(0), r.get(1))).collect();
    assert_eq!(rows, [("carried_on".to_string(), 0), ("carried".to_string(), 80)], "₹0.40 and ₹0.40 carried as ₹0.80 once");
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
    // The account goes; its payments stay, with only its number, as tax law asks.
    w.pool.get().await.unwrap().execute("DELETE FROM accounts WHERE id = $1", &[&account]).await.unwrap();
    let kept: i64 = w.pool.get().await.unwrap().query_one("SELECT count(*) FROM payments WHERE account_id = $1", &[&account]).await.unwrap().get(0);
    assert_eq!(kept, 1, "the payment's record outlives the account");
}

/// Checkout's answer on the dashboard (it used to send people to Razorpay's
/// own page, which never came back): a forged answer or another account's
/// changes nothing; a real one starts the plan as soon as Razorpay says the
/// subscription is active, without waiting for the webhook.
#[tokio::test(flavor = "multi_thread")]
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

    set(&w, &sub, |s| s["status"] = json!("authenticated"));
    assert_eq!(ask(&w, "POST", "/v1/billing/confirm", &session, answer(signed("s"))).await, (200, json!({ "status": "authenticated", "plan": "free", "starts_at": null })), "the first charge still on its way");
    set(&w, &sub, |s| s["status"] = json!("active"));
    assert_eq!(ask(&w, "POST", "/v1/billing/confirm", &session, answer(signed("s"))).await, (200, json!({ "status": "active", "plan": "build", "starts_at": null })));
    assert_eq!(plan_of(&w, id).await, ("build".into(), false));
    assert!(w.calls.lock().unwrap().iter().any(|(m, p, _)| m == "GET" && *p == format!("/subscriptions/{sub}")), "Razorpay was asked where it stands");
    let (_, b) = ask(&w, "GET", "/v1/billing", &session, Value::Null).await;
    assert_eq!(b["subscription"]["status"], json!("active"));
}
