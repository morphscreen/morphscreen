//! Billing (roadmap G11) with Razorpay Subscriptions. A customer signed in
//! (the dashboard's session) subscribes to Build or Scale, monthly or yearly,
//! in Razorpay's checkout over the dashboard (its hosted page as a fallback).
//!
//! What an account pays for lives in three places that must agree: the
//! account's plan (what the API enforces), our row for each subscription,
//! and Razorpay's subscription (what's charged). One function, `apply`,
//! moves the first two to Razorpay's view of a subscription, whoever brings
//! it: a webhook, checkout's signed answer, or the hourly look at every
//! running subscription (`keep_in_step`), which catches a webhook that never
//! came. It ignores an event older than one already applied, and it sets the
//! plan from the subscription paying now, so a late word about an old
//! subscription never moves the plan of an account a newer one pays for.
//! A plan the admin gave (accounts.plan_by) is ended only by the admin.
//!
//! A change of plan: an upgrade on a card subscription now, the difference
//! for the rest of the period added to the next invoice; anything else
//! (a downgrade, monthly to yearly or back, a UPI or e-mandate subscription,
//! which Razorpay won't update) from the end of what's paid, as a new
//! subscription authorised now that starts then. A cancellation runs to the
//! end of what's paid and says so; keeping the plan after all is a new
//! subscription from then. Calls past a paid month are billed once, as an
//! add-on on the next invoice, each at the price of the plan it was made on.
//!
//!   GET  /v1/billing              the plan, the subscription paying now, any to come, the prices
//!   POST /v1/billing/subscribe    {plan, yearly, currency}: a subscription to pay in checkout
//!   POST /v1/billing/confirm      {payment, subscription, signature}: checkout's answer, checked
//!   POST /v1/billing/change       {plan, yearly}: now, or from the end of the period
//!   POST /v1/billing/cancel       at the end of the paid period
//!   POST /v1/billing/keep         the plan kept after a cancel, from the end of the period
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
/// A subscription still running, as Razorpay names its states.
const LIVE: &str = "('authenticated', 'active', 'pending')";
/// How long an unpaid checkout is kept for the same plan before a new one replaces it.
const CHECKOUT_HOURS: i64 = 24;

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
    pub starts_at: Option<f64>,
    pub payment_method: Option<String>,
}

const SUB_COLUMNS: &str = "id, plan, yearly, currency, status, extract(epoch FROM current_end)::float8, extract(epoch FROM ends_at)::float8, extract(epoch FROM starts_at)::float8, payment_method";

fn sub_of(r: &tokio_postgres::Row) -> Sub {
    Sub { id: r.get(0), plan: r.get(1), yearly: r.get(2), currency: r.get(3), status: r.get(4), current_end: r.get(5), ends_at: r.get(6), starts_at: r.get(7), payment_method: r.get(8) }
}

/// What applying Razorpay's view of a subscription left to do once the
/// transaction is in: mail, and subscriptions to stop.
#[derive(Default)]
pub struct Applied {
    pub account: i64,
    pub email: String,
    /// The event was older than one already applied: our row and the plan stayed.
    pub stale: bool,
    /// The account's plan went to free because of it.
    pub ended: bool,
    /// Unpaid checkouts of the account's, to cancel now.
    pub cancel_now: Vec<String>,
    /// A subscription this one replaces, to end with its period.
    pub cancel_at_end: Vec<String>,
    /// Another subscription charging the account at the same time.
    pub duplicate: Option<String>,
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

    /// What a plan costs a cycle in `currency`'s smallest unit, before GST.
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

