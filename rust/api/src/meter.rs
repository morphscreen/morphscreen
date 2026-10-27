//! Metering, quotas and rate limits (roadmap G5). A request is admitted
//! against its account's plan (requests a minute, streams at once, calls a
//! day and a month, renders a month: all per account, however many keys it
//! has, and the calls still running counted as made), then recorded when
//! it ends: its line in `calls` and, when it counts, its day's count, in one
//! transaction, so the two never disagree. A call counts when it brought an
//! answer back, cut off at the model's length limit or not; one turned down,
//! one the model failed and one the reader left don't (but on our key, one
//! left part way does: pipeline.rs). A plan's month counts from when the
//! account moved to it (accounts.rs). A call past a billed plan's month is
//! counted as extra under the plan it was made on, for billing.rs. Crossing
//! 80% and 100% of a month queues a warning, once each.

use crate::accounts::{self, Caller};
use crate::plans::{Plan, PLANS};
use crate::Failure;
use axum::http::StatusCode;
use deadpool_postgres::Pool;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    Call,
    Render,
}

pub struct Meter {
    pub pool: Pool,
    /// The plans' limits: PLANS, or smaller ones in tests.
    pub plans: &'static [Plan],
    /// Per account: requests left this minute and when they were counted.
    buckets: Mutex<HashMap<i64, (f64, Instant)>>,
    /// Per account: calls running now (each holds a stream's place).
    streams: Arc<Mutex<HashMap<i64, u32>>>,
}

/// A request let in: who it is, and its stream's place while it runs.
pub struct Admitted {
    pub caller: Caller,
    pub kind: Kind,
    pub started: Instant,
    /// This month's calls on our key when it was let in (the free tier's are
    /// counted), and the account's other calls running then, which may be too.
    month_included: i64,
    running: i64,
    meter: Arc<Meter>,
    /// Held for the request's life; dropping it frees the stream.
    _slot: Option<Slot>,
}

/// A stream's place; freed when the request is done with it.
struct Slot {
    streams: Arc<Mutex<HashMap<i64, u32>>>,
    account: i64,
}

impl Drop for Slot {
    fn drop(&mut self) {
        if let Some(n) = self.streams.lock().unwrap().get_mut(&self.account) {
            *n = n.saturating_sub(1);
        }
    }
}

/// How a request ended, for its line.
#[derive(Default)]
pub struct Outcome<'a> {
    pub endpoint: &'static str,
    pub model: &'a str,
    pub outcome: &'a str,
    pub counted: bool,
    /// What the reader got: valid, and repaired to be.
    pub valid: Option<bool>,
    pub repaired: Option<bool>,
    /// The request and the answer, kept only when the project opted in.
    pub debug: Option<(&'a str, &'a str)>,
    /// What the answer was like (docs/tracking.md): never what it said.
    pub quality: Quality,
    /// It ran on our key (P8), and what the model cost: answer and repair, in dollars.
    pub ours: bool,
    pub cost: Option<f64>,
}

/// A model's answer as the core read it, before any repair.
#[derive(Default)]
pub struct Quality {
    /// The system prompt's version.
    pub prompt: Option<String>,
    /// The model that answered, as OpenRouter said.
    pub answered_by: Option<String>,
    pub model_valid: Option<bool>,
    /// Each error with the component it's in: [{"component", "class"}].
    pub model_errors: Option<serde_json::Value>,
    pub repair_rounds: Option<i16>,
    /// When the core could draw the first component, in a streamed call.
    pub first: Option<Instant>,
}

pub fn now_secs() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

fn limited(code: &'static str, message: String, retry: i64) -> Failure {
    let mut f = Failure::new(StatusCode::TOO_MANY_REQUESTS, code, message);
    f.retry_after = Some(retry.max(1).to_string());
    f
}

impl Meter {
    pub fn new(pool: Pool) -> Meter {
        Meter::with_plans(pool, PLANS)
    }

    pub fn with_plans(pool: Pool, plans: &'static [Plan]) -> Meter {
        Meter { pool, plans, buckets: Mutex::new(HashMap::new()), streams: Arc::new(Mutex::new(HashMap::new())) }
    }

