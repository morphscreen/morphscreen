//! Billing (roadmap G11) with Razorpay Subscriptions. A customer signed in
//! (the dashboard's session) subscribes to Build or Scale, monthly or yearly,
//! in Razorpay's checkout over the dashboard (its hosted page as a fallback);
//! the plan starts when Razorpay says the first charge went through, which
//! the checkout's signed answer tells us at once and the webhook again. Razorpay's webhooks, checked by their
//! signature and handled once each, carry the rest: renewals, a failed
//! charge (Razorpay retries; we mail) and the end of retries (back to free),
//! cancellations at the end of the paid period, refunds. A plan change takes
//! effect at once, the quota with it. Calls past a month are billed once, as
//! an add-on on the next invoice.
//!
//!   GET  /v1/billing              the plan, the subscription, the prices
//!   POST /v1/billing/subscribe    {plan, yearly, currency}: a subscription to pay in checkout
//!   POST /v1/billing/confirm      {payment, subscription, signature}: checkout's answer, checked
//!   POST /v1/billing/change       {plan, yearly}: at once
//!   POST /v1/billing/cancel       at the end of the paid period
//!   POST /v1/billing/razorpay     Razorpay's webhooks
//!
//! Prices are plans.rs's; rupees for Indian billing addresses. GST is added
//! once the company charges it (MORPHSCREEN_GST_PERCENT, 0 until then).

use crate::events::{track, About, Event};
use crate::plans::{self, Plan};
use crate::{accounts, Api, Failure};
use axum::body::Bytes;
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use hmac::{Hmac, Mac};
use serde_json::{json, Map, Value};
use sha2::Sha256;
use std::sync::Arc;

/// Billing cycles a subscription runs for before it has to be renewed by hand.
const MONTHS: i64 = 120;
const YEARS: i64 = 10;
/// Razorpay's least charge for an add-on: ₹1, $1.
const LEAST: i64 = 100;

pub struct Billing {
    key_id: String,
    key_secret: String,
    webhook_secret: String,
    /// Razorpay's API (https://api.razorpay.com/v1), or a test's stand-in.
    pub base: String,
    /// GST added to every amount, once the company charges it.
    pub gst_percent: i64,
    http: reqwest::Client,
}

impl Billing {
    /// From MORPHSCREEN_RAZORPAY_KEY_ID, _KEY_SECRET and _WEBHOOK_SECRET (and
    /// _URL for a stand-in); off without them.
    pub fn from_env() -> Option<Billing> {
        let var = |n: &str| std::env::var(n).ok().map(|v| v.trim().to_string()).filter(|v| !v.is_empty());
        let mut b = Billing::new(&var("MORPHSCREEN_RAZORPAY_KEY_ID")?, &var("MORPHSCREEN_RAZORPAY_KEY_SECRET")?, &var("MORPHSCREEN_RAZORPAY_WEBHOOK_SECRET")?);
        if let Some(u) = var("MORPHSCREEN_RAZORPAY_URL") {
            b.base = u.trim_end_matches('/').to_string();
        }
        b.gst_percent = var("MORPHSCREEN_GST_PERCENT").and_then(|g| g.parse().ok()).filter(|g| (0..=28).contains(g)).unwrap_or(0);
        Some(b)
    }

    pub fn new(key_id: &str, key_secret: &str, webhook_secret: &str) -> Billing {
        Billing {
            key_id: key_id.into(),
            key_secret: key_secret.into(),
            webhook_secret: webhook_secret.into(),
            base: "https://api.razorpay.com/v1".into(),
            gst_percent: 0,
            http: reqwest::Client::builder().timeout(std::time::Duration::from_secs(20)).build().expect("HTTP client"),
        }
    }

    /// A call to Razorpay's API; its answer, or what it said was wrong.
    async fn call(&self, method: reqwest::Method, path: &str, body: Option<Value>) -> Result<Value, String> {
        let mut r = self.http.request(method, format!("{}{path}", self.base)).basic_auth(&self.key_id, Some(&self.key_secret));
        if let Some(b) = body {
            r = r.json(&b);
        }
        let res = r.send().await.map_err(|e| format!("Razorpay can't be reached: {e}"))?;
        let ok = res.status().is_success();
        let v: Value = res.json().await.unwrap_or(Value::Null);
        if ok {
            Ok(v)
        } else {
            Err(v["error"]["description"].as_str().unwrap_or("Razorpay turned the request down").to_string())
        }
    }