    /// What a plan costs a cycle in `currency`'s smallest unit, GST included.
    pub fn amount(&self, plan: &Plan, yearly: bool, currency: &str) -> Option<i64> {
        Billing::price(plan, yearly, currency).map(|base| base + base * self.gst_percent / 100)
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

    /// A new subscription in Razorpay and our row for it, in `t` (which holds
    /// the account's row, so two at once can't both make one). `starts` is
    /// when it starts charging (the end of a period), `replaces` the one it
    /// follows. Its id and Razorpay's page to pay on.
    async fn open(&self, pool: &deadpool_postgres::Pool, t: &deadpool_postgres::Transaction<'_>, account: i64, plan: &Plan, yearly: bool, currency: &str, starts: Option<f64>, replaces: Option<&str>) -> Result<(String, Value), Failure> {
        let plan_id = self.plan_id(pool, plan, yearly, currency).await?;
        let mut body = json!({ "plan_id": plan_id, "total_count": if yearly { YEARS } else { MONTHS }, "customer_notify": 1, "notes": { "account": account.to_string() } });
        if let Some(s) = starts {
            body["start_at"] = json!(s as i64);
        }
        if let Some(r) = replaces {
            body["notes"]["replaces"] = json!(r);
        }
        let made = self.call(reqwest::Method::POST, "/subscriptions", Some(body)).await.map_err(razorpay)?;
        let id = made["id"].as_str().ok_or_else(|| razorpay("no subscription id".into()))?.to_string();
        t.execute(
            "INSERT INTO subscriptions (id, account_id, plan, yearly, currency, status, price, pay_at, starts_at, replaces)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, to_timestamp($9), $10)",
            &[&id, &account, &plan.name, &yearly, &currency, &made["status"].as_str().unwrap_or("created"), &Billing::price(plan, yearly, currency), &made["short_url"].as_str(), &starts, &replaces],
        )
        .await
        .map_err(db)?;
        Ok((id, made["short_url"].clone()))
    }

    /// Cancels subscriptions in Razorpay, now or at the end of their period;
    /// one that fails is said in the log and caught by the next look.
    async fn stop(&self, pool: &deadpool_postgres::Pool, ids: &[String], at_end: bool) {
        for id in ids {
            match self.call(reqwest::Method::POST, &format!("/subscriptions/{id}/cancel"), Some(json!({ "cancel_at_cycle_end": i32::from(at_end) }))).await {
                Ok(v) => {
                    if let Ok(c) = pool.get().await {
                        let r = if at_end {
                            c.execute("UPDATE subscriptions SET ends_at = coalesce(to_timestamp($2::float8), current_end), updated_at = now() WHERE id = $1", &[id, &v["current_end"].as_i64().map(|e| e as f64)]).await
                        } else {
                            c.execute("UPDATE subscriptions SET status = 'cancelled', ends_at = now(), updated_at = now() WHERE id = $1", &[id]).await
                        };
                        if let Err(e) = r {
                            eprintln!("billing: {id} cancelled in Razorpay, not recorded: {}", crate::db::said(e));
                        }
                    }
                }
                Err(e) => eprintln!("billing: {id} not cancelled: {e}"),
            }
        }
    }

    /// Cancels an account's running subscriptions and checkouts at once (a
    /// deletion, a suspension, the admin putting it on free); how many.
    pub async fn cancel_now(&self, pool: &deadpool_postgres::Pool, account: i64) -> Result<usize, String> {
        let c = pool.get().await.map_err(|e| e.to_string())?;
        let live = c
            .query("SELECT id FROM subscriptions WHERE account_id = $1 AND status IN ('created', 'authenticated', 'active', 'pending', 'halted')", &[&account])
            .await
            .map_err(crate::db::said)?;
        for r in &live {
            let id: String = r.get(0);
            self.call(reqwest::Method::POST, &format!("/subscriptions/{id}/cancel"), Some(json!({ "cancel_at_cycle_end": 0 }))).await?;
            c.execute("UPDATE subscriptions SET status = 'cancelled', ends_at = now(), updated_at = now() WHERE id = $1", &[&id]).await.map_err(crate::db::said)?;
        }
        Ok(live.len())
    }

    /// Puts an account's subscription on another plan at once, as the admin
    /// does, with no charge for the difference; its id, or None when it has
    /// none. Razorpay updates only card subscriptions.
    pub async fn change_now(&self, pool: &deadpool_postgres::Pool, account: i64, plan: &Plan, yearly: bool) -> Result<Option<String>, Failure> {
        let c = pool.get().await.map_err(unavailable)?;
        let Some(cur) = current(&c, account).await? else { return Ok(None) };
        let plan_id = self.plan_id(pool, plan, yearly, &cur.currency).await?;
        self.call(reqwest::Method::PATCH, &format!("/subscriptions/{}", cur.id), Some(json!({ "plan_id": plan_id, "schedule_change_at": "now" })))
            .await
            .map_err(|e| Failure::new(StatusCode::BAD_GATEWAY, "billing_unavailable", format!("Razorpay won't change this subscription ({e}); it changes only card subscriptions. Set Free (which cancels it) and give the plan, or have the customer change it")))?;
        c.execute("UPDATE subscriptions SET plan = $2, yearly = $3, price = $4, updated_at = now() WHERE id = $1", &[&cur.id, &plan.name, &yearly, &Billing::price(plan, yearly, &cur.currency)]).await.map_err(db)?;
        Ok(Some(cur.id))
    }

    /// Refunds a payment, all of it or `amount` of it (the admin's).
    pub async fn refund(&self, payment: &str, amount: Option<i64>) -> Result<Value, String> {
        if !payment.starts_with("pay_") || payment.len() > 40 || !payment.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_') {
            return Err("not a Razorpay payment id".into());
        }
        let body = amount.map_or(json!({}), |a| json!({ "amount": a }));
        self.call(reqwest::Method::POST, &format!("/payments/{payment}/refund"), Some(body)).await
    }

