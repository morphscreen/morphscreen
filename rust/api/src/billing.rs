//! Billing (roadmap G11) with Dodo Payments, which sells as the merchant of
//! record: it takes the payment, charges and pays each country's tax, and
//! issues the invoice. Prices are in dollars for everyone, rupees for whoever
//! picks them, tax included either way (decided 2026-10-28). A customer signed
//! in (the dashboard's session) subscribes to Build or Scale, monthly or
//! yearly, on Dodo's checkout page, and comes back to the dashboard.
//!
//! What an account pays for lives in three places that must agree: the
//! account's plan (what the API enforces), our row for each subscription, and
//! Dodo's subscription (what's charged). One function, `apply`, moves the
//! first two to Dodo's view of a subscription, whoever brings it: a webhook,
//! the customer coming back from checkout, or the hourly look at every running
//! subscription (`in_step`), which catches a webhook that never came. It
//! ignores an event older than one already applied, and it sets the plan from
//! the subscription paying now, so a late word about an old subscription never
//! moves the plan of an account a newer one pays for. A plan the admin gave
//! (accounts.plan_by) is ended only by the admin.
//!
//! A change of plan is made on the same subscription. A higher plan starts at
//! once, the difference for the rest of the period charged now; monthly to
//! yearly starts a year at once, less what's left of the month; a lower plan
//! starts at the next billing date. Yearly to monthly isn't offered (decided
//! 2026-10-28). A cancellation runs to the end of what's paid and says so;
//! keeping the plan after all takes the cancellation back. Calls past a paid
//! month are charged once, on the subscription, each at the price of the plan
//! it was made on.
//!
//!   GET  /v1/billing              the plan, the subscription paying now, a change to come, the prices
//!   POST /v1/billing/subscribe    {plan, yearly, currency}: Dodo's checkout page to pay on
//!   POST /v1/billing/confirm      {subscription}: back from checkout, the plan applied at once
//!   POST /v1/billing/change       {plan, yearly}: now, or from the next billing date
//!   POST /v1/billing/cancel       at the end of the paid period
//!   POST /v1/billing/keep         the cancellation taken back
//!   POST /v1/billing/portal       Dodo's page for invoices and the payment method
//!   POST /v1/billing/dodo         Dodo's webhooks
//!
//! Prices are plans.rs's.

use crate::events::{track, About, Event};
use crate::plans::{self, Plan};
use crate::{accounts, Api, Failure};
use axum::body::Bytes;
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use base64::Engine;
use hmac::{Hmac, Mac};
use serde_json::{json, Map, Value};
use sha2::Sha256;
use std::sync::Arc;

/// The least we charge for a month's extra calls: ₹1, $1; less is carried to the next month.
const LEAST: i64 = 100;
/// A subscription that pays for its account, or will once its first payment
/// or a failed one's retry goes through, as Dodo names its states.
const LIVE: &str = "('pending', 'active', 'past_due', 'on_hold', 'paused')";
/// How long an unpaid checkout is handed back for the same plan.
const CHECKOUT_HOURS: i64 = 24;
/// How far a webhook's time may be from ours before it's taken for a replay.
const WEBHOOK_TOLERANCE: f64 = 300.0;
const TEST_HOST: &str = "https://test.dodopayments.com";
const LIVE_HOST: &str = "https://live.dodopayments.com";

pub struct Billing {
    key: String,
    /// The webhook secret's key: what follows "whsec_", base64-decoded.
    webhook_key: Vec<u8>,
    /// Dodo's API (test or live, by the key), or a test's stand-in.
    pub base: String,
    /// The pause between the hourly look's calls, so a long list of
    /// subscriptions never runs into Dodo's rate limit (none in tests).
    pub pace: std::time::Duration,
    /// How long between looks while Dodo takes a change's charge (none in tests).
    pub wait: std::time::Duration,
    http: reqwest::Client,
}

/// Our row for a subscription.
#[derive(Clone, Debug)]
pub struct Sub {
    pub id: String,
    pub plan: String,
    pub yearly: bool,
    pub currency: String,
    pub status: String,
    pub current_end: Option<f64>,
    pub ends_at: Option<f64>,
    pub next_plan: Option<String>,
    pub next_yearly: Option<bool>,
    pub next_at: Option<f64>,
    pub customer_id: Option<String>,
}

const SUB_COLUMNS: &str = "id, plan, yearly, currency, status, extract(epoch FROM current_end)::float8, extract(epoch FROM ends_at)::float8, next_plan, next_yearly, extract(epoch FROM next_at)::float8, customer_id";

fn sub_of(r: &tokio_postgres::Row) -> Sub {
    Sub {
        id: r.get(0),
        plan: r.get(1),
        yearly: r.get(2),
        currency: r.get(3),
        status: r.get(4),
        current_end: r.get(5),
        ends_at: r.get(6),
        next_plan: r.get(7),
        next_yearly: r.get(8),
        next_at: r.get(9),
        customer_id: r.get(10),
    }
}

/// What applying Dodo's view of a subscription left to do once the
/// transaction is in: mail.
#[derive(Default)]
pub struct Applied {
    pub account: i64,
    pub email: String,
    /// The event was older than one already applied: our row and the plan stayed.
    pub stale: bool,
    /// The account's plan went to free because of it.
    pub ended: bool,
    /// Another subscription charging the account at the same time.
    pub duplicate: Option<String>,
}

impl Billing {
    /// From MORPHSCREEN_DODO_API_KEY and MORPHSCREEN_DODO_WEBHOOK_SECRET (and
    /// MORPHSCREEN_DODO_URL for a stand-in); off without them. A test key
    /// (dodo_test_) talks to Dodo's test mode, a live one to live.
    pub fn from_env() -> Option<Billing> {
        let var = |n: &str| std::env::var(n).ok().map(|v| v.trim().to_string()).filter(|v| !v.is_empty());
        let mut b = Billing::new(&var("MORPHSCREEN_DODO_API_KEY")?, &var("MORPHSCREEN_DODO_WEBHOOK_SECRET")?);
        if let Some(u) = var("MORPHSCREEN_DODO_URL") {
            b.base = u.trim_end_matches('/').to_string();
        }
        Some(b)
    }

    pub fn new(key: &str, webhook_secret: &str) -> Billing {
        let secret = webhook_secret.strip_prefix("whsec_").unwrap_or(webhook_secret);
        Billing {
            key: key.into(),
            webhook_key: base64::engine::general_purpose::STANDARD.decode(secret).unwrap_or_else(|_| secret.as_bytes().to_vec()),
            base: if key.starts_with("dodo_live_") { LIVE_HOST } else { TEST_HOST }.into(),
            pace: std::time::Duration::from_millis(150),
            wait: std::time::Duration::from_secs(1),
            http: reqwest::Client::builder().timeout(std::time::Duration::from_secs(20)).build().expect("HTTP client"),
        }
    }

    /// Whether this server sells for real (a live key) or in Dodo's test mode.
    pub fn live(&self) -> bool {
        self.key.starts_with("dodo_live_")
    }

    /// A call to Dodo's API; its answer, or what it said was wrong.
    async fn call(&self, method: reqwest::Method, path: &str, body: Option<Value>) -> Result<Value, String> {
        let mut r = self.http.request(method, format!("{}{path}", self.base)).bearer_auth(&self.key);
        if let Some(b) = body {
            r = r.json(&b);
        }
        let res = r.send().await.map_err(|e| format!("Dodo can't be reached: {e}"))?;
        let status = res.status();
        let text = res.text().await.unwrap_or_default();
        let v: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
        if status.is_success() {
            Ok(v)
        } else {
            Err(v["message"].as_str().map(str::to_string).unwrap_or_else(|| format!("Dodo turned the request down ({status})")))
        }
    }

    /// Whether a webhook is Dodo's (Standard Webhooks): an HMAC-SHA256 of
    /// "id.timestamp.body" with the secret's key, base64, among the header's
    /// "v1," signatures, and sent within five minutes of now.
    pub fn signed(&self, headers: &HeaderMap, body: &[u8], now: f64) -> bool {
        let get = |k: &str| headers.get(k).and_then(|v| v.to_str().ok()).unwrap_or("");
        let (id, ts, sigs) = (get("webhook-id"), get("webhook-timestamp"), get("webhook-signature"));
        let Ok(at) = ts.parse::<f64>() else { return false };
        if id.is_empty() || (now - at).abs() > WEBHOOK_TOLERANCE {
            return false;
        }
        let mut mac = Hmac::<Sha256>::new_from_slice(&self.webhook_key).expect("any key length");
        mac.update(format!("{id}.{ts}.").as_bytes());
        mac.update(body);
        let mine = mac.finalize().into_bytes();
        sigs.split(' ').filter_map(|s| s.strip_prefix("v1,")).any(|s| base64::engine::general_purpose::STANDARD.decode(s).is_ok_and(|given| given.len() == mine.len() && given.iter().zip(mine.iter()).fold(0u8, |d, (a, b)| d | (a ^ b)) == 0))
    }