    /// Whether checkout's answer for a subscription is Razorpay's: HMAC-SHA256
    /// of "payment|subscription" with the key secret, in hex.
    pub fn paid(&self, payment: &str, subscription: &str, signature: &str) -> bool {
        let mut mac = Hmac::<Sha256>::new_from_slice(self.key_secret.as_bytes()).expect("any key length");
        mac.update(format!("{payment}|{subscription}").as_bytes());
        let Some(given) = unhex(signature.trim()) else { return false };
        mac.verify_slice(&given).is_ok()
    }

    /// Whether a webhook's body carries Razorpay's signature (HMAC-SHA256
    /// of the raw body with the webhook secret, in hex).
    pub fn signed(&self, body: &[u8], signature: &str) -> bool {
        let mut mac = Hmac::<Sha256>::new_from_slice(self.webhook_secret.as_bytes()).expect("any key length");
        mac.update(body);
        let Some(given) = unhex(signature.trim()) else { return false };
        mac.verify_slice(&given).is_ok()
    }

    /// What a plan costs a cycle in `currency`'s smallest unit, GST included.
    pub fn amount(&self, plan: &Plan, yearly: bool, currency: &str) -> Option<i64> {
        let base = match (currency, yearly) {
            ("INR", false) => plan.inr_month as i64 * 100,
            ("INR", true) => plan.inr_year as i64 * 100,
            ("USD", false) => plan.usd_month as i64 * 100,
            ("USD", true) => plan.usd_year as i64 * 100,
            _ => return None,
        };
        (base > 0).then(|| base + base * self.gst_percent / 100)
    }

    /// Razorpay's plan for ours, made the first time it's needed.
    async fn plan_id(&self, pool: &deadpool_postgres::Pool, plan: &Plan, yearly: bool, currency: &str) -> Result<String, Failure> {
        let amount = self.amount(plan, yearly, currency).ok_or_else(|| Failure::bad("invalid_input", "plan is build or scale, currency INR or USD"))?;
        let c = pool.get().await.map_err(unavailable)?;
        if let Some(r) = c.query_opt("SELECT id FROM razorpay_plans WHERE plan = $1 AND yearly = $2 AND currency = $3 AND amount = $4", &[&plan.name, &yearly, &currency, &amount]).await.map_err(db)? {
            return Ok(r.get(0));
        }
        let name = format!("MorphScreen {}{}, {}", plan.name[..1].to_uppercase(), &plan.name[1..], if yearly { "yearly" } else { "monthly" });
        let made = self
            .call(
                reqwest::Method::POST,
                "/plans",
                Some(json!({
                    "period": if yearly { "yearly" } else { "monthly" }, "interval": 1,
                    "item": { "name": name, "amount": amount, "currency": currency, "description": format!("{} calls a month", crate::mail::count(plan.monthly as i64)) },
                    "notes": { "plan": plan.name, "yearly": yearly.to_string() },
                })),
            )
            .await
            .map_err(razorpay)?;
        let id = made["id"].as_str().ok_or_else(|| razorpay("no plan id".into()))?.to_string();
        // Two first subscriptions at once may each make one: the one kept first is everyone's.
        let kept = c
            .query_one(
                "INSERT INTO razorpay_plans (plan, yearly, currency, amount, id) VALUES ($1, $2, $3, $4, $5)
                 ON CONFLICT (plan, yearly, currency, amount) DO UPDATE SET id = razorpay_plans.id RETURNING id",
                &[&plan.name, &yearly, &currency, &amount, &id],
            )
            .await
            .map_err(db)?;
        Ok(kept.get(0))
    }

    /// Cancels an account's live subscription at once (a deletion, or the
    /// admin putting it on free); how many it had, none when it has none.
    pub async fn cancel_now(&self, pool: &deadpool_postgres::Pool, account: i64) -> Result<usize, String> {
        let c = pool.get().await.map_err(|e| e.to_string())?;
        let live = c
            .query("SELECT id FROM subscriptions WHERE account_id = $1 AND status IN ('created', 'authenticated', 'active', 'pending')", &[&account])
            .await
            .map_err(crate::db::said)?;
        for r in &live {
            let id: String = r.get(0);
            self.call(reqwest::Method::POST, &format!("/subscriptions/{id}/cancel"), Some(json!({ "cancel_at_cycle_end": 0 }))).await?;
            c.execute("UPDATE subscriptions SET status = 'cancelled', updated_at = now() WHERE id = $1", &[&id]).await.map_err(crate::db::said)?;
        }
        Ok(live.len())
    }