    /// Moves our row and the account's plan to Razorpay's view of a
    /// subscription (`s`, its entity) as of `at` (seconds: the event's time,
    /// or now for what Razorpay says now). None when it isn't ours.
    pub async fn apply(&self, t: &deadpool_postgres::Transaction<'_>, s: &Value, at: f64) -> Result<Option<Applied>, Failure> {
        let id = s["id"].as_str().unwrap_or("");
        let Some(row) = t
            .query_opt(
                "SELECT s.account_id, a.email, extract(epoch FROM s.event_at)::float8, s.replaces, s.currency FROM subscriptions s JOIN accounts a ON a.id = s.account_id WHERE s.id = $1 FOR UPDATE OF s",
                &[&id],
            )
            .await
            .map_err(db)?
        else {
            return Ok(None);
        };
        let (account, email, seen, replaces, currency): (i64, String, Option<f64>, Option<String>, String) = (row.get(0), row.get(1), row.get(2), row.get(3), row.get(4));
        let mut out = Applied { account, email, ..Applied::default() };
        // A word older than one already applied changes nothing: Razorpay doesn't promise order.
        if seen.is_some_and(|seen| at < seen) {
            out.stale = true;
            return Ok(Some(out));
        }
        let status = s["status"].as_str().unwrap_or("created").to_string();
        t.execute(
            "UPDATE subscriptions SET status = $2, current_end = coalesce(to_timestamp($3::float8), current_end), event_at = to_timestamp($4), payment_method = coalesce($5, payment_method), updated_at = now() WHERE id = $1",
            &[&id, &status, &s["current_end"].as_i64().map(|e| e as f64), &at, &s["payment_method"].as_str()],
        )
        .await
        .map_err(db)?;
        // The plan Razorpay charges for, when it names one of ours.
        if let Some(r) = t.query_opt("SELECT plan, yearly FROM razorpay_plans WHERE id = $1", &[&s["plan_id"].as_str().unwrap_or("")]).await.map_err(db)? {
            let (plan, yearly): (String, bool) = (r.get(0), r.get(1));
            let price = plans::plan(&plan).and_then(|p| Billing::price(p, yearly, &currency));
            t.execute("UPDATE subscriptions SET plan = $2, yearly = $3, price = coalesce($4, price) WHERE id = $1", &[&id, &plan, &yearly, &price]).await.map_err(db)?;
        }
        out.ended = settle(t, account).await?;
        if matches!(status.as_str(), "authenticated" | "active") {
            // What it replaces ends with its period; checkouts left unpaid go.
            if let Some(old) = replaces {
                if t.query_opt("SELECT 1 FROM subscriptions WHERE id = $1 AND ends_at IS NULL AND status IN ('authenticated', 'active', 'pending')", &[&old]).await.map_err(db)?.is_some() {
                    out.cancel_at_end.push(old);
                }
            }
            out.cancel_now = t
                .query("SELECT id FROM subscriptions WHERE account_id = $1 AND id <> $2 AND status = 'created'", &[&account, &id])
                .await
                .map_err(db)?
                .iter()
                .map(|r| r.get(0))
                .collect();
            // Another paying at the same time, which neither replaces nor is ending: two checkouts both paid.
            if status == "active" {
                out.duplicate = t
                    .query_opt(
                        "SELECT o.id FROM subscriptions o, subscriptions me
                         WHERE me.id = $2 AND me.ends_at IS NULL AND o.account_id = $1 AND o.id <> me.id AND o.status IN ('active', 'pending') AND o.ends_at IS NULL
                           AND (o.starts_at IS NULL OR o.starts_at <= now()) AND o.id IS DISTINCT FROM me.replaces AND o.replaces IS DISTINCT FROM me.id
                         LIMIT 1",
                        &[&account, &id],
                    )
                    .await
                    .map_err(db)?
                    .map(|r| r.get(0));
            }
        }
        Ok(Some(out))
    }

    /// What's left after `apply`'s transaction: subscriptions to stop, mail.
    async fn follow_up(&self, mailer: Option<&crate::mail::Mailer>, pool: &deadpool_postgres::Pool, a: &Applied, kept: &str) {
        self.stop(pool, &a.cancel_now, false).await;
        self.stop(pool, &a.cancel_at_end, true).await;
        if let Some(other) = &a.duplicate {
            eprintln!("billing: account {} has two subscriptions charging: {kept} and {other}", a.account);
            if let Ok(c) = pool.get().await {
                let _ = track(&c, Event::SubscriptionDuplicated, About { account: Some(a.account), ..About::default() }, json!({ "kept": kept, "other": other })).await;
            }
            if let Some(m) = mailer {
                let text = format!("Account {} ({}) has two Razorpay subscriptions charging it: {kept} and {other}. Refund and cancel one from the admin.\n", a.account, a.email);
                if let Err(e) = m.to_us("MorphScreen: an account pays twice", text).await {
                    eprintln!("billing: the duplicate's alert: {e}");
                }
            }
        }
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

fn now() -> f64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0)
}

/// The plan a request names, and whether yearly.
fn chosen(o: &Map<String, Value>) -> Result<(&'static Plan, bool), Failure> {
    let plan = o.get("plan").and_then(Value::as_str).and_then(plans::plan).filter(|p| p.usd_month > 0).ok_or_else(|| Failure::bad("invalid_input", "plan is build or scale"))?;
    Ok((plan, o.get("yearly").and_then(Value::as_bool).unwrap_or(false)))
}

/// The subscription paying for the account now: the newest running one that
/// has started (one that starts later is `next`).
pub async fn current(c: &impl deadpool_postgres::GenericClient, account: i64) -> Result<Option<Sub>, Failure> {
    Ok(c
        .query_opt(&format!("SELECT {SUB_COLUMNS} FROM subscriptions WHERE account_id = $1 AND status IN {LIVE} AND (starts_at IS NULL OR starts_at <= now()) ORDER BY created_at DESC LIMIT 1"), &[&account])
        .await
        .map_err(db)?
        .as_ref()
        .map(sub_of))
}

