//! Accounts, their projects and API keys (roadmap G5). One owner to an
//! account at the launch, projects inside it, keys per project; teams come
//! after it. A key is `ms_live_` and 48 hex characters, shown once when it is
//! made: only its SHA-256 is kept, with its first 12 characters to tell keys
//! apart.

use crate::events::{track, About, Event};
use deadpool_postgres::Pool;
use sha2::{Digest, Sha256};
use std::io::Read;

/// Who a key belongs to.
#[derive(Clone, Debug)]
pub struct Caller {
    pub account: i64,
    pub project: i64,
    pub key: i64,
    pub plan: String,
    pub suspended: bool,
    /// The project keeps prompts and answers 7 days, to debug.
    pub debug: bool,
    /// A second free account from one device: no calls on our key (signup.rs).
    pub included_off: bool,
    /// Calls a month an admin gave on top of the plan's.
    pub bonus_calls: i32,
    /// This month's calls made before the account moved to its plan: the
    /// plan's month counts from there.
    pub offset: i64,
    /// A subscription pays for the plan: only then may calls run past the
    /// month as extra (billed); a plan given by the admin stops at its month.
    pub billed: bool,
}

/// What an account used: calls this month (UTC) and today, renders this
/// month, and this month's calls that ran on our key.
pub struct Usage {
    /// Every call this month, on whatever plan; Usage::on_plan is what counts against the plan.
    pub month_calls: i64,
    pub today_calls: i64,
    pub month_renders: i64,
    pub month_included: i64,
}

pub fn new_key() -> String {
    let mut b = [0u8; 24];
    std::fs::File::open("/dev/urandom").and_then(|mut f| f.read_exact(&mut b)).expect("random key");
    format!("ms_live_{}", b.iter().map(|x| format!("{x:02x}")).collect::<String>())
}

pub fn hash(key: &str) -> Vec<u8> {
    Sha256::digest(key.as_bytes()).to_vec()
}

pub fn prefix(key: &str) -> String {
    key.chars().take(12).collect()
}

fn db(e: tokio_postgres::Error) -> String {
    crate::db::said(e)
}

/// The caller behind a key, unless it isn't one of ours or it was revoked (a
/// revoke from the dashboard takes effect a few seconds later, so it can be undone).
pub async fn caller(pool: &Pool, key: &str) -> Result<Option<Caller>, String> {
    // Only a key of the shape we make reaches the database: a flood of made-up keys costs it nothing.
    if key.len() != 56 || !key.starts_with("ms_live_") || !key[8..].bytes().all(|c| c.is_ascii_hexdigit()) {
        return Ok(None);
    }
    let c = pool.get().await.map_err(|e| e.to_string())?;
    let row = c
        .query_opt(
            &format!(
                "UPDATE api_keys k SET last_used = now() FROM projects p, accounts a
                 WHERE k.hash = $1 AND (k.revoked_at IS NULL OR k.revoked_at > now()) AND p.id = k.project_id AND a.id = p.account_id
                 RETURNING a.id, p.id, k.id, a.plan, a.suspended, p.debug_logs, a.included_off, a.bonus_calls, ({OFFSET})::bigint, {BILLED}"
            ),
            &[&hash(key)],
        )
        .await
        .map_err(db)?;
    Ok(row.map(|r| Caller { account: r.get(0), project: r.get(1), key: r.get(2), plan: r.get(3), suspended: r.get(4), debug: r.get(5), included_off: r.get(6), bonus_calls: r.get(7), offset: r.get(8), billed: r.get(9) }))
}

pub async fn usage(pool: &Pool, account: i64) -> Result<Usage, String> {
    let c = pool.get().await.map_err(|e| e.to_string())?;
    usage_with(&c, account).await
}

/// The same, on a connection already held.
pub async fn usage_with(c: &deadpool_postgres::Object, account: i64) -> Result<Usage, String> {
    let r = c
        .query_one(
            "SELECT coalesce(sum(calls), 0)::bigint,
                    coalesce(sum(calls) FILTER (WHERE day = (now() AT TIME ZONE 'utc')::date), 0)::bigint,
                    coalesce(sum(renders), 0)::bigint,
                    coalesce(sum(included), 0)::bigint
             FROM usage_daily WHERE account_id = $1 AND day >= date_trunc('month', now() AT TIME ZONE 'utc')::date",
            &[&account],
        )
        .await
        .map_err(db)?;
    Ok(Usage { month_calls: r.get(0), today_calls: r.get(1), month_renders: r.get(2), month_included: r.get(3) })
}