    /// What a plan costs a cycle in `currency`'s smallest unit, tax included.
    pub fn price(plan: &Plan, yearly: bool, currency: &str) -> Option<i64> {
        let base = match (currency, yearly) {
            ("INR", false) => plan.inr_month as i64 * 100,
            ("INR", true) => plan.inr_year as i64 * 100,
            ("USD", false) => plan.usd_month as i64 * 100,
            ("USD", true) => plan.usd_year as i64 * 100,
            _ => return None,
        };
        (base > 0).then_some(base)
    }

    /// Dodo's product for a plan of ours, made the first time it's sold.
    async fn product(&self, pool: &deadpool_postgres::Pool, plan: &Plan, yearly: bool, currency: &str) -> Result<String, Failure> {
        let amount = Billing::price(plan, yearly, currency).ok_or_else(|| Failure::bad("invalid_input", "plan is build or scale, currency USD or INR"))?;
        let c = pool.get().await.map_err(unavailable)?;
        if let Some(r) = c.query_opt("SELECT id FROM dodo_products WHERE plan = $1 AND yearly = $2 AND currency = $3 AND amount = $4", &[&plan.name, &yearly, &currency, &amount]).await.map_err(db)? {
            return Ok(r.get(0));
        }
        let made = self.call(reqwest::Method::POST, "/products", Some(product_body(plan, yearly, currency, amount))).await.map_err(dodo)?;
        let id = made["product_id"].as_str().ok_or_else(|| dodo("no product id".into()))?.to_string();
        // Two first sales at once may each make one: the one kept first is everyone's.
        let kept = c
            .query_one(
                "INSERT INTO dodo_products (plan, yearly, currency, amount, id) VALUES ($1, $2, $3, $4, $5)
                 ON CONFLICT (plan, yearly, currency, amount) DO UPDATE SET id = dodo_products.id RETURNING id",
                &[&plan.name, &yearly, &currency, &amount, &id],
            )
            .await
            .map_err(db)?;
        Ok(kept.get(0))
    }

    /// Every plan's product in Dodo, made now where it isn't yet: run before
    /// going live, so no customer meets a price Dodo turns down. One line each.
    pub async fn products(&self, pool: &deadpool_postgres::Pool) -> Result<Vec<String>, String> {
        let mut made = Vec::new();
        for p in plans::PLANS.iter().filter(|p| p.usd_month > 0) {
            for yearly in [false, true] {
                for currency in ["USD", "INR"] {
                    let id = self.product(pool, p, yearly, currency).await.map_err(|f| f.message.clone())?;
                    made.push(format!("{} {} {} {}: {id}", p.name, if yearly { "yearly" } else { "monthly" }, currency, Billing::price(p, yearly, currency).unwrap_or(0)));
                }
            }
        }
        Ok(made)
    }

    /// Ends an account's running subscriptions now (a deletion, a suspension,
    /// the admin putting it on free); how many.
    pub async fn cancel_now(&self, pool: &deadpool_postgres::Pool, account: i64) -> Result<usize, String> {
        let c = pool.get().await.map_err(|e| e.to_string())?;
        let live = c.query(&format!("SELECT id FROM subscriptions WHERE account_id = $1 AND status IN {LIVE}"), &[&account]).await.map_err(crate::db::said)?;
        for r in &live {
            let id: String = r.get(0);
            self.call(reqwest::Method::PATCH, &format!("/subscriptions/{id}"), Some(json!({ "status": "cancelled" }))).await?;
            c.execute("UPDATE subscriptions SET status = 'cancelled', ends_at = now(), updated_at = now() WHERE id = $1", &[&id]).await.map_err(crate::db::said)?;
        }
        c.execute("DELETE FROM checkouts WHERE account_id = $1", &[&account]).await.map_err(crate::db::said)?;
        Ok(live.len())
    }

    /// Puts an account's subscription on another plan at once, as the admin
    /// does, with no charge for the difference; its id, or None when it has none.
    pub async fn change_now(&self, pool: &deadpool_postgres::Pool, account: i64, plan: &Plan, yearly: bool) -> Result<Option<String>, Failure> {
        let c = pool.get().await.map_err(unavailable)?;
        let Some(cur) = current(&c, account).await? else { return Ok(None) };
        drop(c);
        let product = self.product(pool, plan, yearly, &cur.currency).await?;
        let body = json!({ "product_id": product, "quantity": 1, "proration_billing_mode": "do_not_bill", "effective_at": "immediately" });
        self.call(reqwest::Method::POST, &format!("/subscriptions/{}/change-plan", cur.id), Some(body)).await.map_err(dodo)?;
        self.refresh(pool, &cur.id).await?;
        Ok(Some(cur.id))
    }

    /// Refunds a payment, all of it or `amount` of it (the admin's).
    pub async fn refund(&self, pool: &deadpool_postgres::Pool, payment: &str, amount: Option<i64>) -> Result<Value, String> {
        if !payment.starts_with("pay_") || !is_id(payment) {
            return Err("not a Dodo payment id".into());
        }
        let mut body = json!({ "payment_id": payment, "reason": "Refunded by MorphScreen" });
        let Some(a) = amount else { return self.call(reqwest::Method::POST, "/refunds", Some(body)).await };
        // A part is refunded against the payment's line item: the product it paid
        // for, which a subscription's payment doesn't name. Tried in turn: its cart,
        // its subscription's product now, then each of ours in its currency (a
        // payment made before a change of plan was for another).
        let p = self.call(reqwest::Method::GET, &format!("/payments/{payment}"), None).await?;
        let mut items: Vec<String> = p["product_cart"].as_array().into_iter().flatten().filter_map(|i| i["product_id"].as_str().map(str::to_string)).collect();
        if let Some(sub) = p["subscription_id"].as_str().filter(|s| is_id(s)) {
            if let Some(now) = self.call(reqwest::Method::GET, &format!("/subscriptions/{sub}"), None).await?["product_id"].as_str() {
                items.push(now.to_string());
            }
        }
        let c = pool.get().await.map_err(|e| e.to_string())?;
        for r in c.query("SELECT id FROM dodo_products WHERE currency = $1", &[&p["currency"].as_str().unwrap_or("")]).await.map_err(crate::db::said)? {
            items.push(r.get(0));
        }
        let mut tried = std::collections::HashSet::new();
        let mut last = "the payment names no product to refund against".to_string();
        for item in items.into_iter().filter(|i| tried.insert(i.clone())) {
            body["items"] = json!([{ "item_id": item, "amount": a, "tax_inclusive": true }]);
            match self.call(reqwest::Method::POST, "/refunds", Some(body.clone())).await {
                Err(e) if e.contains("not found in payment") => last = e,
                done => return done,
            }
        }
        Err(last)
    }

    /// The subscription a checkout's payment made, as Dodo has it now; None
    /// until the checkout is paid.
    async fn paid_in(&self, checkout: &str) -> Result<Option<Value>, String> {
        let k = self.call(reqwest::Method::GET, &format!("/checkouts/{checkout}"), None).await?;
        let Some(payment) = k["payment_id"].as_str().filter(|p| k["payment_status"] == json!("succeeded") && is_id(p)) else { return Ok(None) };
        let p = self.call(reqwest::Method::GET, &format!("/payments/{payment}"), None).await?;
        let Some(sub) = p["subscription_id"].as_str().filter(|s| is_id(s)) else { return Ok(None) };
        self.call(reqwest::Method::GET, &format!("/subscriptions/{sub}"), None).await.map(Some)
    }

    /// Asks Dodo where a subscription stands and applies it, now.
    async fn refresh(&self, pool: &deadpool_postgres::Pool, id: &str) -> Result<Option<Applied>, Failure> {
        let s = self.call(reqwest::Method::GET, &format!("/subscriptions/{id}"), None).await.map_err(dodo)?;
        let mut c = pool.get().await.map_err(unavailable)?;
        let t = c.transaction().await.map_err(db)?;
        let a = self.apply(&t, &s, None).await?;
        t.commit().await.map_err(db)?;
        Ok(a)
    }