/// A subscription authorised to start later: a change or a kept plan, from the end of the period.
async fn next(c: &impl deadpool_postgres::GenericClient, account: i64) -> Result<Option<Sub>, Failure> {
    Ok(c
        .query_opt(&format!("SELECT {SUB_COLUMNS} FROM subscriptions WHERE account_id = $1 AND status IN {LIVE} AND starts_at > now() ORDER BY created_at DESC LIMIT 1"), &[&account])
        .await
        .map_err(db)?
        .as_ref()
        .map(sub_of))
}

/// Sets the account's plan from the subscription paying now: its plan once
/// paid (active, or pending while Razorpay retries); free when none runs and
/// billing set the plan it had. Whether it went to free.
async fn settle(t: &deadpool_postgres::Transaction<'_>, account: i64) -> Result<bool, Failure> {
    let by: String = t.query_one("SELECT plan_by FROM accounts WHERE id = $1 FOR UPDATE", &[&account]).await.map_err(db)?.get(0);
    match current(t, account).await? {
        Some(cur) if matches!(cur.status.as_str(), "active" | "pending") => {
            accounts::set_plan_tx(t, account, &cur.plan, cur.yearly, "billing", "billing").await.map_err(unavailable)?;
            Ok(false)
        }
        // Authorised, its first charge on its way: the plan waits for it.
        Some(_) => Ok(false),
        None if by == "billing" => accounts::set_plan_tx(t, account, "free", false, "billing", "signup").await.map_err(unavailable),
        None => Ok(false),
    }
}

fn sub_json(s: &Sub) -> Value {
    let iso = |t: Option<f64>| t.and_then(|t| chrono_iso(t));
    json!({ "id": s.id, "plan": s.plan, "yearly": s.yearly, "currency": s.currency, "status": s.status, "current_end": iso(s.current_end), "ends_at": iso(s.ends_at), "starts_at": iso(s.starts_at), "payment_method": s.payment_method })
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

/// GET /v1/billing: the account's plan, the subscription paying now (or the
/// newest, when none does), one that starts later, and the prices.
pub async fn status(State(api): State<Arc<Api>>, headers: HeaderMap) -> Result<Response, Failure> {
    let (account, _) = crate::signup::session_account(&api, &headers).await?;
    let (b, pool) = parts(&api)?;
    let c = pool.get().await.map_err(unavailable)?;
    let a = c.query_one("SELECT plan, yearly, plan_by FROM accounts WHERE id = $1", &[&account]).await.map_err(db)?;
    let sub = match current(&c, account).await? {
        Some(s) => Some(s),
        None => c.query_opt(&format!("SELECT {SUB_COLUMNS} FROM subscriptions WHERE account_id = $1 ORDER BY created_at DESC LIMIT 1"), &[&account]).await.map_err(db)?.as_ref().map(sub_of),
    };
    let next = next(&c, account).await?;
    let prices: Vec<Value> = plans::PLANS
        .iter()
        .filter(|p| p.usd_month > 0)
        .map(|p| json!({ "plan": p.name, "calls": p.monthly, "INR": { "month": b.amount(p, false, "INR"), "year": b.amount(p, true, "INR") }, "USD": { "month": b.amount(p, false, "USD"), "year": b.amount(p, true, "USD") } }))
        .collect();
    Ok(Json(json!({
        "plan": a.get::<_, String>(0), "yearly": a.get::<_, bool>(1), "given": a.get::<_, String>(2) == "admin",
        "subscription": sub.as_ref().map(sub_json), "next": next.as_ref().map(sub_json),
        "prices": prices, "gst_percent": b.gst_percent,
    }))
    .into_response())
}

/// POST /v1/billing/subscribe: a subscription to pay in checkout. One at a
/// time: the account's row is held while it's made, and an unpaid checkout
/// for the same plan from the last day is handed back rather than doubled.
pub async fn subscribe(State(api): State<Arc<Api>>, headers: HeaderMap, body: Bytes) -> Result<Response, Failure> {
    let (account, _) = crate::signup::session_account(&api, &headers).await?;
    let (b, pool) = parts(&api)?;
    let o = object(&body)?;
    let (plan, yearly) = chosen(&o)?;
    let currency = match o.get("currency").and_then(Value::as_str).unwrap_or("INR") {
        c @ ("INR" | "USD") => c,
        _ => return Err(Failure::bad("invalid_input", "currency is INR or USD")),
    };
    let mut c = pool.get().await.map_err(unavailable)?;
    let t = c.transaction().await.map_err(db)?;
    t.query_one("SELECT 1 FROM accounts WHERE id = $1 FOR UPDATE", &[&account]).await.map_err(db)?;
    if current(&t, account).await?.is_some() {
        return Err(Failure::new(StatusCode::CONFLICT, "already_subscribed", "this account already pays for a plan: change it instead"));
    }
    let open = t
        .query_opt(
            "SELECT id, pay_at FROM subscriptions WHERE account_id = $1 AND status = 'created' AND starts_at IS NULL AND plan = $2 AND yearly = $3 AND currency = $4
               AND created_at > now() - make_interval(hours => $5::int) ORDER BY created_at DESC LIMIT 1",
            &[&account, &plan.name, &yearly, &currency, &(CHECKOUT_HOURS as i32)],
        )
        .await
        .map_err(db)?;
    let (id, pay_at, others) = match open {
        Some(r) => (r.get::<_, String>(0), json!(r.get::<_, Option<String>>(1)), Vec::new()),
        None => {
            let others: Vec<String> = t.query("SELECT id FROM subscriptions WHERE account_id = $1 AND status = 'created'", &[&account]).await.map_err(db)?.iter().map(|r| r.get(0)).collect();
            let (id, pay_at) = b.open(pool, &t, account, plan, yearly, currency, None, None).await?;
            (id, pay_at, others)
        }
    };
    t.commit().await.map_err(db)?;
    // Unpaid checkouts for other plans go, so no old one can be paid later.
    b.stop(pool, &others, false).await;
    Ok(Json(json!({ "subscription": id, "key": b.key_id, "pay_at": pay_at })).into_response())
}

/// POST /v1/billing/confirm: checkout's answer when a payment, or a mandate
/// for one to come, went through. Its signature is checked against a
/// subscription this account made, then Razorpay is asked where it stands
/// and that's applied, so the plan starts now rather than with the webhook
/// (which still comes, and changes nothing twice).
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
    let t = c.transaction().await.map_err(db)?;
    let applied = b.apply(&t, &sub, now()).await?.unwrap_or_default();
    let r = t.query_one("SELECT a.plan, s.status, extract(epoch FROM s.starts_at)::float8 FROM accounts a JOIN subscriptions s ON s.account_id = a.id WHERE s.id = $1", &[&sub_id]).await.map_err(db)?;
    t.commit().await.map_err(db)?;
    b.follow_up(api.mailer.as_deref(), pool, &applied, sub_id).await;
    let starts: Option<f64> = r.get(2);
    Ok(Json(json!({ "status": r.get::<_, String>(1), "plan": r.get::<_, String>(0), "starts_at": starts.filter(|s| *s > now()).and_then(chrono_iso) })).into_response())
}

