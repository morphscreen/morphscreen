//! Billing (roadmap G11) on a real database (MORPHSCREEN_DATABASE_URL;
//! skipped without it) and a stand-in for Dodo Payments' API that keeps every
//! call, each checkout and each subscription's state, as Dodo would. Each
//! flow's webhooks are signed as Dodo signs them (Standard Webhooks) and each
//! is sent twice: subscribe, renew, fail and recover, on hold, cancel and keep,
//! a change now or from the next billing date, refund, a month's extra calls;
//! and what the review of 2026-10-27 found: webhooks out of order, two
//! checkouts at once, a webhook that never came.

mod common;

use common::dodo::{hook, hook_at, iso, now, payment, send, signed, Dodo, NEXT};
use common::{mail_server, mails_to, serve, Mails};
use morphscreen_api::billing::{bill_extra, in_step, Billing};
use morphscreen_api::mail::Mailer;
use morphscreen_api::meter::Meter;
use morphscreen_api::{accounts, db, Api};
use serde_json::{json, Value};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::Arc;

async fn pool() -> Option<deadpool_postgres::Pool> {
    let Ok(url) = std::env::var("MORPHSCREEN_DATABASE_URL") else {
        eprintln!("skipped: set MORPHSCREEN_DATABASE_URL to run the billing tests");
        return None;
    };
    let pool = db::pool(&url).unwrap();
    db::migrate(&pool).await.unwrap();
    Some(pool)
}

struct World {
    at: String,
    pool: deadpool_postgres::Pool,
    dodo: Dodo,
    mails: Mails,
    billing: Arc<Billing>,
    mailer: Mailer,
}