    /// Puts an account's live subscription on another plan at once, so what
    /// Razorpay charges from now is that plan's; its id, or None when it has none.
    pub async fn change_now(&self, pool: &deadpool_postgres::Pool, account: i64, plan: &Plan, yearly: bool) -> Result<Option<String>, Failure> {
        let c = pool.get().await.map_err(unavailable)?;
        let Some((id, _, _, currency, _)) = live(&c, account).await? else { return Ok(None) };
        let plan_id = self.plan_id(pool, plan, yearly, &currency).await?;
        self.call(reqwest::Method::PATCH, &format!("/subscriptions/{id}"), Some(json!({ "plan_id": plan_id, "schedule_change_at": "now" }))).await.map_err(razorpay)?;
        c.execute("UPDATE subscriptions SET plan = $2, yearly = $3, updated_at = now() WHERE id = $1", &[&id, &plan.name, &yearly]).await.map_err(db)?;
        Ok(Some(id))
    }

    /// Refunds a payment, all of it or `amount` of it (the admin's).
    pub async fn refund(&self, payment: &str, amount: Option<i64>) -> Result<Value, String> {
        if !payment.starts_with("pay_") || payment.len() > 40 || !payment.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_') {
            return Err("not a Razorpay payment id".into());
        }
        let body = amount.map_or(json!({}), |a| json!({ "amount": a }));
        self.call(reqwest::Method::POST, &format!("/payments/{payment}/refund"), Some(body)).await
    }
}

fn unhex(s: &str) -> Option<Vec<u8>> {
    (s.len() % 2 == 0 && s.bytes().all(|c| c.is_ascii_hexdigit())).then(|| (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap()).collect())
}

fn unavailable(e: impl std::fmt::Display) -> Failure {
    Failure::new(StatusCode::SERVICE_UNAVAILABLE, "accounts_unavailable", format!("accounts can't be reached just now ({e})"))
}

fn db(e: tokio_postgres::Error) -> Failure {
    unavailable(crate::db::said(e))
}

fn razorpay(e: String) -> Failure {
    Failure::new(StatusCode::BAD_GATEWAY, "billing_unavailable", format!("Razorpay: {e}"))
}

fn closed() -> Failure {
    Failure::new(StatusCode::SERVICE_UNAVAILABLE, "billing_closed", "billing isn't open on this server")
}

fn parts(api: &Api) -> Result<(&Billing, &deadpool_postgres::Pool), Failure> {
    Ok((api.billing.as_deref().ok_or_else(closed)?, &api.meter.as_ref().ok_or_else(closed)?.pool))
}

fn object(body: &Bytes) -> Result<Map<String, Value>, Failure> {
    match serde_json::from_slice::<Value>(body) {
        Ok(Value::Object(o)) => Ok(o),
        _ => Err(Failure::bad("invalid_json", "the body is a JSON object")),
    }
}

/// The plan a request names, and whether yearly.
fn chosen(o: &Map<String, Value>) -> Result<(&'static Plan, bool), Failure> {
    let plan = o.get("plan").and_then(Value::as_str).and_then(plans::plan).filter(|p| p.usd_month > 0).ok_or_else(|| Failure::bad("invalid_input", "plan is build or scale"))?;
    Ok((plan, o.get("yearly").and_then(Value::as_bool).unwrap_or(false)))
}

/// The account's newest subscription that's still running: (id, plan, yearly, currency, status).
async fn live(c: &deadpool_postgres::Object, account: i64) -> Result<Option<(String, String, bool, String, String)>, Failure> {
    Ok(c
        .query_opt(
            "SELECT id, plan, yearly, currency, status FROM subscriptions WHERE account_id = $1 AND status IN ('authenticated', 'active', 'pending') ORDER BY created_at DESC LIMIT 1",
            &[&account],
        )
        .await
        .map_err(db)?
        .map(|r| (r.get(0), r.get(1), r.get(2), r.get(3), r.get(4))))
}