/// A subscription from the end of the current one's period (a change, or
/// the plan kept after a cancel), for checkout to authorise now.
async fn from_period_end(b: &Billing, pool: &deadpool_postgres::Pool, account: i64, cur: &Sub, plan: &'static Plan, yearly: bool) -> Result<Response, Failure> {
    let ends = match cur.current_end {
        Some(e) => e,
        None => b.call(reqwest::Method::GET, &format!("/subscriptions/{}", cur.id), None).await.map_err(razorpay)?["current_end"].as_i64().map(|e| e as f64).ok_or_else(|| razorpay("no end to the current period".into()))?,
    };
    let mut c = pool.get().await.map_err(unavailable)?;
    let t = c.transaction().await.map_err(db)?;
    t.query_one("SELECT 1 FROM accounts WHERE id = $1 FOR UPDATE", &[&account]).await.map_err(db)?;
    // One plan to come at a time: an earlier one not yet started gives way.
    let earlier: Vec<String> = t.query(&format!("SELECT id FROM subscriptions WHERE account_id = $1 AND (status = 'created' OR (status IN {LIVE} AND starts_at > now()))"), &[&account]).await.map_err(db)?.iter().map(|r| r.get(0)).collect();
    let (id, pay_at) = b.open(pool, &t, account, plan, yearly, &cur.currency, Some(ends), Some(&cur.id)).await?;
    t.commit().await.map_err(db)?;
    b.stop(pool, &earlier, false).await;
    Ok(Json(json!({ "at": "period_end", "starts_at": chrono_iso(ends), "checkout": { "subscription": id, "key": b.key_id, "pay_at": pay_at } })).into_response())
}