    /// Our row for a subscription of Dodo's, made the first time we hear of it
    /// (from checkout's return, or its first webhook): the account is in its
    /// metadata, the plan in its product. False when it isn't ours.
    async fn adopt(&self, t: &deadpool_postgres::Transaction<'_>, s: &Value) -> Result<bool, Failure> {
        let id = s["subscription_id"].as_str().unwrap_or("");
        if t.query_opt("SELECT 1 FROM subscriptions WHERE id = $1", &[&id]).await.map_err(db)?.is_some() {
            return Ok(true);
        }
        let Some(account) = s["metadata"]["account"].as_str().and_then(|a| a.parse::<i64>().ok()) else { return Ok(false) };
        let Some(p) = t.query_opt("SELECT plan, yearly, currency, amount FROM dodo_products WHERE id = $1", &[&s["product_id"].as_str().unwrap_or("")]).await.map_err(db)? else {
            return Ok(false);
        };
        if t.query_opt("SELECT 1 FROM accounts WHERE id = $1", &[&account]).await.map_err(db)?.is_none() {
            return Ok(false);
        }
        let (plan, yearly, currency, amount): (String, bool, String, i64) = (p.get(0), p.get(1), p.get(2), p.get(3));
        t.execute(
            "INSERT INTO subscriptions (id, account_id, plan, yearly, currency, status, price, customer_id) VALUES ($1, $2, $3, $4, $5, 'pending', $6, $7) ON CONFLICT (id) DO NOTHING",
            &[&id, &account, &plan, &yearly, &currency, &amount, &s["customer"]["customer_id"].as_str()],
        )
        .await
        .map_err(db)?;
        // Its checkouts are done.
        t.execute("DELETE FROM checkouts WHERE account_id = $1", &[&account]).await.map_err(db)?;
        Ok(true)
    }

    /// Moves our row and the account's plan to Dodo's view of a subscription
    /// (`s`) as of `at`: a webhook's time in seconds, or None for what Dodo
    /// says now, which already holds every event before it. None when it isn't ours.
    pub async fn apply(&self, t: &deadpool_postgres::Transaction<'_>, s: &Value, at: Option<f64>) -> Result<Option<Applied>, Failure> {
        if !self.adopt(t, s).await? {
            return Ok(None);
        }
        let id = s["subscription_id"].as_str().unwrap_or("");
        let row = t
            .query_one(
                "SELECT s.account_id, coalesce(a.email, ''), extract(epoch FROM s.event_at)::float8 FROM subscriptions s LEFT JOIN accounts a ON a.id = s.account_id WHERE s.id = $1 FOR UPDATE OF s",
                &[&id],
            )
            .await
            .map_err(db)?;
        let (account, email, seen): (i64, String, Option<f64>) = (row.get(0), row.get(1), row.get(2));
        let mut out = Applied { account, email, ..Applied::default() };
        // A word older than one already applied changes nothing: Dodo doesn't promise order.
        if at.is_some_and(|at| seen.is_some_and(|seen| at < seen)) {
            out.stale = true;
            return Ok(Some(out));
        }
        let status = s["status"].as_str().unwrap_or("pending").to_string();
        let next_billing = s["next_billing_date"].as_str();
        // Running to the end of what's paid, or ended already.
        let ends: Option<&str> = match status.as_str() {
            "cancelled" | "expired" | "failed" => Some(s["cancelled_at"].as_str().unwrap_or("now")),
            _ if s["cancel_at_next_billing_date"] == json!(true) => next_billing,
            _ => None,
        };
        t.execute(
            "UPDATE subscriptions SET status = $2, current_end = coalesce($3::text::timestamptz, current_end),
                 ends_at = CASE WHEN $4::text IS NULL THEN NULL WHEN $4 = 'now' THEN coalesce(ends_at, now()) ELSE $4::text::timestamptz END,
                 customer_id = coalesce($5, customer_id), event_at = greatest(event_at, to_timestamp($6)), updated_at = now() WHERE id = $1",
            &[&id, &status, &next_billing, &ends, &s["customer"]["customer_id"].as_str(), &at.unwrap_or_else(now)],
        )
        .await
        .map_err(db)?;
        // The plan Dodo charges for, and one set to come at the next billing date.
        if let Some((plan, yearly, price)) = product_plan(t, s["product_id"].as_str().unwrap_or("")).await? {
            t.execute("UPDATE subscriptions SET plan = $2, yearly = $3, price = $4 WHERE id = $1", &[&id, &plan, &yearly, &price]).await.map_err(db)?;
        }
        let scheduled = &s["scheduled_change"];
        match product_plan(t, scheduled["product_id"].as_str().unwrap_or("")).await? {
            Some((plan, yearly, _)) => {
                t.execute("UPDATE subscriptions SET next_plan = $2, next_yearly = $3, next_at = $4::text::timestamptz WHERE id = $1", &[&id, &plan, &yearly, &scheduled["effective_at"].as_str()]).await.map_err(db)?;
            }
            None => {
                t.execute("UPDATE subscriptions SET next_plan = NULL, next_yearly = NULL, next_at = NULL WHERE id = $1", &[&id]).await.map_err(db)?;
            }
        }
        out.ended = settle(t, account).await?;
        // Another paying at the same time: two checkouts both paid.
        if status == "active" {
            out.duplicate = t
                .query_opt("SELECT id FROM subscriptions WHERE account_id = $1 AND id <> $2 AND status IN ('active', 'past_due') AND ends_at IS NULL LIMIT 1", &[&account, &id])
                .await
                .map_err(db)?
                .map(|r| r.get(0));
        }
        Ok(Some(out))
    }

    /// What's left after `apply`'s transaction: an alert when two pay at once.
    async fn follow_up(&self, mailer: Option<&crate::mail::Mailer>, pool: &deadpool_postgres::Pool, a: &Applied, kept: &str) {
        let Some(other) = &a.duplicate else { return };
        eprintln!("billing: account {} has two subscriptions charging: {kept} and {other}", a.account);
        if let Ok(c) = pool.get().await {
            let _ = track(&c, Event::SubscriptionDuplicated, About { account: Some(a.account), ..About::default() }, json!({ "kept": kept, "other": other })).await;
        }
        if let Some(m) = mailer {
            let text = format!("Account {} ({}) has two Dodo subscriptions charging it: {kept} and {other}. Refund and cancel one from the admin.\n", a.account, a.email);
            if let Err(e) = m.to_us("MorphScreen: an account pays twice", text).await {
                eprintln!("billing: the duplicate's alert: {e}");
            }
        }
    }
}

/// The plan, cycle and price a Dodo product of ours sells.
async fn product_plan(t: &deadpool_postgres::Transaction<'_>, product: &str) -> Result<Option<(String, bool, i64)>, Failure> {
    Ok(t.query_opt("SELECT plan, yearly, amount FROM dodo_products WHERE id = $1", &[&product]).await.map_err(db)?.map(|r| (r.get(0), r.get(1), r.get(2))))
}

fn unavailable(e: impl std::fmt::Display) -> Failure {
    Failure::new(StatusCode::SERVICE_UNAVAILABLE, "accounts_unavailable", format!("accounts can't be reached just now ({e})"))
}

fn db(e: tokio_postgres::Error) -> Failure {
    unavailable(crate::db::said(e))
}

fn dodo(e: String) -> Failure {
    Failure::new(StatusCode::BAD_GATEWAY, "billing_unavailable", format!("Dodo Payments: {e}"))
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

fn now() -> f64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0)
}

/// One of Dodo's ids, safe in a path: letters, digits and underscores.
fn is_id(v: &str) -> bool {
    !v.is_empty() && v.len() <= 60 && v.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
}

fn title(name: &str) -> String {
    format!("{}{}", name[..1].to_uppercase(), &name[1..])
}

/// The plan a request names, and whether yearly.
fn chosen(o: &Map<String, Value>) -> Result<(&'static Plan, bool), Failure> {
    let plan = o.get("plan").and_then(Value::as_str).and_then(plans::plan).filter(|p| p.usd_month > 0).ok_or_else(|| Failure::bad("invalid_input", "plan is build or scale"))?;
    Ok((plan, o.get("yearly").and_then(Value::as_bool).unwrap_or(false)))
}

/// A plan of ours as a Dodo product: a recurring price with its tax in it,
/// sold as software.
fn product_body(plan: &Plan, yearly: bool, currency: &str, amount: i64) -> Value {
    json!({
        "name": format!("MorphScreen {}, {}", title(plan.name), if yearly { "yearly" } else { "monthly" }),
        "description": format!("{} calls a month, the model included", crate::mail::count(plan.monthly as i64)),
        "tax_category": "saas",
        "price": {
            "type": "recurring_price", "currency": currency, "price": amount, "discount": 0, "tax_inclusive": true,
            "payment_frequency_count": 1, "payment_frequency_interval": if yearly { "Year" } else { "Month" },
            "subscription_period_count": 10, "subscription_period_interval": "Year", "trial_period_days": 0,
        },
        "metadata": { "plan": plan.name, "yearly": yearly.to_string() },
    })
}