/// GET /v1/billing: the account's plan, its subscription and the prices.
pub async fn status(State(api): State<Arc<Api>>, headers: HeaderMap) -> Result<Response, Failure> {
    let (account, _) = crate::signup::session_account(&api, &headers).await?;
    let (b, pool) = parts(&api)?;
    let c = pool.get().await.map_err(unavailable)?;
    let a = c.query_one("SELECT plan, yearly FROM accounts WHERE id = $1", &[&account]).await.map_err(db)?;
    let sub = c
        .query_opt("SELECT id, plan, yearly, currency, status, current_end::text FROM subscriptions WHERE account_id = $1 ORDER BY created_at DESC LIMIT 1", &[&account])
        .await
        .map_err(db)?
        .map(|r| json!({ "id": r.get::<_, String>(0), "plan": r.get::<_, String>(1), "yearly": r.get::<_, bool>(2), "currency": r.get::<_, String>(3), "status": r.get::<_, String>(4), "current_end": r.get::<_, Option<String>>(5) }));
    let prices: Vec<Value> = plans::PLANS
        .iter()
        .filter(|p| p.usd_month > 0)
        .map(|p| json!({ "plan": p.name, "calls": p.monthly, "INR": { "month": b.amount(p, false, "INR"), "year": b.amount(p, true, "INR") }, "USD": { "month": b.amount(p, false, "USD"), "year": b.amount(p, true, "USD") } }))
        .collect();
    Ok(Json(json!({ "plan": a.get::<_, String>(0), "yearly": a.get::<_, bool>(1), "subscription": sub, "prices": prices, "gst_percent": b.gst_percent })).into_response())
}

/// POST /v1/billing/subscribe: a subscription, and Razorpay's page to pay on.
pub async fn subscribe(State(api): State<Arc<Api>>, headers: HeaderMap, body: Bytes) -> Result<Response, Failure> {
    let (account, _) = crate::signup::session_account(&api, &headers).await?;
    let (b, pool) = parts(&api)?;
    let o = object(&body)?;
    let (plan, yearly) = chosen(&o)?;
    let currency = match o.get("currency").and_then(Value::as_str).unwrap_or("INR") {
        c @ ("INR" | "USD") => c,
        _ => return Err(Failure::bad("invalid_input", "currency is INR or USD")),
    };
    let c = pool.get().await.map_err(unavailable)?;
    if live(&c, account).await?.is_some() {
        return Err(Failure::new(StatusCode::CONFLICT, "already_subscribed", "this account already pays for a plan: change it instead"));
    }
    let plan_id = b.plan_id(pool, plan, yearly, currency).await?;
    let made = b
        .call(reqwest::Method::POST, "/subscriptions", Some(json!({ "plan_id": plan_id, "total_count": if yearly { YEARS } else { MONTHS }, "customer_notify": 1, "notes": { "account": account.to_string() } })))
        .await
        .map_err(razorpay)?;
    let id = made["id"].as_str().ok_or_else(|| razorpay("no subscription id".into()))?.to_string();
    c.execute("INSERT INTO subscriptions (id, account_id, plan, yearly, currency, status) VALUES ($1, $2, $3, $4, $5, $6)", &[&id, &account, &plan.name, &yearly, &currency, &made["status"].as_str().unwrap_or("created")])
        .await
        .map_err(db)?;
    // Checkout opens on the dashboard with the public key; the hosted page is for when it can't.
    Ok(Json(json!({ "subscription": id, "key": b.key_id, "pay_at": made["short_url"] })).into_response())
}