impl Usage {
    /// This month's calls since the account moved to its plan.
    pub fn on_plan(&self, offset: i64) -> i64 {
        (self.month_calls - offset).max(0)
    }
}

/// What, this month, counts against no plan: the calls made before the
/// account moved to the one it's on (SQL over `accounts a`).
pub const OFFSET: &str = "CASE WHEN a.plan_month = date_trunc('month', now() AT TIME ZONE 'utc')::date THEN a.plan_offset ELSE 0 END";

/// Whether a subscription pays for the account's plan now (SQL over `accounts a`).
pub const BILLED: &str = "EXISTS (SELECT 1 FROM subscriptions s WHERE s.account_id = a.id AND s.status IN ('active', 'pending') AND (s.starts_at IS NULL OR s.starts_at <= now()))";

// ---- What the admin does (msapi admin, until sign-up and the admin pages) ----

async fn account_id(c: &deadpool_postgres::Object, email: &str) -> Result<i64, String> {
    c.query_opt("SELECT id FROM accounts WHERE email = $1", &[&email.to_lowercase()]).await.map_err(db)?.map(|r| r.get(0)).ok_or_else(|| format!("no account for {email}"))
}

pub async fn create_account(pool: &Pool, email: &str, plan: &str) -> Result<i64, String> {
    crate::plans::plan(plan).ok_or_else(|| format!("no plan named {plan}"))?;
    let c = pool.get().await.map_err(|e| e.to_string())?;
    let r = c.query_one("INSERT INTO accounts (email, email_key, plan) VALUES ($1, $2, $3) RETURNING id", &[&email.to_lowercase(), &crate::signup::email_key(email), &plan]).await.map_err(db)?;
    Ok(r.get(0))
}

pub async fn create_project(pool: &Pool, email: &str, name: &str) -> Result<i64, String> {
    let c = pool.get().await.map_err(|e| e.to_string())?;
    let account = account_id(&c, email).await?;
    let r = c.query_one("INSERT INTO projects (account_id, name) VALUES ($1, $2) RETURNING id", &[&account, &name]).await.map_err(db)?;
    Ok(r.get(0))
}

/// A new key for the project; the only time it is ever seen.
pub async fn create_key(pool: &Pool, email: &str, project: &str) -> Result<String, String> {
    let c = pool.get().await.map_err(|e| e.to_string())?;
    let account = account_id(&c, email).await?;
    let p: i64 = c.query_opt("SELECT id FROM projects WHERE account_id = $1 AND name = $2", &[&account, &project]).await.map_err(db)?.map(|r| r.get(0)).ok_or_else(|| format!("no project {project} for {email}"))?;
    let key = new_key();
    c.execute("INSERT INTO api_keys (project_id, prefix, hash) VALUES ($1, $2, $3)", &[&p, &prefix(&key), &hash(&key)]).await.map_err(db)?;
    Ok(key)
}

/// Revokes the key with this prefix; how many were revoked.
pub async fn revoke_key(pool: &Pool, prefix: &str) -> Result<u64, String> {
    let c = pool.get().await.map_err(|e| e.to_string())?;
    c.execute("UPDATE api_keys SET revoked_at = now() WHERE prefix = $1 AND revoked_at IS NULL", &[&prefix]).await.map_err(db)
}

/// Moves an account to a plan; `by` is who did it (admin, billing). A change
/// is an event (plan_changed); setting the plan it has already isn't.
pub async fn set_plan(pool: &Pool, email: &str, plan: &str, yearly: bool, by: &str) -> Result<(), String> {
    let mut c = pool.get().await.map_err(|e| e.to_string())?;
    let t = c.transaction().await.map_err(db)?;
    let id: i64 = t.query_opt("SELECT id FROM accounts WHERE email = $1", &[&email.to_lowercase()]).await.map_err(db)?.ok_or_else(|| format!("no account for {email}"))?.get(0);
    let source = if by == "billing" { "billing" } else { "admin" };
    set_plan_tx(&t, id, plan, yearly, by, source).await?;
    t.commit().await.map_err(db)
}