/// The subscription paying for the account now, or about to: the newest running one.
pub async fn current(c: &impl deadpool_postgres::GenericClient, account: i64) -> Result<Option<Sub>, Failure> {
    Ok(c.query_opt(&format!("SELECT {SUB_COLUMNS} FROM subscriptions WHERE account_id = $1 AND status IN {LIVE} ORDER BY created_at DESC LIMIT 1"), &[&account]).await.map_err(db)?.as_ref().map(sub_of))
}

/// Sets the account's plan from the subscription paying now: its plan while
/// paid (active, or past due inside Dodo's grace period); free when none pays
/// (on hold after the grace, paused, ended) and billing set the plan it had.
/// Whether it went to free.
async fn settle(t: &deadpool_postgres::Transaction<'_>, account: i64) -> Result<bool, Failure> {
    let by: String = t.query_one("SELECT plan_by FROM accounts WHERE id = $1 FOR UPDATE", &[&account]).await.map_err(db)?.get(0);
    match current(t, account).await? {
        Some(cur) if matches!(cur.status.as_str(), "active" | "past_due") => {
            accounts::set_plan_tx(t, account, &cur.plan, cur.yearly, "billing", "billing").await.map_err(unavailable)?;
            Ok(false)
        }
        // Its first payment on its way: the plan waits for it.
        Some(cur) if cur.status == "pending" => Ok(false),
        _ if by == "billing" => accounts::set_plan_tx(t, account, "free", false, "billing", "signup").await.map_err(unavailable),
        _ => Ok(false),
    }
}

fn sub_json(s: &Sub) -> Value {
    let iso = |t: Option<f64>| t.and_then(chrono_iso);
    json!({
        "id": s.id, "plan": s.plan, "yearly": s.yearly, "currency": s.currency, "status": s.status,
        "current_end": iso(s.current_end), "ends_at": iso(s.ends_at),
        "next": s.next_plan.as_ref().map(|p| json!({ "plan": p, "yearly": s.next_yearly.unwrap_or(s.yearly), "starts_at": iso(s.next_at) })),
    })
}

/// Seconds since 1970 as "2026-11-27T00:00:00Z".
fn chrono_iso(t: f64) -> Option<String> {
    let secs = t as i64;
    let days = secs.div_euclid(86_400);
    let rem = secs.rem_euclid(86_400);
    // Civil from days (Howard Hinnant's algorithm).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    Some(format!("{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z", rem / 3600, rem % 3600 / 60, rem % 60))
}

/// The prices, every plan sold, in both currencies, tax included.
pub fn prices() -> Vec<Value> {
    plans::PLANS
        .iter()
        .filter(|p| p.usd_month > 0)
        .map(|p| {
            json!({
                "plan": p.name, "calls": p.monthly,
                "USD": { "month": Billing::price(p, false, "USD"), "year": Billing::price(p, true, "USD"), "extra": p.extra },
                "INR": { "month": Billing::price(p, false, "INR"), "year": Billing::price(p, true, "INR"), "extra": p.inr_extra },
            })
        })
        .collect()
}

/// GET /v1/billing: the account's plan, the subscription paying now (or the
/// newest, when none does) with any change set to come, and the prices.
pub async fn status(State(api): State<Arc<Api>>, headers: HeaderMap) -> Result<Response, Failure> {
    let (account, _) = crate::signup::session_account(&api, &headers).await?;
    let (b, pool) = parts(&api)?;
    let c = pool.get().await.map_err(unavailable)?;
    let a = c.query_one("SELECT plan, yearly, plan_by FROM accounts WHERE id = $1", &[&account]).await.map_err(db)?;
    let sub = match current(&c, account).await? {
        Some(s) => Some(s),
        None => c.query_opt(&format!("SELECT {SUB_COLUMNS} FROM subscriptions WHERE account_id = $1 ORDER BY created_at DESC LIMIT 1"), &[&account]).await.map_err(db)?.as_ref().map(sub_of),
    };
    let portal = c.query_opt("SELECT 1 FROM subscriptions WHERE account_id = $1 AND customer_id IS NOT NULL", &[&account]).await.map_err(db)?.is_some();
    Ok(Json(json!({
        "plan": a.get::<_, String>(0), "yearly": a.get::<_, bool>(1), "given": a.get::<_, String>(2) == "admin",
        "subscription": sub.as_ref().map(sub_json), "prices": prices(), "tax_included": true, "portal": portal, "test_mode": !b.live(),
    }))
    .into_response())
}

/// POST /v1/billing/subscribe: Dodo's checkout page for a plan. One at a time:
/// the account's row is held while it's made, and an unpaid checkout for the
/// same plan from the last day is handed back rather than doubled.
pub async fn subscribe(State(api): State<Arc<Api>>, headers: HeaderMap, body: Bytes) -> Result<Response, Failure> {
    let (account, email) = crate::signup::session_account(&api, &headers).await?;
    let (b, pool) = parts(&api)?;
    let o = object(&body)?;
    let (plan, yearly) = chosen(&o)?;
    let currency = match o.get("currency").and_then(Value::as_str).unwrap_or("USD") {
        c @ ("INR" | "USD") => c,
        _ => return Err(Failure::bad("invalid_input", "currency is USD or INR")),
    };
    let product = b.product(pool, plan, yearly, currency).await?;
    let mut c = pool.get().await.map_err(unavailable)?;
    // The account's row held until the checkout is recorded: two clicks at once make one.
    let t = c.transaction().await.map_err(db)?;
    t.query_one("SELECT 1 FROM accounts WHERE id = $1 FOR UPDATE", &[&account]).await.map_err(db)?;
    if current(&t, account).await?.is_some_and(|s| s.status != "pending") {
        return Err(Failure::new(StatusCode::CONFLICT, "already_subscribed", "this account already pays for a plan: change it instead"));
    }
    let open = t
        .query_opt(
            "SELECT url FROM checkouts WHERE account_id = $1 AND plan = $2 AND yearly = $3 AND currency = $4 AND created_at > now() - make_interval(hours => $5::int) ORDER BY created_at DESC LIMIT 1",
            &[&account, &plan.name, &yearly, &currency, &(CHECKOUT_HOURS as i32)],
        )
        .await
        .map_err(db)?;
    if let Some(r) = open {
        return Ok(Json(json!({ "url": r.get::<_, String>(0) })).into_response());
    }
    // A returning customer pays as the customer Dodo knows; a new one by email,
    // their name left for them to give (Dodo fixes a name sent here on the invoice).
    let known: Option<String> = t.query_opt("SELECT customer_id FROM subscriptions WHERE account_id = $1 AND customer_id IS NOT NULL ORDER BY created_at DESC LIMIT 1", &[&account]).await.map_err(db)?.map(|r| r.get(0));
    let customer = match known {
        Some(id) => json!({ "customer_id": id }),
        None => json!({ "email": email }),
    };
    let made = b
        .call(
            reqwest::Method::POST,
            "/checkouts",
            Some(json!({
                "product_cart": [{ "product_id": product, "quantity": 1 }],
                "customer": customer,
                "return_url": format!("{}/billing", api.signup.app_url),
                "metadata": { "account": account.to_string(), "plan": plan.name, "yearly": yearly.to_string() },
                // The currency picked, whatever country the card is from: with
                // adaptive pricing on, Dodo would otherwise convert the dollar price
                // to the payer's own currency. In the dashboard's dark; no phone
                // number or discount code asked for.
                "billing_currency": currency,
                "feature_flags": { "allow_currency_selection": false, "allow_discount_code": false, "allow_phone_number_collection": false },
                "customization": { "theme": "dark" },
            })),
        )
        .await
        .map_err(dodo)?;
    let (id, url) = (made["session_id"].as_str().unwrap_or(""), made["checkout_url"].as_str().unwrap_or(""));
    if id.is_empty() || url.is_empty() {
        return Err(dodo("no checkout page".into()));
    }
    t.execute("INSERT INTO checkouts (id, account_id, plan, yearly, currency, url) VALUES ($1, $2, $3, $4, $5, $6) ON CONFLICT DO NOTHING", &[&id, &account, &plan.name, &yearly, &currency, &url]).await.map_err(db)?;
    t.commit().await.map_err(db)?;
    Ok(Json(json!({ "url": url })).into_response())
}