/// POST /v1/billing/confirm: checkout's answer when the first payment went
/// through. Its signature is checked against the subscription this account
/// made, then Razorpay is asked where the subscription stands, so the plan
/// starts now rather than when the webhook arrives (which still comes, and
/// changes nothing twice).
pub async fn confirm(State(api): State<Arc<Api>>, headers: HeaderMap, body: Bytes) -> Result<Response, Failure> {
    let (account, _) = crate::signup::session_account(&api, &headers).await?;
    let (b, pool) = parts(&api)?;
    let o = object(&body)?;
    let field = |k: &str| o.get(k).and_then(Value::as_str).filter(|v| !v.is_empty() && v.len() <= 200).ok_or_else(|| Failure::bad("invalid_input", format!("{k} is what checkout answered")));
    let (payment, sub_id, signature) = (field("payment")?, field("subscription")?, field("signature")?);
    let mut c = pool.get().await.map_err(unavailable)?;
    if c.query_opt("SELECT 1 FROM subscriptions WHERE id = $1 AND account_id = $2", &[&sub_id, &account]).await.map_err(db)?.is_none() {
        return Err(Failure::new(StatusCode::NOT_FOUND, "not_found", "this account made no subscription with that id"));
    }
    if !b.paid(payment, sub_id, signature) {
        return Err(Failure::bad("invalid_signature", "checkout's signature doesn't match this subscription"));
    }
    let sub = b.call(reqwest::Method::GET, &format!("/subscriptions/{sub_id}"), None).await.map_err(razorpay)?;
    let status = sub["status"].as_str().unwrap_or("created").to_string();
    let t = c.transaction().await.map_err(db)?;
    t.execute(
        "UPDATE subscriptions SET status = $2, current_end = coalesce(to_timestamp($3::float8), current_end), updated_at = now() WHERE id = $1",
        &[&sub_id, &status, &sub["current_end"].as_i64().map(|e| e as f64)],
    )
    .await
    .map_err(db)?;
    if status == "active" {
        let (plan, yearly) = subscribed(&t, sub_id, sub["plan_id"].as_str().unwrap_or("")).await?;
        set_plan(&t, account, &plan, yearly).await?;
    }
    let plan: String = t.query_one("SELECT plan FROM accounts WHERE id = $1", &[&account]).await.map_err(db)?.get(0);
    t.commit().await.map_err(db)?;
    Ok(Json(json!({ "status": status, "plan": plan })).into_response())
}

/// The plan a subscription is for: the one Razorpay names, or the one it was made for.
async fn subscribed(t: &deadpool_postgres::Transaction<'_>, sub_id: &str, plan_id: &str) -> Result<(String, bool), Failure> {
    let named = t.query_opt("SELECT plan, yearly FROM razorpay_plans WHERE id = $1", &[&plan_id]).await.map_err(db)?;
    let (plan, yearly): (String, bool) = match named {
        Some(r) => (r.get(0), r.get(1)),
        None => {
            let r = t.query_one("SELECT plan, yearly FROM subscriptions WHERE id = $1", &[&sub_id]).await.map_err(db)?;
            (r.get(0), r.get(1))
        }
    };
    t.execute("UPDATE subscriptions SET plan = $2, yearly = $3 WHERE id = $1", &[&sub_id, &plan, &yearly]).await.map_err(db)?;
    Ok((plan, yearly))
}

/// POST /v1/billing/change: another plan on the same subscription, at once.
pub async fn change(State(api): State<Arc<Api>>, headers: HeaderMap, body: Bytes) -> Result<Response, Failure> {
    let (account, email) = crate::signup::session_account(&api, &headers).await?;
    let (b, pool) = parts(&api)?;
    let (plan, yearly) = chosen(&object(&body)?)?;
    b.change_now(pool, account, plan, yearly).await?.ok_or_else(|| Failure::new(StatusCode::CONFLICT, "not_subscribed", "this account has no plan to change: subscribe first"))?;
    accounts::set_plan(pool, &email, plan.name, yearly, "billing").await.map_err(unavailable)?;
    Ok(Json(json!({ "plan": plan.name, "yearly": yearly })).into_response())
}

/// POST /v1/billing/cancel: the plan runs to the end of what's paid, then free.
pub async fn cancel(State(api): State<Arc<Api>>, headers: HeaderMap) -> Result<Response, Failure> {
    let (account, _) = crate::signup::session_account(&api, &headers).await?;
    let (b, pool) = parts(&api)?;
    let c = pool.get().await.map_err(unavailable)?;
    let (id, ..) = live(&c, account).await?.ok_or_else(|| Failure::new(StatusCode::CONFLICT, "not_subscribed", "this account has no plan to cancel"))?;
    let v = b.call(reqwest::Method::POST, &format!("/subscriptions/{id}/cancel"), Some(json!({ "cancel_at_cycle_end": 1 }))).await.map_err(razorpay)?;
    Ok(Json(json!({ "cancelled": true, "until": v["current_end"] })).into_response())
}

/// The account a subscription belongs to, and its address.
async fn owner(t: &deadpool_postgres::Transaction<'_>, sub: &str) -> Result<Option<(i64, String)>, Failure> {
    Ok(t.query_opt("SELECT a.id, a.email FROM subscriptions s JOIN accounts a ON a.id = s.account_id WHERE s.id = $1 FOR UPDATE OF s", &[&sub]).await.map_err(db)?.map(|r| (r.get(0), r.get(1))))
}