async fn world(pool: deadpool_postgres::Pool) -> World {
    let dodo = Dodo::start().await;
    let (smtp, mails) = mail_server(Arc::new(AtomicBool::new(false))).await;
    let billing = Arc::new(dodo.billing());
    let mut api = Api::new(None);
    api.meter = Some(Arc::new(Meter::new(pool.clone())));
    api.mailer = Some(Arc::new(Mailer::new(&smtp, "MorphScreen <support@morphscreen.com>").unwrap()));
    api.billing = Some(billing.clone());
    World { at: serve(api).await, pool, dodo, mails, billing, mailer: Mailer::new(&smtp, "MorphScreen <support@morphscreen.com>").unwrap() }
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

async fn plan_of(w: &World, account: i64) -> (String, bool) {
    let r = w.pool.get().await.unwrap().query_one("SELECT plan, yearly FROM accounts WHERE id = $1", &[&account]).await.unwrap();
    (r.get(0), r.get(1))
}

async fn events(w: &World, account: i64) -> Vec<String> {
    w.pool.get().await.unwrap().query("SELECT name FROM events WHERE account_id = $1 ORDER BY id", &[&account]).await.unwrap().iter().map(|r| r.get(0)).collect()
}

/// Subscribes an account to Build monthly in `currency`, pays, and walks it to active: the subscription.
async fn subscribed_in(w: &World, account: i64, session: &str, currency: &str) -> String {
    let (s, v) = ask(w, "POST", "/v1/billing/subscribe", session, json!({ "plan": "build", "yearly": false, "currency": currency })).await;
    assert_eq!(s, 200, "{v}");
    let url = v["url"].as_str().unwrap().to_string();
    assert!(url.starts_with("https://test.checkout.dodopayments.com/"), "{url}");
    let made = w.dodo.calls.lock().unwrap().iter().rev().find(|(m, p, b)| m == "POST" && p == "/checkouts" && b["metadata"]["account"] == json!(account.to_string())).cloned().expect("the checkout");
    assert!(made.2["return_url"].as_str().unwrap().ends_with("/billing"), "back to the dashboard: {}", made.2);
    assert_eq!((&made.2["billing_currency"], &made.2["feature_flags"]["allow_currency_selection"], &made.2["customization"]["theme"]), (&json!(currency), &json!(false), &json!("dark")), "the currency picked, in our dark: {}", made.2);
    assert_eq!(made.2["customer"]["name"], Value::Null, "the name is the customer's to give");
    let sub = w.dodo.pay(&url);
    hook(&w.at, &format!("{sub}-act"), "subscription.active", w.dodo.event(&sub, "active")).await;
    let price = if currency == "INR" { 499_900 } else { 4_900 };
    hook(&w.at, &format!("{sub}-p1"), "payment.succeeded", payment(&sub, &format!("pay_{sub}1"), price, currency)).await;
    sub
}

async fn subscribed(w: &World, account: i64, session: &str) -> String {
    subscribed_in(w, account, session, "USD").await
}

#[tokio::test(flavor = "multi_thread")]
async fn subscribe_renew_fail_recover_and_cancel() {
    let Some(pool) = pool().await else { return };
    let w = world(pool).await;
    let (account, email, session) = customer(&w.pool).await;
    let (s, v) = ask(&w, "GET", "/v1/billing", &session, json!({})).await;
    assert_eq!((s, &v["plan"], &v["prices"][0]["USD"]["month"], &v["prices"][0]["INR"]["month"], &v["tax_included"]), (200, &json!("free"), &json!(4_900), &json!(499_900), &json!(true)), "{v}");
    assert_eq!(ask(&w, "GET", "/v1/billing", "nobody", json!({})).await.0, 401, "signed in or nothing");

    let sub = subscribed(&w, account, &session).await;
    let product: (String, i64, String) = {
        let r = w.pool.get().await.unwrap().query_one("SELECT currency, amount, id FROM dodo_products WHERE id = $1", &[&w.dodo.sub(&sub)["product_id"].as_str().unwrap()]).await.unwrap();
        (r.get(0), r.get(1), r.get(2))
    };
    assert_eq!((product.0.as_str(), product.1), ("USD", 4_900), "$49 in cents, dollars by default");
    assert_eq!(plan_of(&w, account).await, ("build".into(), false), "the plan starts with the payment");
    assert_eq!(ask(&w, "POST", "/v1/billing/subscribe", &session, json!({ "plan": "scale" })).await.0, 409, "one plan at a time");

    hook(&w.at, &format!("{sub}-r2"), "subscription.renewed", w.dodo.event(&sub, "active")).await;
    hook(&w.at, &format!("{sub}-p2"), "payment.succeeded", payment(&sub, &format!("pay_{sub}2"), 4_900, "USD")).await;
    hook(&w.at, &format!("{sub}-due"), "subscription.past_due", w.dodo.event(&sub, "past_due")).await;
    assert!(mails_to(&w.mails, &email, 1).await[0].contains("Subject: MorphScreen: your payment didn't go through"));
    assert_eq!(plan_of(&w, account).await.0, "build", "the plan goes on through Dodo's grace period");
    hook(&w.at, &format!("{sub}-back"), "subscription.active", w.dodo.event(&sub, "active")).await;
    hook(&w.at, &format!("{sub}-p3"), "payment.succeeded", payment(&sub, &format!("pay_{sub}3"), 4_900, "USD")).await;

    let (s, v) = ask(&w, "POST", "/v1/billing/cancel", &session, json!({})).await;
    assert_eq!((s, &v["cancelled"], &v["until"]), (200, &json!(true), &json!(NEXT)), "{v}");
    assert!(w.dodo.calls.lock().unwrap().iter().any(|(m, p, b)| m == "PATCH" && *p == format!("/subscriptions/{sub}") && b["cancel_at_next_billing_date"] == json!(true)), "at the end of what's paid");
    assert_eq!(plan_of(&w, account).await.0, "build", "until then");
    let (_, b) = ask(&w, "GET", "/v1/billing", &session, Value::Null).await;
    assert_eq!(b["subscription"]["ends_at"], json!(NEXT), "the dashboard can say when it ends: {b}");
    assert_eq!(ask(&w, "POST", "/v1/billing/cancel", &session, json!({})).await.0, 409, "set to end already");
    w.dodo.set(&sub, |s| s["status"] = json!("cancelled"));
    hook(&w.at, &format!("{sub}-x"), "subscription.cancelled", w.dodo.event(&sub, "cancelled")).await;
    assert_eq!(plan_of(&w, account).await.0, "free");
    assert!(mails_to(&w.mails, &email, 2).await[1].contains("Subject: MorphScreen: your plan has ended"));
    assert_eq!(
        events(&w, account).await,
        ["plan_changed", "plan_started", "plan_renewed", "payment_failed", "plan_renewed", "plan_cancelled", "plan_changed"],
        "each once, however often Dodo sent it; the cancel when it was asked for"
    );
    let props: Value = w.pool.get().await.unwrap().query_one("SELECT props FROM events WHERE account_id = $1 AND name = 'plan_started'", &[&account]).await.unwrap().get(0);
    assert_eq!((&props["plan"], &props["yearly"], &props["amount"], &props["currency"]), (&json!("build"), &json!(false), &json!(4_900), &json!("USD")), "our plan's name, as the tracking plan says: {props}");
    let paid: i64 = w.pool.get().await.unwrap().query_one("SELECT count(*) FROM payments WHERE account_id = $1", &[&account]).await.unwrap().get(0);
    assert_eq!(paid, 3);
}

/// Rupees, for whoever picks them: their own product, ₹4,999 with GST in it.
#[tokio::test(flavor = "multi_thread")]
async fn rupees_are_a_product_of_their_own() {
    let Some(pool) = pool().await else { return };
    let w = world(pool).await;
    let (account, _, session) = customer(&w.pool).await;
    let sub = subscribed_in(&w, account, &session, "INR").await;
    let (currency, amount): (String, i64) = {
        let r = w.pool.get().await.unwrap().query_one("SELECT currency, price FROM subscriptions WHERE id = $1", &[&sub]).await.unwrap();
        (r.get(0), r.get(1))
    };
    assert_eq!((currency.as_str(), amount), ("INR", 499_900));
    assert_eq!(ask(&w, "POST", "/v1/billing/subscribe", &customer(&w.pool).await.2, json!({ "plan": "build", "currency": "EUR" })).await.0, 400, "USD or INR");
}

#[tokio::test(flavor = "multi_thread")]
async fn on_hold_the_plan_goes_back_to_free_and_returns_when_paid() {
    let Some(pool) = pool().await else { return };
    let w = world(pool).await;
    let (account, email, session) = customer(&w.pool).await;
    let sub = subscribed(&w, account, &session).await;
    hook(&w.at, &format!("{sub}-h"), "subscription.on_hold", w.dodo.event(&sub, "on_hold")).await;
    assert_eq!(plan_of(&w, account).await.0, "free");
    assert!(mails_to(&w.mails, &email, 1).await[0].contains("Subject: MorphScreen: your plan has stopped"));
    // The card updated, paid again: the plan comes back.
    hook(&w.at, &format!("{sub}-back"), "subscription.active", w.dodo.event(&sub, "active")).await;
    assert_eq!(plan_of(&w, account).await.0, "build");
}

/// Dodo doesn't promise order. A late word about an old subscription mustn't
/// drop an account a newer one pays for, a late "active" mustn't undo a
/// cancel, and billing never ends a plan the admin gave.
#[tokio::test(flavor = "multi_thread")]
async fn a_late_or_old_webhook_moves_nothing() {
    let Some(pool) = pool().await else { return };
    let w = world(pool).await;
    let (account, _, session) = customer(&w.pool).await;
    let at = now() + 10;
    let old = subscribed(&w, account, &session).await;
    hook_at(&w.at, &format!("{old}-x"), "subscription.cancelled", w.dodo.event(&old, "cancelled"), at + 100).await;
    assert_eq!(plan_of(&w, account).await.0, "free");
    // A new subscription pays from here.
    let new = subscribed(&w, account, &session).await;
    hook_at(&w.at, &format!("{new}-r"), "subscription.renewed", w.dodo.event(&new, "active"), at + 300).await;
    assert_eq!(plan_of(&w, account).await.0, "build");
    // The old one's end, told again late: the new one still pays.
    hook_at(&w.at, &format!("{old}-exp"), "subscription.expired", w.dodo.event(&old, "expired"), at + 200).await;
    assert_eq!(plan_of(&w, account).await.0, "build", "an old subscription's end doesn't end the new one's plan");
    // The new one cancelled, then its activation arriving late: still cancelled.
    hook_at(&w.at, &format!("{new}-x"), "subscription.cancelled", w.dodo.event(&new, "cancelled"), at + 500).await;
    assert_eq!(plan_of(&w, account).await.0, "free");
    hook_at(&w.at, &format!("{new}-late"), "subscription.active", w.dodo.event(&new, "active"), at + 400).await;
    assert_eq!(plan_of(&w, account).await.0, "free", "a word older than the cancel changes nothing");
    let status: String = w.pool.get().await.unwrap().query_one("SELECT status FROM subscriptions WHERE id = $1", &[&new]).await.unwrap().get(0);
    assert_eq!(status, "cancelled");

    // A plan the admin gave: billing's word about an old subscription leaves it.
    let t_email: String = w.pool.get().await.unwrap().query_one("SELECT email FROM accounts WHERE id = $1", &[&account]).await.unwrap().get(0);
    accounts::set_plan(&w.pool, &t_email, "scale", false, "admin").await.unwrap();
    hook_at(&w.at, &format!("{old}-exp2"), "subscription.expired", w.dodo.event(&old, "expired"), at + 900).await;
    assert_eq!(plan_of(&w, account).await.0, "scale", "billing ends only a plan billing set");
}

/// Two clicks at once make one checkout, and a second click within the day
/// gets the same page; if two checkouts get paid anyway, we're told.
#[tokio::test(flavor = "multi_thread")]
async fn two_checkouts_make_one_and_two_paid_are_told() {
    let Some(pool) = pool().await else { return };
    let w = world(pool).await;
    let (account, _, session) = customer(&w.pool).await;
    let made = || w.dodo.calls.lock().unwrap().iter().filter(|(m, p, b)| m == "POST" && p == "/checkouts" && b["metadata"]["account"] == json!(account.to_string())).count();
    let body = json!({ "plan": "build" });
    let (a, b) = tokio::join!(ask(&w, "POST", "/v1/billing/subscribe", &session, body.clone()), ask(&w, "POST", "/v1/billing/subscribe", &session, body.clone()));
    assert_eq!((a.0, b.0), (200, 200));
    assert_eq!(a.1["url"], b.1["url"], "the same checkout, twice");
    assert_eq!(made(), 1, "one checkout made");
    let (_, c) = ask(&w, "POST", "/v1/billing/subscribe", &session, json!({ "plan": "scale" })).await;
    assert_ne!(c["url"], a.1["url"], "another plan, another checkout");

    // Both paid (two tabs, say): the second's activation tells us.
    let first = w.dodo.pay(a.1["url"].as_str().unwrap());
    hook(&w.at, &format!("{first}-act"), "subscription.active", w.dodo.event(&first, "active")).await;
    let second = w.dodo.pay(c["url"].as_str().unwrap());
    hook(&w.at, &format!("{second}-act"), "subscription.active", w.dodo.event(&second, "active")).await;
    assert!(events(&w, account).await.contains(&"subscription_duplicated".to_string()));
    assert!(mails_to(&w.mails, "support@morphscreen.com", 1).await.iter().any(|m| m.contains("Subject: MorphScreen: an account pays twice") && m.contains(&first)));
}

/// A cancel can be taken back: the subscription renews as before.
#[tokio::test(flavor = "multi_thread")]
async fn a_cancelled_plan_can_be_kept() {
    let Some(pool) = pool().await else { return };
    let w = world(pool).await;
    let (account, _, session) = customer(&w.pool).await;
    let sub = subscribed(&w, account, &session).await;
    assert_eq!(ask(&w, "POST", "/v1/billing/keep", &session, json!({})).await.0, 409, "nothing to keep: not cancelled");
    assert_eq!(ask(&w, "POST", "/v1/billing/cancel", &session, json!({})).await.0, 200);
    let (s, v) = ask(&w, "POST", "/v1/billing/keep", &session, json!({})).await;
    assert_eq!((s, &v["kept"], &v["plan"]), (200, &json!(true), &json!("build")), "{v}");
    assert!(w.dodo.calls.lock().unwrap().iter().any(|(m, p, b)| m == "PATCH" && *p == format!("/subscriptions/{sub}") && b["cancel_at_next_billing_date"] == json!(false)));
    let (_, b) = ask(&w, "GET", "/v1/billing", &session, Value::Null).await;
    assert_eq!((&b["subscription"]["ends_at"], &b["plan"]), (&Value::Null, &json!("build")), "renews as before: {b}");
    assert_eq!(plan_of(&w, account).await.0, "build");
}

/// A change on the same subscription: up a plan now, the time left charged
/// now; monthly to yearly now, a year started; down a plan from the next
/// billing date; yearly to monthly not offered; a cancel takes a change to come with it.
#[tokio::test(flavor = "multi_thread")]
async fn a_change_now_or_from_the_next_billing_date() {
    let Some(pool) = pool().await else { return };
    let w = world(pool).await;
    let (account, _, session) = customer(&w.pool).await;
    let sub = subscribed(&w, account, &session).await;
    let change = |plan: &str, yearly: bool| ask(&w, "POST", "/v1/billing/change", &session, json!({ "plan": plan, "yearly": yearly }));
    let last_change = || w.dodo.calls.lock().unwrap().iter().rev().find(|(m, p, _)| m == "POST" && *p == format!("/subscriptions/{sub}/change-plan")).cloned().unwrap().2;

    let (s, v) = change("scale", false).await;
    assert_eq!((s, &v["at"]), (200, &json!("now")), "{v}");
    assert_eq!(plan_of(&w, account).await, ("scale".into(), false), "at once, the quota with it");
    let c = last_change();
    assert_eq!((&c["proration_billing_mode"], &c["effective_at"], &c["on_payment_failure"]), (&json!("prorated_immediately_keep_cycle"), &json!("immediately"), &json!("prevent_change")), "{c}");

    // Down to Build: from the next billing date, nothing charged now.
    let (s, v) = change("build", false).await;
    assert_eq!((s, &v["at"], &v["starts_at"]), (200, &json!("next_billing_date"), &json!(NEXT)), "{v}");
    assert_eq!((&last_change()["proration_billing_mode"], &last_change()["effective_at"]), (&json!("full_immediately"), &json!("next_billing_date")), "the only mode Dodo takes on that date");
    assert_eq!(plan_of(&w, account).await, ("scale".into(), false), "until then, the plan as it is");
    let (_, b) = ask(&w, "GET", "/v1/billing", &session, Value::Null).await;
    assert_eq!(b["subscription"]["next"], json!({ "plan": "build", "yearly": false, "starts_at": NEXT }), "the change to come: {b}");
    // Taken back by choosing the plan it's on; then set again.
    let (s, v) = change("scale", false).await;
    assert_eq!((s, &v["at"], &v["subscription"]["next"]), (200, &json!("kept"), &Value::Null), "{v}");
    assert_eq!(w.dodo.calls.lock().unwrap().iter().filter(|(m, p, _)| m == "DELETE" && *p == format!("/subscriptions/{sub}/change-plan/scheduled")).count(), 1);
    assert_eq!(change("scale", false).await.0, 409, "nothing set to come now: on that plan already");
    assert_eq!(change("build", false).await.1["at"], json!("next_billing_date"));

    // A cancel takes the change to come with it; keeping the plan, then on to yearly.
    assert_eq!(ask(&w, "POST", "/v1/billing/cancel", &session, json!({})).await.0, 200);
    assert_eq!(w.dodo.calls.lock().unwrap().iter().filter(|(m, p, _)| m == "DELETE" && *p == format!("/subscriptions/{sub}/change-plan/scheduled")).count(), 2, "the cancel took the change to come");
    assert_eq!(change("scale", true).await.0, 409, "set to end: keep it first");
    assert_eq!(ask(&w, "POST", "/v1/billing/keep", &session, json!({})).await.0, 200);
    let (s, v) = change("scale", true).await;
    assert_eq!((s, &v["at"]), (200, &json!("now")), "monthly to yearly, at once: {v}");
    assert_eq!(last_change()["proration_billing_mode"], json!("prorated_immediately"), "a year from today, less what's left of the month");
    assert_eq!(plan_of(&w, account).await, ("scale".into(), true));

    let (s, v) = change("scale", false).await;
    assert_eq!((s, v["error"]["type"].as_str()), (409, Some("yearly_stays_yearly")), "yearly to monthly isn't offered: {v}");
    assert_eq!(change("scale", true).await.0, 409, "on that plan already");
    assert_eq!(ask(&w, "POST", "/v1/billing/change", &customer(&w.pool).await.2, json!({ "plan": "build" })).await.0, 409, "nothing to change without a plan");
}

/// An upgrade now waits on its charge, as Dodo's does: until the charge is
/// through, the answer says so and the plan stays; its webhook moves it.
#[tokio::test(flavor = "multi_thread")]
async fn an_upgrade_waits_on_its_charge() {
    let Some(pool) = pool().await else { return };
    let w = world(pool).await;
    let (account, _, session) = customer(&w.pool).await;
    let sub = subscribed(&w, account, &session).await;
    w.dodo.books.lock().unwrap().charging = true;
    let (s, v) = ask(&w, "POST", "/v1/billing/change", &session, json!({ "plan": "scale", "yearly": false })).await;
    assert_eq!((s, &v["at"]), (200, &json!("charging")), "{v}");
    assert_eq!(plan_of(&w, account).await.0, "build", "not before the charge is through");
    // The charge goes through: Dodo moves the subscription and says so.
    w.dodo.set(&sub, |s| s["product_id"] = s["charging_for"].clone());
    hook(&w.at, &format!("{sub}-pc"), "subscription.plan_changed", w.dodo.event(&sub, "active")).await;
    assert_eq!(plan_of(&w, account).await.0, "scale");
}

/// Before going live, every plan's product is made at once, and made only once.
#[tokio::test(flavor = "multi_thread")]
async fn every_plans_product_is_made_once() {
    let Some(pool) = pool().await else { return };
    let w = world(pool).await;
    let lines = w.billing.products(&w.pool).await.unwrap();
    assert_eq!(lines.len(), 8, "Build and Scale, monthly and yearly, in dollars and rupees: {lines:?}");
    assert!(lines.contains(&lines.iter().find(|l| l.starts_with("build monthly USD 4900: ")).unwrap().clone()));
    let before = w.dodo.called("POST", "/products").len();
    assert_eq!(w.billing.products(&w.pool).await.unwrap(), lines, "the same products again");
    assert_eq!(w.dodo.called("POST", "/products").len(), before, "nothing made twice");
}

/// A first payment's webhook handled before its subscription's (they come
/// together): the subscription is taken up from Dodo and the payment kept,
/// not dropped as someone else's.
#[tokio::test(flavor = "multi_thread")]
async fn a_payment_before_its_subscription_is_kept() {
    let Some(pool) = pool().await else { return };
    let w = world(pool).await;
    let (account, _, session) = customer(&w.pool).await;
    let (_, v) = ask(&w, "POST", "/v1/billing/subscribe", &session, json!({ "plan": "build" })).await;
    let sub = w.dodo.pay(v["url"].as_str().unwrap());
    hook(&w.at, &format!("{sub}-p1"), "payment.succeeded", payment(&sub, &format!("pay_{sub}1"), 4_900, "USD")).await;
    let kept: i64 = w.pool.get().await.unwrap().query_one("SELECT count(*) FROM payments WHERE subscription_id = $1", &[&sub]).await.unwrap().get(0);
    assert_eq!(kept, 1, "the payment is kept");
    assert_eq!(plan_of(&w, account).await.0, "build", "and the plan started with it");
    assert!(events(&w, account).await.contains(&"plan_started".to_string()));
    // Its subscription's webhook, after: nothing twice.
    hook(&w.at, &format!("{sub}-act"), "subscription.active", w.dodo.event(&sub, "active")).await;
    assert_eq!(events(&w, account).await.iter().filter(|e| *e == "plan_started").count(), 1);
}

/// A webhook that never came (a deploy, an outage, an event not turned on) is
/// caught by the hourly look: a subscription Dodo ended, and one paid in
/// checkout by a customer who never came back; a checkout a day old goes.
#[tokio::test(flavor = "multi_thread")]
async fn the_hourly_look_puts_a_missed_webhook_right() {
    let Some(pool) = pool().await else { return };
    let w = world(pool).await;
    let (account, _, session) = customer(&w.pool).await;
    let sub = subscribed(&w, account, &session).await;
    w.dodo.set(&sub, |s| s["status"] = json!("cancelled"));
    let (other, _, other_session) = customer(&w.pool).await;
    let (_, v) = ask(&w, "POST", "/v1/billing/subscribe", &other_session, json!({ "plan": "build" })).await;
    w.dodo.pay(v["url"].as_str().unwrap());
    let (gone, _, gone_session) = customer(&w.pool).await;
    ask(&w, "POST", "/v1/billing/subscribe", &gone_session, json!({ "plan": "build" })).await;
    w.pool.get().await.unwrap().execute("UPDATE checkouts SET created_at = now() - interval '25 hours' WHERE account_id = $1", &[&gone]).await.unwrap();

    assert!(in_step(&w.billing, Some(&w.mailer), &w.pool).await.unwrap() >= 2);
    assert_eq!(plan_of(&w, account).await.0, "free", "the plan Dodo ended, ended here");
    assert_eq!(plan_of(&w, other).await.0, "build", "the plan paid in checkout, started here");
    // Its payment came without a webhook too: recorded from Dodo's list, once.
    let paid = |a: i64| {
        let pool = w.pool.clone();
        async move { pool.get().await.unwrap().query_one("SELECT count(*) FROM payments WHERE account_id = $1", &[&a]).await.unwrap().get::<_, i64>(0) }
    };
    assert_eq!(paid(other).await, 1, "the payment Dodo has, recorded here");
    assert!(events(&w, other).await.contains(&"plan_started".to_string()));
    in_step(&w.billing, Some(&w.mailer), &w.pool).await.unwrap();
    assert_eq!((paid(other).await, events(&w, other).await.iter().filter(|e| *e == "plan_started").count()), (1, 1), "and only once");
    let left: i64 = w.pool.get().await.unwrap().query_one("SELECT count(*) FROM checkouts WHERE account_id = $1", &[&gone]).await.unwrap().get(0);
    assert_eq!(left, 0, "a day's unpaid checkout goes");
}

/// The billing page: the plan, the subscription, the prices, and Dodo's
/// page for invoices and the card once there's something paid.
#[tokio::test(flavor = "multi_thread")]
async fn billing_shows_the_plan_and_opens_dodos_portal() {
    let Some(pool) = pool().await else { return };
    let w = world(pool).await;
    let (account, _, session) = customer(&w.pool).await;
    let (_, b) = ask(&w, "GET", "/v1/billing", &session, Value::Null).await;
    assert_eq!((&b["portal"], &b["test_mode"]), (&json!(false), &json!(true)), "{b}");
    assert_eq!(ask(&w, "POST", "/v1/billing/portal", &session, json!({})).await.0, 409, "nothing paid yet");
    let sub = subscribed(&w, account, &session).await;
    let (_, b) = ask(&w, "GET", "/v1/billing", &session, Value::Null).await;
    assert_eq!((&b["subscription"]["id"], &b["subscription"]["status"], &b["portal"]), (&json!(sub), &json!("active"), &json!(true)), "{b}");
    let (s, v) = ask(&w, "POST", "/v1/billing/portal", &session, json!({})).await;
    assert_eq!(s, 200, "{v}");
    assert!(v["url"].as_str().unwrap().starts_with("https://test.customer.dodopayments.com/cus_"), "{v}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_refund_is_recorded_once_and_a_forged_or_old_webhook_does_nothing() {
    let Some(pool) = pool().await else { return };
    let w = world(pool).await;
    let (account, _, session) = customer(&w.pool).await;
    let sub = subscribed(&w, account, &session).await;
    let pay_id = format!("pay_{sub}1");
    let paid_for = w.dodo.sub(&sub)["product_id"].clone();
    // Up to Scale since: the payment was for Build, which Dodo's refund must name.
    assert_eq!(ask(&w, "POST", "/v1/billing/change", &session, json!({ "plan": "scale" })).await.0, 200);
    let r = w.billing.refund(&w.pool, &pay_id, Some(1_000)).await.unwrap();
    assert_eq!(r["status"], json!("succeeded"));
    let asked: Vec<Value> = w.dodo.called("POST", "/refunds");
    assert_eq!(asked.last().unwrap()["items"][0], json!({ "item_id": paid_for, "amount": 1_000, "tax_inclusive": true }), "a part of it, against what it paid for: {asked:?}");
    assert_eq!(asked[0]["items"][0]["item_id"], w.dodo.sub(&sub)["product_id"], "the subscription's product now, tried first");
    assert!(w.billing.refund(&w.pool, "not-a-payment", None).await.is_err());
    let refund = json!({ "payload_type": "Refund", "refund_id": "ref_1", "payment_id": pay_id, "amount": 1_000, "currency": "USD", "status": "succeeded" });
    hook(&w.at, &format!("{sub}-ref"), "refund.succeeded", refund).await;
    assert_eq!(events(&w, account).await.iter().filter(|e| *e == "refunded").count(), 1);
    let refunded: i64 = w.pool.get().await.unwrap().query_one("SELECT refunded FROM payments WHERE id = $1", &[&pay_id]).await.unwrap().get(0);
    assert_eq!(refunded, 1_000, "what's been refunded of the payment, kept on it");

    let body = json!({ "type": "subscription.cancelled", "timestamp": iso(now()), "data": w.dodo.event(&sub, "cancelled") }).to_string();
    let (id, ts, _) = signed("msg_forged", now(), &body);
    let (s, _) = send(&w.at, (id, ts, "v1,AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=".into()), body.clone()).await;
    assert_eq!(s, 400, "not Dodo's signature");
    let (s, _) = send(&w.at, signed("msg_replayed", now() - 600, &body), body).await;
    assert_eq!(s, 400, "Dodo's, but ten minutes old: a replay");
    assert_eq!(plan_of(&w, account).await.0, "scale", "and nothing changed");
}

/// Last month's extra calls: each at the price of the plan it was made on, one
/// charge for the total, once, however many runs at once; a run that stopped
/// part way isn't charged again; an amount carried isn't counted twice.
#[tokio::test(flavor = "multi_thread")]
async fn a_months_extra_calls_are_charged_once_at_the_plan_they_were_made_on() {
    let Some(pool) = pool().await else { return };
    let w = world(pool).await;
    let (account, _, session) = customer(&w.pool).await;
    let sub = subscribed(&w, account, &session).await;
    let c = w.pool.get().await.unwrap();
    let last = "(date_trunc('month', now() AT TIME ZONE 'utc') - interval '1 month')::date";
    // 1,500 past the month on Build, then 1,000 on Scale: $0.002 and $0.001 each.
    c.execute(&format!("INSERT INTO extra_calls (account_id, month, plan, calls) VALUES ($1, {last}, 'build', 1500), ($1, {last}, 'scale', 1000)"), &[&account]).await.unwrap();
    let (a, b) = tokio::join!(bill_extra(&w.billing, &w.pool), bill_extra(&w.billing, &w.pool));
    a.unwrap();
    b.unwrap();
    bill_extra(&w.billing, &w.pool).await.unwrap();
    let charges: Vec<Value> = w.dodo.calls.lock().unwrap().iter().filter(|(_, p, _)| *p == format!("/subscriptions/{sub}/charge")).map(|c| c.2.clone()).collect();
    assert_eq!(charges.len(), 1, "once, though two runs went at once and a third after");
    assert_eq!((&charges[0]["product_price"], &charges[0]["product_currency"], &charges[0]["metadata"]["kind"]), (&json!(400), &json!("USD"), &json!("extra")), "1,500 at $0.002 and 1,000 at $0.001, not all at today's plan's price");
    assert!(charges[0]["product_description"].as_str().unwrap().starts_with("2,500 calls past the plan in "));

    // A run that stopped part way (the charge asked for, its row not marked) isn't charged again.
    let (other, _, other_session) = customer(&w.pool).await;
    subscribed(&w, other, &other_session).await;
    c.execute(&format!("INSERT INTO extra_calls (account_id, month, plan, calls) VALUES ($1, {last}, 'build', 900)"), &[&other]).await.unwrap();
    c.execute(&format!("INSERT INTO extra_billed (account_id, month, calls, amount, currency, state) VALUES ($1, {last}, 900, 180, 'USD', 'billing')"), &[&other]).await.unwrap();
    let before = w.dodo.calls.lock().unwrap().iter().filter(|(_, p, _)| p.ends_with("/charge")).count();
    bill_extra(&w.billing, &w.pool).await.unwrap();
    assert_eq!(w.dodo.calls.lock().unwrap().iter().filter(|(_, p, _)| p.ends_with("/charge")).count(), before, "left for a person to check, not charged twice");

    // Under ₹1, in rupees: carried on into this month's row, and the earlier one emptied, so it's never counted twice.
    let (small, _, small_session) = customer(&w.pool).await;
    subscribed_in(&w, small, &small_session, "INR").await;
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
    let sub = subscribed(&w, account, &session).await;
    w.billing.cancel_now(&w.pool, account).await.unwrap();
    assert!(w.dodo.calls.lock().unwrap().iter().any(|(m, p, b)| m == "PATCH" && *p == format!("/subscriptions/{sub}") && b["status"] == json!("cancelled")), "at once");
    let status: String = w.pool.get().await.unwrap().query_one("SELECT status FROM subscriptions WHERE id = $1", &[&sub]).await.unwrap().get(0);
    assert_eq!(status, "cancelled");
    // The account goes; its payments stay, with only its number, as tax law asks.
    w.pool.get().await.unwrap().execute("DELETE FROM accounts WHERE id = $1", &[&account]).await.unwrap();
    let kept: i64 = w.pool.get().await.unwrap().query_one("SELECT count(*) FROM payments WHERE account_id = $1", &[&account]).await.unwrap().get(0);
    assert_eq!(kept, 1, "the payment's record outlives the account");
}

/// Back from checkout: the subscription Dodo made is applied at once, without
/// waiting for the webhook; another account's, or a made-up id, changes
/// nothing; with no id, the account's own paid checkout is found.
#[tokio::test(flavor = "multi_thread")]
async fn back_from_checkout_the_plan_starts_at_once() {
    let Some(pool) = pool().await else { return };
    let w = world(pool).await;
    let (id, _, session) = customer(&w.pool).await;
    let (_, _, other) = customer(&w.pool).await;
    let (_, v) = ask(&w, "POST", "/v1/billing/subscribe", &session, json!({ "plan": "build" })).await;
    let sub = w.dodo.pay(v["url"].as_str().unwrap());
    assert_eq!(ask(&w, "POST", "/v1/billing/confirm", &other, json!({ "subscription": sub })).await.0, 404, "another account's subscription");
    assert_eq!(ask(&w, "POST", "/v1/billing/confirm", &session, json!({ "subscription": "../products" })).await.0, 400, "not a subscription id");
    assert_eq!(plan_of(&w, id).await, ("free".into(), false));

    w.dodo.set(&sub, |s| s["status"] = json!("pending"));
    assert_eq!(ask(&w, "POST", "/v1/billing/confirm", &session, json!({ "subscription": sub })).await, (200, json!({ "status": "pending", "plan": "free" })), "the first payment still on its way");
    w.dodo.set(&sub, |s| s["status"] = json!("active"));
    assert_eq!(ask(&w, "POST", "/v1/billing/confirm", &session, json!({ "subscription": sub })).await, (200, json!({ "status": "active", "plan": "build" })));
    assert_eq!(plan_of(&w, id).await, ("build".into(), false));
    assert!(w.dodo.calls.lock().unwrap().iter().any(|(m, p, _)| m == "GET" && *p == format!("/subscriptions/{sub}")), "Dodo was asked where it stands");

    // From the checkout over the dashboard, with no id: the account's own checkout, looked up.
    let (other_id, _, other) = customer(&w.pool).await;
    let (_, v) = ask(&w, "POST", "/v1/billing/subscribe", &other, json!({ "plan": "scale", "yearly": true })).await;
    assert_eq!(ask(&w, "POST", "/v1/billing/confirm", &other, json!({})).await, (200, json!({ "status": "pending", "plan": "free" })), "not paid yet");
    w.dodo.pay(v["url"].as_str().unwrap());
    assert_eq!(ask(&w, "POST", "/v1/billing/confirm", &other, json!({})).await, (200, json!({ "status": "active", "plan": "scale" })));
    assert_eq!(plan_of(&w, other_id).await, ("scale".into(), true));
    assert_eq!(ask(&w, "POST", "/v1/billing/confirm", &other, json!({})).await, (200, json!({ "status": "active", "plan": "scale" })), "asked again, where it stands");
}

/// Against Dodo's own test mode (no money moves), with the test key in
/// MORPHSCREEN_DODO_API_KEY: the products and checkouts we ask for are ones
/// Dodo makes, and an unpaid checkout reads back as unpaid. Run by hand:
/// cargo test --release -p morphscreen-api --test billing -- --ignored
#[tokio::test(flavor = "multi_thread")]
#[ignore]
async fn dodos_test_mode_makes_what_we_ask_for() {
    let Some(pool) = pool().await else { return };
    let Ok(key) = std::env::var("MORPHSCREEN_DODO_API_KEY") else {
        eprintln!("skipped: set MORPHSCREEN_DODO_API_KEY to a dodo_test_ key");
        return;
    };
    assert!(key.starts_with("dodo_test_"), "a test key only");
    // Our test database's products are another business's to Dodo: made again here.
    pool.get().await.unwrap().execute("DELETE FROM dodo_products", &[]).await.unwrap();
    let mut w = world(pool).await;
    let billing = Arc::new(Billing::new(&key, "whsec_dGVzdA=="));
    let mut api = Api::new(None);
    api.meter = Some(Arc::new(Meter::new(w.pool.clone())));
    api.billing = Some(billing.clone());
    w.at = serve(api).await;
    for (currency, yearly) in [("USD", false), ("INR", true)] {
        let (_, _, session) = customer(&w.pool).await;
        let (s, v) = ask(&w, "POST", "/v1/billing/subscribe", &session, json!({ "plan": "build", "yearly": yearly, "currency": currency })).await;
        assert_eq!(s, 200, "{currency}: {v}");
        let url = v["url"].as_str().unwrap();
        assert!(url.starts_with("https://test.checkout.dodopayments.com/"), "{url}");
        let (s, again) = ask(&w, "POST", "/v1/billing/subscribe", &session, json!({ "plan": "build", "yearly": yearly, "currency": currency })).await;
        assert_eq!((s, &again["url"]), (200, &v["url"]), "the same checkout again");
        // Its own checkout read back from Dodo (not the hourly look, which would ask about every test's).
        assert_eq!(ask(&w, "POST", "/v1/billing/confirm", &session, json!({})).await, (200, json!({ "status": "pending", "plan": "free" })), "unpaid reads back as unpaid");
    }
}