    fn plan(&self, name: &str) -> &'static Plan {
        self.plans.iter().find(|p| p.name == name).unwrap_or(&self.plans[0])
    }

    /// Lets the request in, or says why not.
    pub async fn admit(self: &Arc<Self>, caller: Caller, kind: Kind) -> Result<Admitted, Failure> {
        if caller.suspended {
            return Err(Failure::new(StatusCode::FORBIDDEN, "account_suspended", "this account is suspended: write to support@morphscreen.com"));
        }
        let plan = self.plan(&caller.plan);
        {
            // A bucket of a minute's requests for the account, filling back as the minute goes.
            let cap = plan.per_minute as f64;
            let mut b = self.buckets.lock().unwrap();
            let (tokens, at) = b.entry(caller.account).or_insert((cap, Instant::now()));
            *tokens = (*tokens + at.elapsed().as_secs_f64() * cap / 60.0).min(cap);
            *at = Instant::now();
            if *tokens < 1.0 {
                let wait = ((1.0 - *tokens) * 60.0 / cap).ceil() as i64;
                return Err(limited("rate_limited", format!("this account's plan allows {} requests a minute", plan.per_minute), wait));
            }
            *tokens -= 1.0;
        }
        let used = accounts::usage(&self.pool, caller.account).await.map_err(|_| Failure::new(StatusCode::SERVICE_UNAVAILABLE, "accounts_unavailable", "accounts can't be read just now; try again"))?;
        let midnight = 86_400 - now_secs() % 86_400;
        // Calls still running count as made: a burst of streams can't run past a limit.
        let running = i64::from(self.streams.lock().unwrap().get(&caller.account).copied().unwrap_or(0));
        match kind {
            Kind::Call => {
                // A billed paid plan runs on past its month, each call billed as
                // extra, up to twice its month (a loop in an app shouldn't run up
                // a bill); the free tier, and a plan the admin gave, stop.
                // The month's calls: the plan's, and any an admin gave on top.
                let monthly = plan.monthly as i64 + caller.bonus_calls.max(0) as i64;
                let made = used.on_plan(caller.offset) + running;
                if made >= monthly {
                    match plan.extra {
                        Some(_) if !caller.billed => {
                            return Err(Failure::new(StatusCode::PAYMENT_REQUIRED, "plan_quota_reached", format!("this month's {monthly} calls are used: subscribe to go past them, or wait for the month to turn")));
                        }
                        None => return Err(Failure::new(StatusCode::PAYMENT_REQUIRED, "plan_quota_reached", format!("this month's {monthly} calls are used: move up a plan, or wait for the month to turn"))),
                        Some(_) if made >= 2 * monthly => {
                            return Err(Failure::new(StatusCode::PAYMENT_REQUIRED, "extra_limit_reached", format!("this month's {monthly} calls and as many again as extra are used: write to support@morphscreen.com to go further")));
                        }
                        Some(_) => {}
                    }
                }
                if let Some(d) = plan.daily.filter(|d| used.today_calls + running >= *d as i64) {
                    return Err(limited("daily_limit_reached", format!("today's {d} calls are used; more at midnight UTC"), midnight));
                }
            }
            Kind::Render => {
                if used.month_renders >= plan.renders as i64 {
                    return Err(limited("render_limit_reached", format!("this month's {} renders are used", plan.renders), midnight));
                }
            }
        }
        let slot = match kind {
            Kind::Call => {
                let mut s = self.streams.lock().unwrap();
                let open = s.entry(caller.account).or_insert(0);
                if *open >= plan.streams {
                    return Err(limited("too_many_streams", format!("this account's plan allows {} answers at once", plan.streams), 1));
                }
                *open += 1;
                Some(Slot { streams: self.streams.clone(), account: caller.account })
            }
            Kind::Render => None,
        };
        Ok(Admitted { caller, kind, started: Instant::now(), month_included: used.month_included, running, meter: self.clone(), _slot: slot })
    }
}