/// POST /v1/billing/change: another plan. An upgrade on a card subscription
/// at once, the difference for the rest of the period added to the next
/// invoice; anything else from the end of the period, authorised in checkout now.
pub async fn change(State(api): State<Arc<Api>>, headers: HeaderMap, body: Bytes) -> Result<Response, Failure> {
    let (account, _) = crate::signup::session_account(&api, &headers).await?;
    let (b, pool) = parts(&api)?;
    let (plan, yearly) = chosen(&object(&body)?)?;
    let c = pool.get().await.map_err(unavailable)?;
    let cur = current(&c, account).await?.ok_or_else(|| Failure::new(StatusCode::CONFLICT, "not_subscribed", "this account has no plan to change: subscribe first"))?;
    drop(c);
    if (cur.plan.as_str(), cur.yearly) == (plan.name, yearly) && cur.ends_at.is_none() {
        return Err(Failure::new(StatusCode::CONFLICT, "same_plan", "this account is on that plan already"));
    }
    let from = plans::plan(&cur.plan).ok_or_else(|| razorpay("a plan we don't know".into()))?;
    let monthly = |p: &Plan, y: bool| Billing::price(p, y, &cur.currency).map_or(0, |a| if y { a / 12 } else { a });
    let up = monthly(plan, yearly) > monthly(from, cur.yearly) && yearly == cur.yearly && cur.ends_at.is_none();
    if up && cur.status == "active" && cur.payment_method.as_deref() == Some("card") {
        let plan_id = b.plan_id(pool, plan, yearly, &cur.currency).await?;
        if b.call(reqwest::Method::PATCH, &format!("/subscriptions/{}", cur.id), Some(json!({ "plan_id": plan_id, "schedule_change_at": "now" }))).await.is_ok() {
            // The new plan's price for what's left of the period, less the old's, on the next invoice.
            let s = b.call(reqwest::Method::GET, &format!("/subscriptions/{}", cur.id), None).await.unwrap_or(Value::Null);
            let (start, end) = (s["current_start"].as_f64().unwrap_or(0.0), s["current_end"].as_f64().or(cur.current_end).unwrap_or(0.0));
            let left = if end > start { ((end - now()) / (end - start)).clamp(0.0, 1.0) } else { 0.0 };
            let diff = ((b.amount(plan, yearly, &cur.currency).unwrap_or(0) - b.amount(from, cur.yearly, &cur.currency).unwrap_or(0)) as f64 * left).round() as i64;
            let mut charged = 0;
            if diff >= LEAST {
                let name = format!("{} to {} for the rest of this period", title(from.name), title(plan.name));
                match b.call(reqwest::Method::POST, &format!("/subscriptions/{}/addons", cur.id), Some(json!({ "item": { "name": name, "amount": diff, "currency": cur.currency }, "quantity": 1 }))).await {
                    Ok(_) => charged = diff,
                    Err(e) => eprintln!("billing: the upgrade's difference for {}: {e}", cur.id),
                }
            }
            let mut c = pool.get().await.map_err(unavailable)?;
            let t = c.transaction().await.map_err(db)?;
            t.execute("UPDATE subscriptions SET plan = $2, yearly = $3, price = $4, updated_at = now() WHERE id = $1", &[&cur.id, &plan.name, &yearly, &Billing::price(plan, yearly, &cur.currency)]).await.map_err(db)?;
            accounts::set_plan_tx(&t, account, plan.name, yearly, "billing", "billing").await.map_err(unavailable)?;
            t.commit().await.map_err(db)?;
            return Ok(Json(json!({ "at": "now", "plan": plan.name, "yearly": yearly, "charged": charged, "currency": cur.currency })).into_response());
        }
    }
    from_period_end(b, pool, account, &cur, plan, yearly).await
}

fn title(name: &str) -> String {
    format!("{}{}", name[..1].to_uppercase(), &name[1..])
}

/// POST /v1/billing/cancel: the plan runs to the end of what's paid, then
/// free; the subscription says when, and a plan set to come goes.
pub async fn cancel(State(api): State<Arc<Api>>, headers: HeaderMap) -> Result<Response, Failure> {
    let (account, _) = crate::signup::session_account(&api, &headers).await?;
    let (b, pool) = parts(&api)?;
    let mut c = pool.get().await.map_err(unavailable)?;
    let cur = current(&c, account).await?.ok_or_else(|| Failure::new(StatusCode::CONFLICT, "not_subscribed", "this account has no plan to cancel"))?;
    if cur.ends_at.is_some() {
        return Err(Failure::new(StatusCode::CONFLICT, "already_cancelled", "this plan is already set to end"));
    }
    let v = b.call(reqwest::Method::POST, &format!("/subscriptions/{}/cancel", cur.id), Some(json!({ "cancel_at_cycle_end": 1 }))).await.map_err(razorpay)?;
    let ends = v["current_end"].as_i64().map(|e| e as f64).or(cur.current_end);
    let coming = next(&c, account).await?;
    let t = c.transaction().await.map_err(db)?;
    t.execute("UPDATE subscriptions SET ends_at = to_timestamp($2::float8), updated_at = now() WHERE id = $1", &[&cur.id, &ends]).await.map_err(db)?;
    let props = json!({ "plan": cur.plan, "yearly": cur.yearly, "ends": ends.and_then(chrono_iso), "subscription": cur.id });
    track(&t, Event::PlanCancelled, About { account: Some(account), ..About::default() }, props).await.map_err(unavailable)?;
    t.commit().await.map_err(db)?;
    if let Some(n) = coming {
        b.stop(pool, &[n.id], false).await;
    }
    Ok(Json(json!({ "cancelled": true, "until": ends.and_then(chrono_iso) })).into_response())
}