/// POST /v1/billing/confirm: back from checkout with the subscription Dodo
/// made, or, from the checkout over the dashboard, with nothing: then the
/// account's own checkouts, newest first, are looked up with Dodo. Dodo is
/// asked where the subscription stands and, when it's this account's, that's
/// applied, so the plan starts now rather than with the webhook (which still
/// comes, and changes nothing twice).
pub async fn confirm(State(api): State<Arc<Api>>, headers: HeaderMap, body: Bytes) -> Result<Response, Failure> {
    let (account, _) = crate::signup::session_account(&api, &headers).await?;
    let (b, pool) = parts(&api)?;
    let o = object(&body)?;
    let s = match o.get("subscription") {
        Some(v) => {
            let id = v.as_str().filter(|v| v.starts_with("sub_") && is_id(v)).ok_or_else(|| Failure::bad("invalid_input", "subscription is the id checkout came back with"))?;
            b.call(reqwest::Method::GET, &format!("/subscriptions/{id}"), None).await.map_err(dodo)?
        }
        None => {
            let c = pool.get().await.map_err(unavailable)?;
            let open: Vec<String> = c.query("SELECT id FROM checkouts WHERE account_id = $1 ORDER BY created_at DESC", &[&account]).await.map_err(db)?.iter().map(|r| r.get(0)).collect();
            drop(c);
            let mut paid = None;
            for k in open {
                if let Some(s) = b.paid_in(&k).await.map_err(dodo)? {
                    paid = Some(s);
                    break;
                }
            }
            match paid {
                Some(s) => s,
                // Nothing paid in a checkout yet, or taken up already: where the account stands.
                None => {
                    let c = pool.get().await.map_err(unavailable)?;
                    let plan: String = c.query_one("SELECT plan FROM accounts WHERE id = $1", &[&account]).await.map_err(db)?.get(0);
                    let status = current(&c, account).await?.map_or("pending".to_string(), |s| s.status);
                    return Ok(Json(json!({ "status": status, "plan": plan })).into_response());
                }
            }
        }
    };
    if s["metadata"]["account"].as_str() != Some(account.to_string().as_str()) {
        return Err(Failure::new(StatusCode::NOT_FOUND, "not_found", "this account made no subscription with that id"));
    }
    let id = s["subscription_id"].as_str().filter(|v| is_id(v)).ok_or_else(|| dodo("a subscription without its id".into()))?;
    let mut c = pool.get().await.map_err(unavailable)?;
    let t = c.transaction().await.map_err(db)?;
    let applied = b.apply(&t, &s, None).await?.unwrap_or_default();
    let r = t.query_one("SELECT a.plan, s.status FROM accounts a JOIN subscriptions s ON s.account_id = a.id WHERE s.id = $1", &[&id]).await.map_err(db)?;
    t.commit().await.map_err(db)?;
    b.follow_up(api.mailer.as_deref(), pool, &applied, id).await;
    Ok(Json(json!({ "status": r.get::<_, String>(1), "plan": r.get::<_, String>(0) })).into_response())
}

/// POST /v1/billing/change: another plan, on the same subscription. A higher
/// plan at once, the difference for the rest of the period charged now;
/// monthly to yearly at once, a year started less what's left of the month;
/// a lower plan from the next billing date, taken back by choosing the plan
/// it's on. Yearly to monthly isn't offered.
pub async fn change(State(api): State<Arc<Api>>, headers: HeaderMap, body: Bytes) -> Result<Response, Failure> {
    let (account, _) = crate::signup::session_account(&api, &headers).await?;
    let (b, pool) = parts(&api)?;
    let (plan, yearly) = chosen(&object(&body)?)?;
    let c = pool.get().await.map_err(unavailable)?;
    let cur = current(&c, account).await?.filter(|s| matches!(s.status.as_str(), "active" | "past_due")).ok_or_else(|| Failure::new(StatusCode::CONFLICT, "not_subscribed", "this account has no plan to change: subscribe first"))?;
    drop(c);
    if (cur.plan.as_str(), cur.yearly) == (plan.name, yearly) {
        if cur.next_plan.is_none() {
            return Err(Failure::new(StatusCode::CONFLICT, "same_plan", "this account is on that plan already"));
        }
        // Back to the plan it's on: the change set for the next billing date is taken back.
        b.call(reqwest::Method::DELETE, &format!("/subscriptions/{}/change-plan/scheduled", cur.id), None).await.map_err(dodo)?;
        b.refresh(pool, &cur.id).await?;
        let c = pool.get().await.map_err(unavailable)?;
        let now_on = current(&c, account).await?;
        return Ok(Json(json!({ "at": "kept", "plan": plan.name, "yearly": yearly, "starts_at": null, "subscription": now_on.as_ref().map(sub_json) })).into_response());
    }
    if cur.yearly && !yearly {
        return Err(Failure::new(StatusCode::CONFLICT, "yearly_stays_yearly", "a yearly plan stays yearly: change to another plan by the year"));
    }
    if cur.ends_at.is_some() {
        return Err(Failure::new(StatusCode::CONFLICT, "ending", "this plan is set to end: keep it first, then change it"));
    }
    let from = plans::plan(&cur.plan).ok_or_else(|| dodo("a plan we don't know".into()))?;
    let product = b.product(pool, plan, yearly, &cur.currency).await?;
    let per_month = |p: &Plan, y: bool| Billing::price(p, y, &cur.currency).map_or(0, |a| if y { a / 12 } else { a });
    let higher = plan.monthly > from.monthly;
    let (mode, when) = if !cur.yearly && yearly && plan.monthly >= from.monthly {
        // A year from today, less what's left of the month.
        ("prorated_immediately", "immediately")
    } else if higher && per_month(plan, yearly) > per_month(from, cur.yearly) {
        // The billing date stays; the difference for the time left is charged now.
        ("prorated_immediately_keep_cycle", "immediately")
    } else {
        // From the next billing date at the new plan's full price, nothing now:
        // the only mode Dodo takes for a change on that date.
        ("full_immediately", "next_billing_date")
    };
    let mut body = json!({ "product_id": product, "quantity": 1, "proration_billing_mode": mode, "effective_at": when });
    if when == "immediately" {
        body["on_payment_failure"] = json!("prevent_change");
    }
    b.call(reqwest::Method::POST, &format!("/subscriptions/{}/change-plan", cur.id), Some(body)).await.map_err(dodo)?;
    // A change now waits on its charge: Dodo moves the subscription once that's
    // paid, from a few seconds on (a year's charge took 35 s in test mode).
    // Looked at for a few seconds, so the answer says where it stands.
    let mut moved = when != "immediately";
    for _ in 0..6 {
        if moved {
            break;
        }
        tokio::time::sleep(b.wait).await;
        moved = b.call(reqwest::Method::GET, &format!("/subscriptions/{}", cur.id), None).await.map_err(dodo)?["product_id"] == json!(product);
    }
    let applied = b.refresh(pool, &cur.id).await?;
    if let Some(a) = &applied {
        b.follow_up(api.mailer.as_deref(), pool, a, &cur.id).await;
    }
    let c = pool.get().await.map_err(unavailable)?;
    let now_on = current(&c, account).await?;
    // "charging": the charge isn't through yet; its webhook moves the plan when it is.
    let at = if when != "immediately" { "next_billing_date" } else if moved { "now" } else { "charging" };
    let starts = now_on.as_ref().and_then(|s| s.next_at).and_then(chrono_iso);
    Ok(Json(json!({ "at": at, "plan": plan.name, "yearly": yearly, "starts_at": starts, "subscription": now_on.as_ref().map(sub_json) })).into_response())
}

/// POST /v1/billing/cancel: the plan runs to the end of what's paid, then
/// free; a change set to come goes with it.
pub async fn cancel(State(api): State<Arc<Api>>, headers: HeaderMap) -> Result<Response, Failure> {
    let (account, _) = crate::signup::session_account(&api, &headers).await?;
    let (b, pool) = parts(&api)?;
    let c = pool.get().await.map_err(unavailable)?;
    let cur = current(&c, account).await?.filter(|s| s.status != "pending").ok_or_else(|| Failure::new(StatusCode::CONFLICT, "not_subscribed", "this account has no plan to cancel"))?;
    drop(c);
    if cur.ends_at.is_some() {
        return Err(Failure::new(StatusCode::CONFLICT, "already_cancelled", "this plan is already set to end"));
    }
    if cur.next_plan.is_some() {
        b.call(reqwest::Method::DELETE, &format!("/subscriptions/{}/change-plan/scheduled", cur.id), None).await.map_err(dodo)?;
    }
    b.call(reqwest::Method::PATCH, &format!("/subscriptions/{}", cur.id), Some(json!({ "cancel_at_next_billing_date": true }))).await.map_err(dodo)?;
    b.refresh(pool, &cur.id).await?;
    let c = pool.get().await.map_err(unavailable)?;
    let ends: Option<f64> = c.query_one("SELECT extract(epoch FROM ends_at)::float8 FROM subscriptions WHERE id = $1", &[&cur.id]).await.map_err(db)?.get(0);
    let props = json!({ "plan": cur.plan, "yearly": cur.yearly, "ends": ends.and_then(chrono_iso), "subscription": cur.id });
    track(&c, Event::PlanCancelled, About { account: Some(account), ..About::default() }, props).await.map_err(unavailable)?;
    Ok(Json(json!({ "cancelled": true, "until": ends.and_then(chrono_iso) })).into_response())
}