impl Admitted {
    /// The caller's plan.
    pub fn plan(&self) -> &'static Plan {
        self.meter.plan(&self.caller.plan)
    }

    /// Whether the caller may run one more call on our key this month, its
    /// calls still running counted as if they ran on it.
    pub fn included_left(&self) -> bool {
        self.plan().included.is_none_or(|n| self.month_included + self.running < n as i64)
    }

    /// Records how the request ended, now; its line's id.
    pub async fn record(self, o: Outcome<'_>) -> Result<i64, String> {
        let at = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0);
        self.record_at(o, at).await
    }

    /// Records how the request ended, as of `at` (seconds since 1970, UTC).
    pub async fn record_at(self, o: Outcome<'_>, at: f64) -> Result<i64, String> {
        let m = &self.meter;
        let c = &self.caller;
        let ms = self.started.elapsed().as_millis().min(i32::MAX as u128) as i32;
        let q = &o.quality;
        let first_ms = q.first.map(|f| f.saturating_duration_since(self.started).as_millis().min(i32::MAX as u128) as i32);
        let mut db = m.pool.get().await.map_err(|e| e.to_string())?;
        let t = db.transaction().await.map_err(crate::db::said)?;
        let id: i64 = t
            .query_one(
                "INSERT INTO calls (account_id, project_id, key_id, at, endpoint, model, outcome, counted, ms, valid, repaired,
                                    prompt, answered_by, model_valid, model_errors, repair_rounds, first_ms, ours, cost)
                 VALUES ($1, $2, $3, to_timestamp($4), $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, $17, $18, $19) RETURNING id",
                &[&c.account, &c.project, &c.key, &at, &o.endpoint, &o.model, &o.outcome, &o.counted, &ms, &o.valid, &o.repaired, &q.prompt, &q.answered_by, &q.model_valid, &q.model_errors, &q.repair_rounds, &first_ms, &o.ours, &o.cost],
            )
            .await
            .map_err(crate::db::said)?
            .get(0);
        if o.counted {
            let (calls, renders) = if self.kind == Kind::Call { (1i32, 0i32) } else { (0, 1) };
            let included = i32::from(o.ours && self.kind == Kind::Call);
            t.execute(
                "INSERT INTO usage_daily (account_id, day, calls, renders, included) VALUES ($1, (to_timestamp($2) AT TIME ZONE 'utc')::date, $3, $4, $5)
                 ON CONFLICT (account_id, day) DO UPDATE SET calls = usage_daily.calls + $3, renders = usage_daily.renders + $4, included = usage_daily.included + $5",
                &[&c.account, &at, &calls, &renders, &included],
            )
            .await
            .map_err(crate::db::said)?;
        }
        // A call past a billed plan's month is extra, priced by the plan it was made on.
        let plan = m.plan(&c.plan);
        if o.counted && self.kind == Kind::Call && c.billed && plan.extra.is_some() {
            let month: i64 = t
                .query_one("SELECT coalesce(sum(calls), 0)::bigint FROM usage_daily WHERE account_id = $1 AND day >= date_trunc('month', to_timestamp($2) AT TIME ZONE 'utc')::date", &[&c.account, &at])
                .await
                .map_err(crate::db::said)?
                .get(0);
            if month - c.offset > plan.monthly as i64 + c.bonus_calls.max(0) as i64 {
                t.execute(
                    "INSERT INTO extra_calls (account_id, month, plan, calls) VALUES ($1, date_trunc('month', to_timestamp($2) AT TIME ZONE 'utc')::date, $3, 1)
                     ON CONFLICT (account_id, month, plan) DO UPDATE SET calls = extra_calls.calls + 1",
                    &[&c.account, &at, &plan.name],
                )
                .await
                .map_err(crate::db::said)?;
            }
        }
        if let (true, Some((request, answer))) = (c.debug, o.debug) {
            t.execute("INSERT INTO debug_logs (call_id, at, request, answer) VALUES ($1, to_timestamp($2), $3, $4)", &[&id, &at, &request, &answer]).await.map_err(crate::db::said)?;
        }
        t.commit().await.map_err(crate::db::said)?;
        // Back to the pool before the warnings take one: held, it could
        // leave every request waiting on another under load.
        drop(db);
        if o.counted && self.kind == Kind::Call {
            m.warn(c, at).await?;
        }
        Ok(id)
    }

    /// The request was turned down after it was let in (the model refused it).
    pub async fn refused(self, endpoint: &'static str, model: &str, code: &str) {
        let o = Outcome { endpoint, model, outcome: code, ..Outcome::default() };
        if let Err(e) = self.record(o).await {
            eprintln!("metering: {e}");
        }
    }
}

impl Meter {
    /// Queues the month's 80% and 100% warnings when the account has crossed
    /// them: its plan's month and any calls given on top, counted since it moved to the plan.
    async fn warn(&self, c: &Caller, at: f64) -> Result<(), String> {
        let plan = self.plan(&c.plan);
        let monthly = plan.monthly as i64 + c.bonus_calls.max(0) as i64;
        let db = self.pool.get().await.map_err(|e| e.to_string())?;
        let month_calls: i64 = db
            .query_one(
                "SELECT coalesce(sum(calls), 0)::bigint FROM usage_daily WHERE account_id = $1 AND day >= date_trunc('month', to_timestamp($2) AT TIME ZONE 'utc')::date",
                &[&c.account, &at],
            )
            .await
            .map_err(crate::db::said)?
            .get(0);
        let month_calls = month_calls - c.offset;
        for percent in [80i32, 100] {
            if month_calls * 100 >= monthly * percent as i64 {
                let n = db
                    .execute(
                        "INSERT INTO quota_warnings (account_id, month, percent) VALUES ($1, date_trunc('month', to_timestamp($2) AT TIME ZONE 'utc')::date, $3) ON CONFLICT DO NOTHING",
                        &[&c.account, &at, &percent],
                    )
                    .await
                    .map_err(crate::db::said)?;
                if n == 1 {
                    eprintln!("quota warning queued: account {} at {percent}% of its month", c.account);
                }
            }
        }
        Ok(())
    }
}