/// The same in a transaction, by the account's id. `source` is what carries
/// the plan from now (billing: a subscription; admin: given, not billed);
/// billing's end of a subscription ends only a plan billing set. A plan's
/// month counts from the move: this month's calls so far count against
/// neither plan, so a change never makes calls already made extra.
pub async fn set_plan_tx(t: &deadpool_postgres::Transaction<'_>, account: i64, plan: &str, yearly: bool, by: &str, source: &str) -> Result<bool, String> {
    crate::plans::plan(plan).ok_or_else(|| format!("no plan named {plan}"))?;
    let yearly = yearly && plan != "free";
    let row = t.query_one("SELECT plan, yearly FROM accounts WHERE id = $1 FOR UPDATE", &[&account]).await.map_err(db)?;
    let (from, was_yearly): (String, bool) = (row.get(0), row.get(1));
    t.execute("UPDATE accounts SET plan_by = $2 WHERE id = $1", &[&account, &source]).await.map_err(db)?;
    if (from.as_str(), was_yearly) == (plan, yearly) {
        return Ok(false);
    }
    t.execute(
        "UPDATE accounts SET plan = $2, yearly = $3, plan_month = date_trunc('month', now() AT TIME ZONE 'utc')::date,
                plan_offset = (SELECT coalesce(sum(calls), 0)::int FROM usage_daily WHERE account_id = $1 AND day >= date_trunc('month', now() AT TIME ZONE 'utc')::date)
         WHERE id = $1",
        &[&account, &plan, &yearly],
    )
    .await
    .map_err(db)?;
    let props = serde_json::json!({ "from": from, "to": plan, "was_yearly": was_yearly, "yearly": yearly, "by": by });
    track(t, Event::PlanChanged, About { account: Some(account), ..About::default() }, props).await?;
    Ok(true)
}

/// Suspends an account or restores it; an event when it changes.
pub async fn set_suspended(pool: &Pool, email: &str, suspended: bool, by: &str) -> Result<(), String> {
    let mut c = pool.get().await.map_err(|e| e.to_string())?;
    let t = c.transaction().await.map_err(db)?;
    let row = t.query_opt("SELECT id, suspended FROM accounts WHERE email = $1 FOR UPDATE", &[&email.to_lowercase()]).await.map_err(db)?.ok_or_else(|| format!("no account for {email}"))?;
    let (id, was): (i64, bool) = (row.get(0), row.get(1));
    if was != suspended {
        t.execute("UPDATE accounts SET suspended = $2 WHERE id = $1", &[&id, &suspended]).await.map_err(db)?;
        let e = if suspended { Event::AccountSuspended } else { Event::AccountRestored };
        track(&t, e, About { account: Some(id), ..About::default() }, serde_json::json!({ "by": by })).await?;
    }
    t.commit().await.map_err(db)
}

/// Turns a project's debug logs on or off; an event when it changes.
pub async fn set_debug(pool: &Pool, email: &str, project: &str, on: bool, by: &str) -> Result<(), String> {
    let mut c = pool.get().await.map_err(|e| e.to_string())?;
    let t = c.transaction().await.map_err(db)?;
    let row = t
        .query_opt("SELECT p.id, p.account_id, p.debug_logs FROM projects p JOIN accounts a ON a.id = p.account_id WHERE a.email = $1 AND p.name = $2 FOR UPDATE OF p", &[&email.to_lowercase(), &project])
        .await
        .map_err(db)?
        .ok_or_else(|| format!("no project {project} for {email}"))?;
    let (id, account, was): (i64, i64, bool) = (row.get(0), row.get(1), row.get(2));
    if was != on {
        t.execute("UPDATE projects SET debug_logs = $2 WHERE id = $1", &[&id, &on]).await.map_err(db)?;
        track(&t, Event::DebugLogsChanged, About { account: Some(account), project: Some(id), country: None }, serde_json::json!({ "on": on, "by": by })).await?;
    }
    t.commit().await.map_err(db)
}

/// An account's id, by its email.
pub async fn find(pool: &Pool, email: &str) -> Result<i64, String> {
    let c = pool.get().await.map_err(|e| e.to_string())?;
    account_id(&c, email).await
}