fn mail(api: &Api, to: String, subject: &'static str, text: String) {
    if let Some(m) = api.mailer.clone() {
        tokio::spawn(async move {
            if let Err(e) = m.send(&to, subject, text).await {
                eprintln!("billing: mail: {e}");
            }
        });
    }
}

/// POST /v1/billing/razorpay: a webhook. Signed, or turned down; once each,
/// however often Razorpay sends it.
pub async fn webhook(State(api): State<Arc<Api>>, headers: HeaderMap, body: Bytes) -> Result<Response, Failure> {
    let (b, pool) = parts(&api)?;
    let signature = headers.get("x-razorpay-signature").and_then(|v| v.to_str().ok()).unwrap_or("");
    if !b.signed(&body, signature) {
        return Err(Failure::bad("invalid_signature", "the webhook's signature doesn't match"));
    }
    let v: Value = serde_json::from_slice(&body).map_err(|_| Failure::bad("invalid_json", "the webhook is JSON"))?;
    let event = v["event"].as_str().unwrap_or("").to_string();
    let event_id = headers.get("x-razorpay-event-id").and_then(|v| v.to_str().ok()).map(str::to_string).unwrap_or_else(|| format!("{event}:{}", crate::signup::hash_hex(&body)));
    let mut c = pool.get().await.map_err(unavailable)?;
    let t = c.transaction().await.map_err(db)?;
    if t.execute("INSERT INTO billing_events (id, event) VALUES ($1, $2) ON CONFLICT DO NOTHING", &[&event_id, &event]).await.map_err(db)? == 0 {
        return Ok(Json(json!({ "handled": "before" })).into_response());
    }
    let sub = &v["payload"]["subscription"]["entity"];
    let sub_id = sub["id"].as_str().unwrap_or("").to_string();
    let pay = &v["payload"]["payment"]["entity"];
    // The account's plan, as the event leaves it, and what to tell the customer.
    let mut to_mail: Option<(String, &'static str, String)> = None;
    if event.starts_with("subscription.") {
        let Some((account, email)) = owner(&t, &sub_id).await? else {
            t.commit().await.map_err(db)?;
            eprintln!("billing: {event} for a subscription not ours");
            return Ok(Json(json!({ "handled": "not ours" })).into_response());
        };
        let status = sub["status"].as_str().unwrap_or("").to_string();
        let current_end = sub["current_end"].as_i64();
        t.execute("UPDATE subscriptions SET status = $2, current_end = coalesce(to_timestamp($3::float8), current_end), updated_at = now() WHERE id = $1", &[&sub_id, &status, &current_end.map(|e| e as f64)])
            .await
            .map_err(db)?;
        let about = About { account: Some(account), ..About::default() };
        match event.as_str() {
            "subscription.activated" | "subscription.charged" | "subscription.updated" | "subscription.resumed" => {
                let (plan, yearly) = subscribed(&t, &sub_id, sub["plan_id"].as_str().unwrap_or("")).await?;
                set_plan(&t, account, &plan, yearly).await?;
                if event == "subscription.charged" {
                    let (pid, amount, currency) = (pay["id"].as_str().unwrap_or(""), pay["amount"].as_i64().unwrap_or(0), pay["currency"].as_str().unwrap_or(""));
                    t.execute("INSERT INTO payments (id, account_id, subscription_id, amount, currency) VALUES ($1, $2, $3, $4, $5) ON CONFLICT DO NOTHING", &[&pid, &account, &sub_id, &amount, &currency])
                        .await
                        .map_err(db)?;
                    let first = sub["paid_count"].as_i64() == Some(1);
                    let props = json!({ "plan": sub["plan_id"], "amount": amount, "currency": currency, "payment": pid, "subscription": sub_id });
                    track(&t, if first { Event::PlanStarted } else { Event::PlanRenewed }, about, props).await.map_err(unavailable)?;
                }
            }
            "subscription.pending" => {
                track(&t, Event::PaymentFailed, about, json!({ "subscription": sub_id, "payment": pay["id"] })).await.map_err(unavailable)?;
                to_mail = Some((email, "MorphScreen: your payment didn't go through", "Hi,\n\nYour MorphScreen plan's payment didn't go through. Razorpay will try again over the next few days; your plan goes on meanwhile. To pay another way, reply to this mail.\n\nMorphScreen\n".into()));
            }
            "subscription.halted" => {
                set_plan(&t, account, "free", false).await?;
                track(&t, Event::PaymentFailed, about, json!({ "subscription": sub_id, "halted": true })).await.map_err(unavailable)?;
                to_mail = Some((email, "MorphScreen: your plan has stopped", "Hi,\n\nYour MorphScreen plan's payment couldn't be made after several tries, so the account is on the free plan now. Your keys and everything else are as they were. To start paying again, subscribe from the dashboard, or reply to this mail.\n\nMorphScreen\n".into()));
            }
            "subscription.cancelled" | "subscription.completed" | "subscription.expired" => {
                set_plan(&t, account, "free", false).await?;
                track(&t, Event::PlanCancelled, about, json!({ "subscription": sub_id, "as": event })).await.map_err(unavailable)?;
                to_mail = Some((email, "MorphScreen: your plan has ended", "Hi,\n\nYour MorphScreen plan has ended and the account is on the free plan now. Your keys and everything else are as they were.\n\nMorphScreen\n".into()));
            }
            _ => {}
        }
    } else if event == "refund.processed" {
        let r = &v["payload"]["refund"]["entity"];
        let payment = r["payment_id"].as_str().unwrap_or("");
        if let Some(account) = t.query_opt("SELECT account_id FROM payments WHERE id = $1", &[&payment]).await.map_err(db)?.map(|r| r.get::<_, i64>(0)) {
            let props = json!({ "refund": r["id"], "payment": payment, "amount": r["amount"], "currency": r["currency"] });
            track(&t, Event::Refunded, About { account: Some(account), ..About::default() }, props).await.map_err(unavailable)?;
        }
    }
    t.commit().await.map_err(db)?;
    if let Some((to, subject, text)) = to_mail {
        mail(&api, to, subject, text);
    }
    Ok(Json(json!({ "handled": event })).into_response())
}

/// The account's plan, set by billing; an event when it changes.
async fn set_plan(t: &deadpool_postgres::Transaction<'_>, account: i64, plan: &str, yearly: bool) -> Result<(), Failure> {
    let r = t.query_one("SELECT plan, yearly FROM accounts WHERE id = $1 FOR UPDATE", &[&account]).await.map_err(db)?;
    let (from, was_yearly): (String, bool) = (r.get(0), r.get(1));
    if (from.as_str(), was_yearly) != (plan, yearly) {
        t.execute("UPDATE accounts SET plan = $2, yearly = $3 WHERE id = $1", &[&account, &plan, &yearly]).await.map_err(db)?;
        let props = json!({ "from": from, "to": plan, "was_yearly": was_yearly, "yearly": yearly, "by": "billing" });
        track(t, Event::PlanChanged, About { account: Some(account), ..About::default() }, props).await.map_err(unavailable)?;
    }
    Ok(())
}

/// Bills last month's calls past each paid plan once, as an add-on on its
/// subscription's next invoice; under Razorpay's least, carried to next month.
/// How many add-ons were made.
pub async fn bill_extra(b: &Billing, pool: &deadpool_postgres::Pool) -> Result<usize, String> {
    let c = pool.get().await.map_err(|e| e.to_string())?;
    let rows = c
        .query(
            "SELECT a.id, a.plan, a.bonus_calls, s.id, s.currency, (date_trunc('month', now() AT TIME ZONE 'utc') - interval '1 month')::date::text,
                    (SELECT coalesce(sum(u.calls), 0)::bigint FROM usage_daily u WHERE u.account_id = a.id
                       AND u.day >= (date_trunc('month', now() AT TIME ZONE 'utc') - interval '1 month')::date AND u.day < date_trunc('month', now() AT TIME ZONE 'utc')::date),
                    (SELECT coalesce(sum(e.carried), 0)::bigint FROM extra_billed e WHERE e.account_id = a.id AND e.addon IS NULL)
             FROM accounts a
             JOIN LATERAL (SELECT id, currency FROM subscriptions WHERE account_id = a.id AND status = 'active' ORDER BY created_at DESC LIMIT 1) s ON true
             WHERE a.plan <> 'free'
               AND NOT EXISTS (SELECT 1 FROM extra_billed e WHERE e.account_id = a.id AND e.month = (date_trunc('month', now() AT TIME ZONE 'utc') - interval '1 month')::date)",
            &[],
        )
        .await
        .map_err(crate::db::said)?;
    let mut made = 0;
    for r in rows {
        let (account, plan_name, bonus, sub, currency, month, used, carried): (i64, String, i32, String, String, String, i64, i64) = (r.get(0), r.get(1), r.get(2), r.get(3), r.get(4), r.get(5), r.get(6), r.get(7));
        let Some(plan) = plans::plan(&plan_name) else { continue };
        let extra = (used - plan.monthly as i64 - bonus.max(0) as i64).max(0);
        // A call's price in the smallest unit, to the thousandth: ₹0.20 is 20 paise, $0.002 is 0.2 cents.
        let per_thousand = match currency.as_str() {
            "INR" => plan.inr_extra.map_or(0, |e| (e * 100_000.0).round() as i64),
            _ => plan.extra.map_or(0, |e| (e * 100_000.0).round() as i64),
        };
        let amount = extra * per_thousand / 1000;
        let amount = amount + amount * b.gst_percent / 100;
        let due = amount + carried;
        let addon = if due >= LEAST {
            let name = format!("{} calls past {}", crate::mail::count(extra), month);
            let v = b
                .call(reqwest::Method::POST, &format!("/subscriptions/{sub}/addons"), Some(json!({ "item": { "name": name, "amount": due, "currency": currency }, "quantity": 1 })))
                .await;
            match v {
                Ok(v) => v["id"].as_str().map(str::to_string),
                Err(e) => {
                    eprintln!("billing: extra calls for account {account}: {e}");
                    continue;
                }
            }
        } else {
            None
        };
        c.execute(
            "INSERT INTO extra_billed (account_id, month, calls, amount, currency, addon, carried) VALUES ($1, $2::text::date, $3, $4, $5, $6, $7) ON CONFLICT DO NOTHING",
            &[&account, &month, &extra, &amount, &currency, &addon, &if addon.is_some() { 0i64 } else { due }],
        )
        .await
        .map_err(crate::db::said)?;
        if addon.is_some() {
            // What was carried is billed now.
            c.execute("UPDATE extra_billed SET carried = 0 WHERE account_id = $1 AND addon IS NULL", &[&account]).await.map_err(crate::db::said)?;
            made += 1;
        }
    }
    Ok(made)
}

/// Bills the month's extra calls each hour it hasn't been yet, for as long as the server runs.
pub fn keep_billing(b: Arc<Billing>, pool: deadpool_postgres::Pool) {
    tokio::spawn(async move {
        loop {
            match bill_extra(&b, &pool).await {
                Ok(n) if n > 0 => eprintln!("billing: extra calls billed for {n} accounts"),
                Err(e) => eprintln!("billing: extra calls: {e}"),
                _ => {}
            }
            tokio::time::sleep(std::time::Duration::from_secs(3600)).await;
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_webhook_is_razorpays_when_its_signature_says_so() {
        let b = Billing::new("rzp_test_x", "s", "whsec");
        let body = br#"{"event":"subscription.charged"}"#;
        let mut mac = Hmac::<Sha256>::new_from_slice(b"whsec").unwrap();
        mac.update(body);
        let sig: String = mac.finalize().into_bytes().iter().map(|x| format!("{x:02x}")).collect();
        assert!(b.signed(body, &sig));
        assert!(!b.signed(br#"{"event":"subscription.cancelled"}"#, &sig), "another body");
        assert!(!b.signed(body, "00"), "another signature");
        assert!(!b.signed(body, "not hex"));
    }

    #[test]
    fn amounts_in_paise_and_cents_with_gst_once_charged() {
        let mut b = Billing::new("k", "s", "w");
        let build = plans::plan("build").unwrap();
        assert_eq!((b.amount(build, false, "INR"), b.amount(build, true, "INR"), b.amount(build, false, "USD")), (Some(399_900), Some(3_839_000), Some(4_900)));
        assert_eq!(b.amount(plans::plan("free").unwrap(), false, "INR"), None, "free isn't sold");
        assert_eq!(b.amount(build, false, "EUR"), None);
        b.gst_percent = 18;
        assert_eq!(b.amount(build, false, "INR"), Some(471_882), "₹3,999 and 18%");
    }
}