/// POST /v1/billing/keep: a cancellation taken back; the plan renews as before.
pub async fn keep(State(api): State<Arc<Api>>, headers: HeaderMap) -> Result<Response, Failure> {
    let (account, _) = crate::signup::session_account(&api, &headers).await?;
    let (b, pool) = parts(&api)?;
    let c = pool.get().await.map_err(unavailable)?;
    let cur = current(&c, account).await?.filter(|s| s.ends_at.is_some()).ok_or_else(|| Failure::new(StatusCode::CONFLICT, "not_cancelled", "this account has no plan set to end"))?;
    drop(c);
    b.call(reqwest::Method::PATCH, &format!("/subscriptions/{}", cur.id), Some(json!({ "cancel_at_next_billing_date": false }))).await.map_err(dodo)?;
    b.refresh(pool, &cur.id).await?;
    Ok(Json(json!({ "kept": true, "plan": cur.plan, "yearly": cur.yearly })).into_response())
}

/// POST /v1/billing/portal: Dodo's page for the account's invoices and payment method.
pub async fn portal(State(api): State<Arc<Api>>, headers: HeaderMap) -> Result<Response, Failure> {
    let (account, _) = crate::signup::session_account(&api, &headers).await?;
    let (b, pool) = parts(&api)?;
    let c = pool.get().await.map_err(unavailable)?;
    let customer: String = c
        .query_opt("SELECT customer_id FROM subscriptions WHERE account_id = $1 AND customer_id IS NOT NULL ORDER BY created_at DESC LIMIT 1", &[&account])
        .await
        .map_err(db)?
        .map(|r| r.get(0))
        .ok_or_else(|| Failure::new(StatusCode::CONFLICT, "not_subscribed", "this account has paid for nothing yet"))?;
    let v = b.call(reqwest::Method::POST, &format!("/customers/{customer}/customer-portal/session"), Some(json!({}))).await.map_err(dodo)?;
    let url = v["link"].as_str().ok_or_else(|| dodo("no portal link".into()))?;
    Ok(Json(json!({ "url": url })).into_response())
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

/// A payment of a subscription of ours, recorded once, with the event the
/// tracking plan reads: plan_started for the subscription's first, then
/// plan_renewed; none for a month's extra calls. True when it was new.
async fn record_payment(t: &deadpool_postgres::Transaction<'_>, sub_id: &str, pid: &str, amount: i64, currency: &str, extra: bool) -> Result<bool, Failure> {
    let Some(r) = t.query_opt("SELECT account_id, plan, yearly FROM subscriptions WHERE id = $1", &[&sub_id]).await.map_err(db)? else { return Ok(false) };
    let (account, plan, yearly): (i64, String, bool) = (r.get(0), r.get(1), r.get(2));
    let first = t.query_one("SELECT NOT EXISTS (SELECT 1 FROM payments WHERE subscription_id = $1)", &[&sub_id]).await.map_err(db)?.get::<_, bool>(0);
    if t.execute("INSERT INTO payments (id, account_id, subscription_id, amount, currency) VALUES ($1, $2, $3, $4, $5) ON CONFLICT DO NOTHING", &[&pid, &account, &sub_id, &amount, &currency]).await.map_err(db)? == 0 {
        return Ok(false);
    }
    if !extra {
        let props = json!({ "plan": plan, "yearly": yearly, "amount": amount, "currency": currency, "payment": pid, "subscription": sub_id });
        track(t, if first { Event::PlanStarted } else { Event::PlanRenewed }, About { account: Some(account), ..About::default() }, props).await.map_err(unavailable)?;
    }
    Ok(true)
}

/// POST /v1/billing/dodo: a webhook. Signed, or turned down; once each,
/// however often Dodo sends it. What it says of a subscription's state goes
/// through `apply`; what happened (a payment, a refund, a dispute) is recorded
/// whatever order it came in.
pub async fn webhook(State(api): State<Arc<Api>>, headers: HeaderMap, body: Bytes) -> Result<Response, Failure> {
    let (b, pool) = parts(&api)?;
    if !b.signed(&headers, &body, now()) {
        return Err(Failure::bad("invalid_signature", "the webhook's signature doesn't match, or it's too old"));
    }
    let v: Value = serde_json::from_slice(&body).map_err(|_| Failure::bad("invalid_json", "the webhook is JSON"))?;
    let event = v["type"].as_str().unwrap_or("").to_string();
    let event_id = headers.get("webhook-id").and_then(|v| v.to_str().ok()).unwrap_or("").to_string();
    let data = &v["data"];
    let mut c = pool.get().await.map_err(unavailable)?;
    let t = c.transaction().await.map_err(db)?;
    if t.execute("INSERT INTO billing_events (id, event) VALUES ($1, $2) ON CONFLICT DO NOTHING", &[&event_id, &event]).await.map_err(db)? == 0 {
        return Ok(Json(json!({ "handled": "before" })).into_response());
    }
    let at: f64 = match v["timestamp"].as_str() {
        Some(ts) => t.query_one("SELECT extract(epoch FROM $1::text::timestamptz)::float8", &[&ts]).await.map_err(db)?.get(0),
        None => now(),
    };
    let mut to_mail: Option<(String, &'static str, String)> = None;
    let mut applied: Option<Applied> = None;
    let sub_id = data["subscription_id"].as_str().unwrap_or("").to_string();
    if event.starts_with("subscription.") {
        let Some(a) = b.apply(&t, data, Some(at)).await? else {
            t.commit().await.map_err(db)?;
            eprintln!("billing: {event} for a subscription not ours");
            return Ok(Json(json!({ "handled": "not ours" })).into_response());
        };
        let about = About { account: Some(a.account), ..About::default() };
        let row = t.query_one("SELECT plan, yearly FROM subscriptions WHERE id = $1", &[&sub_id]).await.map_err(db)?;
        let (plan, yearly): (String, bool) = (row.get(0), row.get(1));
        match event.as_str() {
            "subscription.past_due" | "subscription.on_hold" => {
                track(&t, Event::PaymentFailed, about, json!({ "plan": plan, "subscription": sub_id, "as": event })).await.map_err(unavailable)?;
                to_mail = Some(if a.ended {
                    (a.email.clone(), "MorphScreen: your plan has stopped", "Hi,\n\nYour MorphScreen plan's payment couldn't be made, so the account is on the free plan for now. Your keys and everything else are as they were. To pay again, update your payment method from Billing in the dashboard, or reply to this mail.\n\nMorphScreen\n".into())
                } else {
                    (a.email.clone(), "MorphScreen: your payment didn't go through", "Hi,\n\nYour MorphScreen plan's payment didn't go through. It'll be tried again over the next few days, and your plan goes on meanwhile. To pay another way, update your payment method from Billing in the dashboard, or reply to this mail.\n\nMorphScreen\n".into())
                });
            }
            "subscription.cancelled" | "subscription.expired" => {
                // Said when it was asked for; said here when Dodo ended it without our asking.
                let said: bool = t.query_one("SELECT EXISTS (SELECT 1 FROM events WHERE name = 'plan_cancelled' AND props->>'subscription' = $1)", &[&sub_id]).await.map_err(db)?.get(0);
                if !said {
                    track(&t, Event::PlanCancelled, about, json!({ "plan": plan, "yearly": yearly, "subscription": sub_id, "as": event })).await.map_err(unavailable)?;
                }
                if a.ended {
                    to_mail = Some((a.email.clone(), "MorphScreen: your plan has ended", "Hi,\n\nYour MorphScreen plan has ended and the account is on the free plan now. Your keys and everything else are as they were.\n\nMorphScreen\n".into()));
                }
            }
            _ => {}
        }
        applied = Some(a);
    } else if event == "payment.succeeded" && !sub_id.is_empty() {
        let (pid, amount, currency) = (data["payment_id"].as_str().unwrap_or(""), data["total_amount"].as_i64().unwrap_or(0), data["currency"].as_str().unwrap_or(""));
        let mut known = t.query_opt("SELECT account_id, plan, yearly FROM subscriptions WHERE id = $1", &[&sub_id]).await.map_err(db)?;
        // Dodo sends a first payment's webhook with its subscription's, and it
        // can be handled first (2026-10-28, test mode: the payment was lost).
        // The subscription is asked for and taken up here; if Dodo can't say,
        // the webhook fails, nothing is kept, and Dodo sends it again.
        if known.is_none() && sub_id.starts_with("sub_") && is_id(&sub_id) {
            let s = b.call(reqwest::Method::GET, &format!("/subscriptions/{sub_id}"), None).await.map_err(dodo)?;
            if let Some(a) = b.apply(&t, &s, None).await? {
                applied = Some(a);
                known = t.query_opt("SELECT account_id, plan, yearly FROM subscriptions WHERE id = $1", &[&sub_id]).await.map_err(db)?;
            }
        }
        if known.is_some() {
            record_payment(&t, &sub_id, pid, amount, currency, data["metadata"]["kind"].as_str() == Some("extra")).await?;
        }
    } else if event.starts_with("refund.") && data["status"].as_str() == Some("succeeded") {
        let payment = data["payment_id"].as_str().unwrap_or("");
        if let Some(account) = t.query_opt("UPDATE payments SET refunded = refunded + $2 WHERE id = $1 RETURNING account_id", &[&payment, &data["amount"].as_i64().unwrap_or(0)]).await.map_err(db)?.map(|r| r.get::<_, i64>(0)) {
            let props = json!({ "refund": data["refund_id"], "payment": payment, "amount": data["amount"], "currency": data["currency"] });
            track(&t, Event::Refunded, About { account: Some(account), ..About::default() }, props).await.map_err(unavailable)?;
        }
    } else if event.starts_with("dispute.") {
        if let Some(m) = api.mailer.clone() {
            let text = format!("Dodo says {event} on payment {}: {} {}. See it in Dodo's dashboard.\n", data["payment_id"].as_str().unwrap_or("?"), data["amount"], data["currency"].as_str().unwrap_or(""));
            tokio::spawn(async move {
                let _ = m.to_us("MorphScreen: a payment is disputed", text).await;
            });
        }
    }
    t.commit().await.map_err(db)?;
    if let Some(a) = &applied {
        b.follow_up(api.mailer.as_deref(), pool, a, &sub_id).await;
    }
    if let Some((to, subject, text)) = to_mail {
        mail(&api, to, subject, text);
    }
    Ok(Json(json!({ "handled": event })).into_response())
}

/// Asks Dodo where every running subscription stands and applies it, so a
/// webhook that never came (a deploy, an outage, an event not turned on)
/// can't leave a plan paid or ended wrongly; a checkout paid without word
/// (the customer never came back) is found the same way, and checkouts a
/// day old go. How many changed.
pub async fn in_step(b: &Billing, mailer: Option<&crate::mail::Mailer>, pool: &deadpool_postgres::Pool) -> Result<usize, String> {
    let c = pool.get().await.map_err(|e| e.to_string())?;
    c.execute("DELETE FROM checkouts WHERE created_at < now() - make_interval(hours => $1::int)", &[&(CHECKOUT_HOURS as i32)]).await.map_err(crate::db::said)?;
    let open: Vec<String> = c.query("SELECT id FROM checkouts", &[]).await.map_err(crate::db::said)?.iter().map(|r| r.get(0)).collect();
    drop(c);
    let mut changed = 0;
    for id in open {
        tokio::time::sleep(b.pace).await;
        let s = match b.paid_in(&id).await {
            Ok(Some(s)) => s,
            Ok(None) => continue,
            Err(e) => {
                eprintln!("billing: checkout {id} can't be looked at: {e}");
                continue;
            }
        };
        let sub = s["subscription_id"].as_str().unwrap_or("").to_string();
        let mut c = pool.get().await.map_err(|e| e.to_string())?;
        let t = c.transaction().await.map_err(crate::db::said)?;
        let applied = b.apply(&t, &s, None).await.map_err(|f| f.message.clone())?;
        t.commit().await.map_err(crate::db::said)?;
        if let Some(a) = applied {
            changed += 1;
            eprintln!("billing: {sub}, paid in checkout {id} without word, taken up");
            b.follow_up(mailer, pool, &a, &sub).await;
        }
    }
    let c = pool.get().await.map_err(|e| e.to_string())?;
    let rows = c.query(&format!("SELECT id, status FROM subscriptions WHERE status IN {LIVE}"), &[]).await.map_err(crate::db::said)?;
    drop(c);
    for r in rows {
        let (id, was): (String, String) = (r.get(0), r.get(1));
        tokio::time::sleep(b.pace).await;
        let s = match b.call(reqwest::Method::GET, &format!("/subscriptions/{id}"), None).await {
            Ok(s) => s,
            Err(e) => {
                eprintln!("billing: {id} can't be looked at: {e}");
                continue;
            }
        };
        let mut c = pool.get().await.map_err(|e| e.to_string())?;
        let t = c.transaction().await.map_err(crate::db::said)?;
        let applied = b.apply(&t, &s, None).await.map_err(|f| f.message.clone())?;
        t.commit().await.map_err(crate::db::said)?;
        if s["status"].as_str() != Some(was.as_str()) {
            changed += 1;
            eprintln!("billing: {id} was {was} here, {} at Dodo: put in step", s["status"]);
        }
        if let Some(a) = applied {
            b.follow_up(mailer, pool, &a, &id).await;
        }
        // Its payments a webhook never brought (a deploy, an outage, a bug):
        // Dodo's list, oldest first, any we haven't got recorded as the webhook would.
        if !is_id(&id) {
            continue;
        }
        tokio::time::sleep(b.pace).await;
        let list = match b.call(reqwest::Method::GET, &format!("/payments?subscription_id={id}&page_size=100"), None).await {
            Ok(l) => l,
            Err(e) => {
                eprintln!("billing: {id}'s payments can't be listed: {e}");
                continue;
            }
        };
        let mut paid: Vec<&Value> = list["items"].as_array().into_iter().flatten().filter(|p| p["status"] == json!("succeeded") && p["payment_id"].as_str().is_some_and(is_id)).collect();
        paid.sort_by(|x, y| x["created_at"].as_str().cmp(&y["created_at"].as_str()));
        let mut c = pool.get().await.map_err(|e| e.to_string())?;
        let t = c.transaction().await.map_err(crate::db::said)?;
        for p in paid {
            let pid = p["payment_id"].as_str().unwrap_or("");
            let extra = p["metadata"]["kind"].as_str() == Some("extra");
            if record_payment(&t, &id, pid, p["total_amount"].as_i64().unwrap_or(0), p["currency"].as_str().unwrap_or(""), extra).await.map_err(|f| f.message.clone())? {
                changed += 1;
                eprintln!("billing: payment {pid} of {id} came without its webhook: recorded");
            }
        }
        t.commit().await.map_err(crate::db::said)?;
    }
    Ok(changed)
}

/// Charges last month's extra calls, each at the price of the plan it was made
/// on, once, on the account's subscription; a total under the least is carried
/// to the next month. A month's row is made before Dodo is asked, so two runs
/// at once, or a run after a crash part way, never charge it twice. How many charges.
pub async fn bill_extra(b: &Billing, pool: &deadpool_postgres::Pool) -> Result<usize, String> {
    let c = pool.get().await.map_err(|e| e.to_string())?;
    let month: String = c.query_one("SELECT (date_trunc('month', now() AT TIME ZONE 'utc') - interval '1 month')::date::text", &[]).await.map_err(crate::db::said)?.get(0);
    let rows = c
        .query(
            "SELECT e.account_id, sum(e.calls)::bigint, json_agg(json_build_object('plan', e.plan, 'calls', e.calls))
             FROM extra_calls e
             WHERE e.month = $1::text::date
               AND NOT EXISTS (SELECT 1 FROM extra_billed x WHERE x.account_id = e.account_id AND x.month = e.month AND x.state <> 'failed')
             GROUP BY e.account_id",
            &[&month],
        )
        .await
        .map_err(crate::db::said)?;
    let stuck: i64 = c.query_one("SELECT count(*) FROM extra_billed WHERE state = 'billing'", &[]).await.map_err(crate::db::said)?.get(0);
    if stuck > 0 {
        eprintln!("billing: {stuck} months of extra calls stopped part way to Dodo: check them by hand (extra_billed.state = 'billing')");
    }
    drop(c);
    let mut made = 0;
    for r in rows {
        let (account, calls, per_plan): (i64, i64, Value) = (r.get(0), r.get(1), r.get(2));
        let mut c = pool.get().await.map_err(|e| e.to_string())?;
        let t = c.transaction().await.map_err(crate::db::said)?;
        let sub = current(&t, account).await.map_err(|f| f.message.clone())?.filter(|s| matches!(s.status.as_str(), "active" | "past_due"));
        let currency = sub.as_ref().map_or("USD".to_string(), |s| s.currency.clone());
        // A call's price in the smallest unit, to the thousandth: ₹0.20 is 20 paise, $0.002 is 0.2 cents.
        let mut amount = 0i64;
        for p in per_plan.as_array().into_iter().flatten() {
            let Some(plan) = p["plan"].as_str().and_then(plans::plan) else { continue };
            let per_thousand = match currency.as_str() {
                "INR" => plan.inr_extra.map_or(0, |e| (e * 100_000.0).round() as i64),
                _ => plan.extra.map_or(0, |e| (e * 100_000.0).round() as i64),
            };
            amount += p["calls"].as_i64().unwrap_or(0) * per_thousand / 1000;
        }
        let carried: i64 = t.query_one("SELECT coalesce(sum(carried), 0)::bigint FROM extra_billed WHERE account_id = $1 AND state = 'carried'", &[&account]).await.map_err(crate::db::said)?.get(0);
        let due = amount + carried;
        let state = match (&sub, due >= LEAST) {
            (None, _) => "unbilled",
            (Some(_), false) => "carried",
            (Some(_), true) => "billing",
        };
        // The month's row first: whoever makes it charges it.
        let mine = t
            .execute(
                "INSERT INTO extra_billed (account_id, month, calls, amount, currency, carried, state) VALUES ($1, $2::text::date, $3, $4, $5, $6, $7)
                 ON CONFLICT (account_id, month) DO UPDATE SET calls = $3, amount = $4, currency = $5, carried = $6, state = $7 WHERE extra_billed.state = 'failed'",
                &[&account, &month, &calls, &amount, &currency, &if state == "carried" { due } else { 0i64 }, &state],
            )
            .await
            .map_err(crate::db::said)?;
        if mine == 0 {
            continue;
        }
        if state == "carried" {
            // Carried on in this month's row: earlier ones hold nothing more.
            t.execute("UPDATE extra_billed SET carried = 0, state = 'carried_on' WHERE account_id = $1 AND state = 'carried' AND month <> $2::text::date", &[&account, &month]).await.map_err(crate::db::said)?;
        }
        t.commit().await.map_err(crate::db::said)?;
        let Some(sub) = sub.filter(|_| state == "billing") else { continue };
        let body = json!({
            "product_price": due, "product_currency": currency,
            "product_description": format!("{} calls past the plan in {}", crate::mail::count(calls), month),
            "metadata": { "kind": "extra", "month": month, "account": account.to_string() },
        });
        let v = b.call(reqwest::Method::POST, &format!("/subscriptions/{}/charge", sub.id), Some(body)).await;
        let c = pool.get().await.map_err(|e| e.to_string())?;
        match v {
            Ok(v) => {
                c.execute("UPDATE extra_billed SET state = 'billed', addon = $3 WHERE account_id = $1 AND month = $2::text::date", &[&account, &month, &v["payment_id"].as_str()]).await.map_err(crate::db::said)?;
                c.execute("UPDATE extra_billed SET carried = 0, state = 'carried_on' WHERE account_id = $1 AND state = 'carried'", &[&account]).await.map_err(crate::db::said)?;
                made += 1;
            }
            Err(e) => {
                eprintln!("billing: extra calls for account {account}: {e}");
                c.execute("UPDATE extra_billed SET state = 'failed' WHERE account_id = $1 AND month = $2::text::date", &[&account, &month]).await.map_err(crate::db::said)?;
            }
        }
    }
    Ok(made)
}

/// Each hour, for as long as the server runs: every running subscription put
/// in step with Dodo, then last month's extra calls charged.
pub fn keep_billing(b: Arc<Billing>, mailer: Option<Arc<crate::mail::Mailer>>, pool: deadpool_postgres::Pool) {
    tokio::spawn(async move {
        loop {
            match in_step(&b, mailer.as_deref(), &pool).await {
                Ok(n) if n > 0 => eprintln!("billing: {n} subscriptions put in step with Dodo"),
                Err(e) => eprintln!("billing: in step: {e}"),
                _ => {}
            }
            match bill_extra(&b, &pool).await {
                Ok(n) if n > 0 => eprintln!("billing: extra calls charged for {n} accounts"),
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

    fn signature(key: &[u8], id: &str, ts: &str, body: &[u8]) -> String {
        let mut mac = Hmac::<Sha256>::new_from_slice(key).unwrap();
        mac.update(format!("{id}.{ts}.").as_bytes());
        mac.update(body);
        format!("v1,{}", base64::engine::general_purpose::STANDARD.encode(mac.finalize().into_bytes()))
    }

    fn headers(id: &str, ts: &str, sig: &str) -> HeaderMap {
        let mut h = HeaderMap::new();
        h.insert("webhook-id", id.parse().unwrap());
        h.insert("webhook-timestamp", ts.parse().unwrap());
        h.insert("webhook-signature", sig.parse().unwrap());
        h
    }

    #[test]
    fn a_webhook_is_dodos_when_its_signature_and_time_say_so() {
        let key = b"a webhook signing key of ours";
        let b = Billing::new("dodo_test_x", &format!("whsec_{}", base64::engine::general_purpose::STANDARD.encode(key)));
        let body = br#"{"type":"subscription.active"}"#;
        let sig = signature(key, "msg_1", "1800000000", body);
        assert!(b.signed(&headers("msg_1", "1800000000", &sig), body, 1_800_000_010.0));
        assert!(b.signed(&headers("msg_1", "1800000000", &format!("v1,AAAA {sig}")), body, 1_800_000_010.0), "one of several signatures");
        assert!(!b.signed(&headers("msg_1", "1800000000", &sig), br#"{"type":"subscription.cancelled"}"#, 1_800_000_010.0), "another body");
        assert!(!b.signed(&headers("msg_2", "1800000000", &sig), body, 1_800_000_010.0), "another id");
        assert!(!b.signed(&headers("msg_1", "1800000000", &sig), body, 1_800_000_400.0), "too old: a replay");
        assert!(!b.signed(&headers("msg_1", "1800000000", "v1,not base64!"), body, 1_800_000_010.0));
        assert!(!b.signed(&headers("msg_1", "1800000000", &sig.replace("v1,", "v2,")), body, 1_800_000_010.0), "another scheme");
    }

    #[test]
    fn prices_in_paise_and_cents_with_tax_included() {
        let build = plans::plan("build").unwrap();
        assert_eq!((Billing::price(build, false, "INR"), Billing::price(build, true, "INR"), Billing::price(build, false, "USD"), Billing::price(build, true, "USD")), (Some(499_900), Some(4_799_000), Some(4_900), Some(47_000)));
        assert_eq!(Billing::price(plans::plan("free").unwrap(), false, "USD"), None, "free isn't sold");
        assert_eq!(Billing::price(build, false, "EUR"), None);
    }

    #[test]
    fn a_product_is_a_recurring_price_with_its_tax_in_it() {
        let p = product_body(plans::plan("build").unwrap(), false, "USD", 4_900);
        assert_eq!((&p["price"]["price"], &p["price"]["tax_inclusive"], &p["price"]["payment_frequency_interval"], &p["tax_category"]), (&json!(4_900), &json!(true), &json!("Month"), &json!("saas")), "{p}");
        assert_eq!(product_body(plans::plan("scale").unwrap(), true, "INR", 47_999_000)["price"]["payment_frequency_interval"], json!("Year"));
    }

    #[test]
    fn a_test_key_talks_to_test_mode_and_a_live_one_to_live() {
        assert_eq!(Billing::new("dodo_test_x", "whsec_AAAA").base, TEST_HOST);
        assert_eq!(Billing::new("dodo_live_x", "whsec_AAAA").base, LIVE_HOST);
        assert!(Billing::new("dodo_live_x", "whsec_AAAA").live() && !Billing::new("dodo_test_x", "whsec_AAAA").live());
    }

    #[test]
    fn times_read_as_utc_dates() {
        assert_eq!(chrono_iso(1_795_737_600.0).as_deref(), Some("2026-11-27T00:00:00Z"));
        assert_eq!(chrono_iso(0.0).as_deref(), Some("1970-01-01T00:00:00Z"));
        assert_eq!(chrono_iso(951_782_400.0).as_deref(), Some("2000-02-29T00:00:00Z"), "a leap day");
    }
}