/// POST /v1/billing/keep: the plan kept after a cancel: a new subscription
/// from the end of the period (Razorpay can't take a cancel back), for
/// checkout to authorise now; nothing's charged until then.
pub async fn keep(State(api): State<Arc<Api>>, headers: HeaderMap) -> Result<Response, Failure> {
    let (account, _) = crate::signup::session_account(&api, &headers).await?;
    let (b, pool) = parts(&api)?;
    let c = pool.get().await.map_err(unavailable)?;
    let cur = current(&c, account).await?.filter(|s| s.ends_at.is_some()).ok_or_else(|| Failure::new(StatusCode::CONFLICT, "not_cancelled", "this account has no plan set to end"))?;
    drop(c);
    let plan = plans::plan(&cur.plan).ok_or_else(|| razorpay("a plan we don't know".into()))?;
    from_period_end(b, pool, account, &cur, plan, cur.yearly).await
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
/// however often Razorpay sends it. What it says of a subscription's state
/// goes through `apply`; what happened (a payment, a refund) is recorded
/// whatever order it came in.
pub async fn webhook(State(api): State<Arc<Api>>, headers: HeaderMap, body: Bytes) -> Result<Response, Failure> {
    let (b, pool) = parts(&api)?;
    let signature = headers.get("x-razorpay-signature").and_then(|v| v.to_str().ok()).unwrap_or("");
    if !b.signed(&body, signature) {
        return Err(Failure::bad("invalid_signature", "the webhook's signature doesn't match"));
    }
    let v: Value = serde_json::from_slice(&body).map_err(|_| Failure::bad("invalid_json", "the webhook is JSON"))?;
    let event = v["event"].as_str().unwrap_or("").to_string();
    let event_id = headers.get("x-razorpay-event-id").and_then(|v| v.to_str().ok()).map(str::to_string).unwrap_or_else(|| format!("{event}:{}", crate::signup::hash_hex(&body)));
    let at = v["created_at"].as_f64().unwrap_or_else(now);
    let mut c = pool.get().await.map_err(unavailable)?;
    let t = c.transaction().await.map_err(db)?;
    if t.execute("INSERT INTO billing_events (id, event) VALUES ($1, $2) ON CONFLICT DO NOTHING", &[&event_id, &event]).await.map_err(db)? == 0 {
        return Ok(Json(json!({ "handled": "before" })).into_response());
    }
    let sub = &v["payload"]["subscription"]["entity"];
    let sub_id = sub["id"].as_str().unwrap_or("").to_string();
    let pay = &v["payload"]["payment"]["entity"];
    let mut to_mail: Option<(String, &'static str, String)> = None;
    let mut applied: Option<Applied> = None;
    if event.starts_with("subscription.") {
        let Some(a) = b.apply(&t, sub, at).await? else {
            t.commit().await.map_err(db)?;
            eprintln!("billing: {event} for a subscription not ours");
            return Ok(Json(json!({ "handled": "not ours" })).into_response());
        };
        let about = About { account: Some(a.account), ..About::default() };
        let row = t.query_one("SELECT plan, yearly FROM subscriptions WHERE id = $1", &[&sub_id]).await.map_err(db)?;
        let (plan, yearly): (String, bool) = (row.get(0), row.get(1));
        match event.as_str() {
            "subscription.charged" => {
                let (pid, amount, currency) = (pay["id"].as_str().unwrap_or(""), pay["amount"].as_i64().unwrap_or(0), pay["currency"].as_str().unwrap_or(""));
                if t.execute("INSERT INTO payments (id, account_id, subscription_id, amount, currency) VALUES ($1, $2, $3, $4, $5) ON CONFLICT DO NOTHING", &[&pid, &a.account, &sub_id, &amount, &currency]).await.map_err(db)? == 1 {
                    let first = sub["paid_count"].as_i64() == Some(1);
                    let props = json!({ "plan": plan, "yearly": yearly, "amount": amount, "currency": currency, "payment": pid, "subscription": sub_id });
                    track(&t, if first { Event::PlanStarted } else { Event::PlanRenewed }, about, props).await.map_err(unavailable)?;
                }
            }
            "subscription.pending" => {
                track(&t, Event::PaymentFailed, about, json!({ "plan": plan, "subscription": sub_id, "payment": pay["id"] })).await.map_err(unavailable)?;
                to_mail = Some((a.email.clone(), "MorphScreen: your payment didn't go through", "Hi,\n\nYour MorphScreen plan's payment didn't go through. Razorpay will try again over the next few days; your plan goes on meanwhile. To pay another way, reply to this mail.\n\nMorphScreen\n".into()));
            }
            "subscription.halted" => {
                track(&t, Event::PaymentFailed, about, json!({ "plan": plan, "subscription": sub_id, "halted": true })).await.map_err(unavailable)?;
                if a.ended {
                    to_mail = Some((a.email.clone(), "MorphScreen: your plan has stopped", "Hi,\n\nYour MorphScreen plan's payment couldn't be made after several tries, so the account is on the free plan now. Your keys and everything else are as they were. To start paying again, subscribe from the dashboard, or reply to this mail.\n\nMorphScreen\n".into()));
                }
            }
            "subscription.cancelled" | "subscription.completed" | "subscription.expired" => {
                // Said when it was asked for; said here when Razorpay ended it without our asking.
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
    } else if event == "refund.processed" {
        let r = &v["payload"]["refund"]["entity"];
        let payment = r["payment_id"].as_str().unwrap_or("");
        if let Some(account) = t.query_opt("UPDATE payments SET refunded = refunded + $2 WHERE id = $1 RETURNING account_id", &[&payment, &r["amount"].as_i64().unwrap_or(0)]).await.map_err(db)?.map(|r| r.get::<_, i64>(0)) {
            let props = json!({ "refund": r["id"], "payment": payment, "amount": r["amount"], "currency": r["currency"] });
            track(&t, Event::Refunded, About { account: Some(account), ..About::default() }, props).await.map_err(unavailable)?;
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

/// Asks Razorpay where every running subscription stands and applies it, so
/// a webhook that never came (a deploy, an outage, an event not turned on)
/// can't leave a plan paid or ended wrongly; checkouts unpaid for a day go.
/// How many changed.
pub async fn in_step(b: &Billing, mailer: Option<&crate::mail::Mailer>, pool: &deadpool_postgres::Pool) -> Result<usize, String> {
    let c = pool.get().await.map_err(|e| e.to_string())?;
    let rows = c
        .query(
            "SELECT id, status, (status = 'created' AND created_at < now() - make_interval(hours => $1::int)) FROM subscriptions
             WHERE status IN ('created', 'authenticated', 'active', 'pending', 'halted')",
            &[&(CHECKOUT_HOURS as i32)],
        )
        .await
        .map_err(crate::db::said)?;
    drop(c);
    let mut changed = 0;
    let mut stale_checkouts = Vec::new();
    for r in rows {
        let (id, was, old): (String, String, bool) = (r.get(0), r.get(1), r.get(2));
        let s = match b.call(reqwest::Method::GET, &format!("/subscriptions/{id}"), None).await {
            Ok(s) => s,
            Err(e) => {
                eprintln!("billing: {id} can't be looked at: {e}");
                continue;
            }
        };
        if old && s["status"] == json!("created") {
            stale_checkouts.push(id);
            continue;
        }
        let mut c = pool.get().await.map_err(|e| e.to_string())?;
        let t = c.transaction().await.map_err(crate::db::said)?;
        let applied = b.apply(&t, &s, now()).await.map_err(|f| f.message.clone())?;
        t.commit().await.map_err(crate::db::said)?;
        if s["status"].as_str() != Some(was.as_str()) {
            changed += 1;
            eprintln!("billing: {id} was {was} here, {} at Razorpay: put in step", s["status"]);
        }
        if let Some(a) = applied {
            b.follow_up(mailer, pool, &a, &id).await;
        }
    }
    b.stop(pool, &stale_checkouts, false).await;
    Ok(changed)
}

/// Bills last month's extra calls, each at the price of the plan it was made
/// on, once, as an add-on on the subscription's next invoice; a total under
/// Razorpay's least is carried to the next month. A month's row is made
/// before Razorpay is asked, so two runs at once, or a run after a crash
/// part way, never bill it twice. How many add-ons were made.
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
        eprintln!("billing: {stuck} months of extra calls stopped part way to Razorpay: check them by hand (extra_billed.state = 'billing')");
    }
    drop(c);
    let mut made = 0;
    for r in rows {
        let (account, calls, per_plan): (i64, i64, Value) = (r.get(0), r.get(1), r.get(2));
        let mut c = pool.get().await.map_err(|e| e.to_string())?;
        let t = c.transaction().await.map_err(crate::db::said)?;
        let sub = current(&t, account).await.map_err(|f| f.message.clone())?.filter(|s| s.status == "active");
        let currency = sub.as_ref().map_or("INR".to_string(), |s| s.currency.clone());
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
        let amount = amount + amount * b.gst_percent / 100;
        let carried: i64 = t.query_one("SELECT coalesce(sum(carried), 0)::bigint FROM extra_billed WHERE account_id = $1 AND state = 'carried'", &[&account]).await.map_err(crate::db::said)?.get(0);
        let due = amount + carried;
        let state = match (&sub, due >= LEAST) {
            (None, _) => "unbilled",
            (Some(_), false) => "carried",
            (Some(_), true) => "billing",
        };
        // The month's row first: whoever makes it bills it.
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
        let name = format!("{} calls past {}", crate::mail::count(calls), month);
        let v = b.call(reqwest::Method::POST, &format!("/subscriptions/{}/addons", sub.id), Some(json!({ "item": { "name": name, "amount": due, "currency": currency }, "quantity": 1 }))).await;
        let c = pool.get().await.map_err(|e| e.to_string())?;
        match v {
            Ok(v) => {
                c.execute("UPDATE extra_billed SET state = 'billed', addon = $3 WHERE account_id = $1 AND month = $2::text::date", &[&account, &month, &v["id"].as_str()]).await.map_err(crate::db::said)?;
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

/// Each hour, for as long as the server runs: every running subscription
/// put in step with Razorpay, then last month's extra calls billed.
pub fn keep_billing(b: Arc<Billing>, mailer: Option<Arc<crate::mail::Mailer>>, pool: deadpool_postgres::Pool) {
    tokio::spawn(async move {
        loop {
            match in_step(&b, mailer.as_deref(), &pool).await {
                Ok(n) if n > 0 => eprintln!("billing: {n} subscriptions put in step with Razorpay"),
                Err(e) => eprintln!("billing: in step: {e}"),
                _ => {}
            }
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
        assert_eq!(Billing::price(build, false, "INR"), Some(399_900), "the price before GST");
    }

    #[test]
    fn times_read_as_utc_dates() {
        assert_eq!(chrono_iso(1_795_737_600.0).as_deref(), Some("2026-11-27T00:00:00Z"));
        assert_eq!(chrono_iso(0.0).as_deref(), Some("1970-01-01T00:00:00Z"));
        assert_eq!(chrono_iso(951_782_400.0).as_deref(), Some("2000-02-29T00:00:00Z"), "a leap day");
    }
}
