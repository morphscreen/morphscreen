//! The customer's dashboard (roadmap H3), behind the session a magic link or
//! GitHub started: the account with its plan's limits and usage, its keys
//! (made here and shown once, revoked here), its calls and which of them
//! failed, a project's debug logs. Billing is billing.rs; deleting the
//! account is a mailed link, as in signup.rs.
//!
//!   GET  /v1/account               the account, its limits, usage by day, projects and keys
//!   GET  /v1/account/calls         its newest calls; ?failed=true for the ones that failed
//!   POST /v1/account/keys          {project}         a new key, shown this once
//!   POST /v1/account/keys/revoke   {prefix}          the key stops working in 8 s
//!   POST /v1/account/keys/restore  {prefix}          ...unless it's taken back before then
//!   POST /v1/account/debug         {project, on}     keep prompts and answers 7 days, or stop
//!   POST /v1/signout

use crate::signup::{self, field, object, session_account, unavailable};
use crate::{accounts, plans, Api, Failure};
use axum::body::Bytes;
use axum::extract::{Query, State};
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::Arc;

/// Live keys a project may have.
pub const KEYS_PER_PROJECT: i64 = 20;
/// The most calls one page lists.
const CALLS: i64 = 100;
/// How long a revoked key keeps working, so the revoke can be undone.
pub const UNDO_SECONDS: f64 = 8.0;

fn db(e: tokio_postgres::Error) -> Failure {
    unavailable(crate::db::said(e))
}

async fn conn(api: &Api) -> Result<deadpool_postgres::Object, Failure> {
    api.meter.as_ref().ok_or_else(signup::closed)?.pool.get().await.map_err(|e| unavailable(e.to_string()))
}

/// GET /v1/account
pub async fn account(State(api): State<Arc<Api>>, headers: HeaderMap) -> Result<Response, Failure> {
    let (id, _) = session_account(&api, &headers).await?;
    let c = conn(&api).await?;
    let a = c
        .query_one(
            &format!("SELECT a.email, a.plan, a.yearly, to_json(a.created_at)#>>'{{}}', a.github_id IS NOT NULL, a.bonus_calls, a.included_off, ({})::bigint, {}, to_json(a.plan_month)#>>'{{}}' FROM accounts a WHERE a.id = $1", accounts::OFFSET, accounts::BILLED),
            &[&id],
        )
        .await
        .map_err(db)?;
    let plan_name: String = a.get(1);
    let plan = plans::plan(&plan_name).unwrap_or(&plans::PLANS[0]);
    let bonus: i32 = a.get(5);
    let used = accounts::usage_with(&c, id).await.map_err(unavailable)?;
    let days: Vec<Value> = c
        .query(
            "SELECT day::text, calls, renders, included FROM usage_daily WHERE account_id = $1 AND day > (now() AT TIME ZONE 'utc')::date - 30 ORDER BY day",
            &[&id],
        )
        .await
        .map_err(db)?
        .iter()
        .map(|r| json!({ "day": r.get::<_, String>(0), "calls": r.get::<_, i32>(1), "renders": r.get::<_, i32>(2), "included": r.get::<_, i32>(3) }))
        .collect();
    let keys = c
        .query(
            "SELECT k.project_id, k.prefix, to_json(k.created_at)#>>'{}', to_json(k.last_used)#>>'{}' FROM api_keys k JOIN projects p ON p.id = k.project_id WHERE p.account_id = $1 AND k.revoked_at IS NULL ORDER BY k.created_at",
            &[&id],
        )
        .await
        .map_err(db)?;
    let projects: Vec<Value> = c
        .query("SELECT id, name, debug_logs FROM projects WHERE account_id = $1 ORDER BY created_at", &[&id])
        .await
        .map_err(db)?
        .iter()
        .map(|p| {
            let pid: i64 = p.get(0);
            let mine: Vec<Value> = keys
                .iter()
                .filter(|k| k.get::<_, i64>(0) == pid)
                .map(|k| json!({ "prefix": k.get::<_, String>(1), "created_at": k.get::<_, String>(2), "last_used": k.get::<_, Option<String>>(3) }))
                .collect();
            json!({ "name": p.get::<_, String>(1), "debug_logs": p.get::<_, bool>(2), "keys": mine })
        })
        .collect();
    let body = json!({
        "email": a.get::<_, String>(0),
        "plan": plan_name,
        "yearly": a.get::<_, bool>(2),
        "created_at": a.get::<_, String>(3),
        "github": a.get::<_, bool>(4),
        "limits": {
            "monthly": plan.monthly as i64 + bonus as i64,
            "daily": plan.daily,
            "renders": plan.renders,
            // Calls a month on our model; null: every call. A second free account from one device has none (paid plans have every call).
            "included": if a.get::<_, bool>(6) && plan.included.is_some() { Some(0) } else { plan.included },
            // Whether calls run on past the month as extra, billed: a paid plan a subscription pays for.
            "extra": plan.extra.is_some() && a.get::<_, bool>(8),
            "per_minute": plan.per_minute,
            "streams": plan.streams,
        },
        // plan_calls: this month's calls since the account moved to its plan (from plan_since), what its month counts.
        "usage": { "month_calls": used.month_calls, "plan_calls": used.on_plan(a.get::<_, i64>(7)), "plan_since": (a.get::<_, i64>(7) > 0).then(|| a.get::<_, Option<String>>(9)).flatten(), "today_calls": used.today_calls, "month_renders": used.month_renders, "month_included": used.month_included },
        "days": days,
        "projects": projects,
    });
    Ok(([(header::CACHE_CONTROL, "no-store")], Json(body)).into_response())
}

/// GET /v1/account/calls: the newest calls, what each answer was like and
/// what repair did; never a prompt or an answer.
pub async fn calls(State(api): State<Arc<Api>>, headers: HeaderMap, Query(q): Query<HashMap<String, String>>) -> Result<Response, Failure> {
    let (id, _) = session_account(&api, &headers).await?;
    let c = conn(&api).await?;
    let failed = q.get("failed").is_some_and(|v| v == "true" || v == "1");
    let rows = c
        .query(
            "SELECT c.id, to_json(c.at)#>>'{}', p.name, c.endpoint, c.model, c.answered_by, c.outcome, c.counted, c.ms, c.first_ms, c.valid, c.repaired, c.model_valid, c.model_errors, c.repair_rounds, c.ours
             FROM calls c JOIN projects p ON p.id = c.project_id
             WHERE c.account_id = $1 AND (NOT $2 OR c.outcome NOT IN ('done', 'cut') OR c.valid IS FALSE)
             ORDER BY c.at DESC LIMIT $3",
            &[&id, &failed, &CALLS],
        )
        .await
        .map_err(db)?;
    let list: Vec<Value> = rows
        .iter()
        .map(|r| {
            json!({
                "id": r.get::<_, i64>(0),
                "at": r.get::<_, String>(1),
                "project": r.get::<_, String>(2),
                "endpoint": r.get::<_, String>(3),
                "model": r.get::<_, String>(4),
                "answered_by": r.get::<_, Option<String>>(5),
                "outcome": r.get::<_, String>(6),
                "counted": r.get::<_, bool>(7),
                "ms": r.get::<_, i32>(8),
                "first_ms": r.get::<_, Option<i32>>(9),
                "valid": r.get::<_, Option<bool>>(10),
                "repaired": r.get::<_, Option<bool>>(11),
                "model_valid": r.get::<_, Option<bool>>(12),
                "model_errors": r.get::<_, Option<Value>>(13),
                "repair_rounds": r.get::<_, Option<i16>>(14),
                "ours": r.get::<_, bool>(15),
            })
        })
        .collect();
    Ok(([(header::CACHE_CONTROL, "no-store")], Json(json!({ "calls": list }))).into_response())
}

/// The account's project by name.
async fn project(c: &deadpool_postgres::Object, account: i64, name: &str) -> Result<i64, Failure> {
    c.query_opt("SELECT id FROM projects WHERE account_id = $1 AND name = $2", &[&account, &name])
        .await
        .map_err(db)?
        .map(|r| r.get(0))
        .ok_or_else(|| Failure::new(StatusCode::NOT_FOUND, "not_found", format!("no project named {}", crate::quote(name))))
}

/// POST /v1/account/keys: a new key for a project, shown this once.
pub async fn new_key(State(api): State<Arc<Api>>, headers: HeaderMap, body: Result<Bytes, axum::extract::rejection::BytesRejection>) -> Result<Response, Failure> {
    let (id, _) = session_account(&api, &headers).await?;
    let o = object(body)?;
    let name = field(&o, "project", 100).unwrap_or("app");
    let c = conn(&api).await?;
    let p = project(&c, id, name).await?;
    let live: i64 = c.query_one("SELECT count(*) FROM api_keys WHERE project_id = $1 AND revoked_at IS NULL", &[&p]).await.map_err(db)?.get(0);
    if live >= KEYS_PER_PROJECT {
        return Err(Failure::new(StatusCode::CONFLICT, "too_many_keys", format!("a project has at most {KEYS_PER_PROJECT} keys: revoke one first")));
    }
    let key = accounts::new_key();
    c.execute("INSERT INTO api_keys (project_id, prefix, hash) VALUES ($1, $2, $3)", &[&p, &accounts::prefix(&key), &accounts::hash(&key)]).await.map_err(db)?;
    Ok(([(header::CACHE_CONTROL, "no-store")], Json(json!({ "key": key, "prefix": accounts::prefix(&key), "project": name }))).into_response())
}

/// POST /v1/account/keys/revoke: the account's key with this prefix stops
/// working in UNDO_SECONDS; until then, restore takes the revoke back.
pub async fn revoke(State(api): State<Arc<Api>>, headers: HeaderMap, body: Result<Bytes, axum::extract::rejection::BytesRejection>) -> Result<Response, Failure> {
    let (id, _) = session_account(&api, &headers).await?;
    let o = object(body)?;
    let prefix = field(&o, "prefix", 20).ok_or_else(|| Failure::bad("invalid_input", "prefix is the key's first 12 characters, as the dashboard lists it"))?;
    let c = conn(&api).await?;
    let stops: Vec<String> = c
        .query(
            "UPDATE api_keys k SET revoked_at = now() + make_interval(secs => $3) FROM projects p
             WHERE p.id = k.project_id AND p.account_id = $1 AND k.prefix = $2 AND k.revoked_at IS NULL
             RETURNING to_json(k.revoked_at)#>>'{}'",
            &[&id, &prefix, &UNDO_SECONDS],
        )
        .await
        .map_err(db)?
        .iter()
        .map(|r| r.get(0))
        .collect();
    let Some(at) = stops.first() else {
        return Err(Failure::new(StatusCode::NOT_FOUND, "not_found", "no key of this account's has that prefix"));
    };
    Ok(Json(json!({ "revoked": stops.len(), "stops_at": at })).into_response())
}

/// POST /v1/account/keys/restore: a revoke taken back while the key still works.
pub async fn restore(State(api): State<Arc<Api>>, headers: HeaderMap, body: Result<Bytes, axum::extract::rejection::BytesRejection>) -> Result<Response, Failure> {
    let (id, _) = session_account(&api, &headers).await?;
    let o = object(body)?;
    let prefix = field(&o, "prefix", 20).ok_or_else(|| Failure::bad("invalid_input", "prefix is the key's first 12 characters, as the dashboard lists it"))?;
    let c = conn(&api).await?;
    let n = c
        .execute(
            "UPDATE api_keys k SET revoked_at = NULL FROM projects p WHERE p.id = k.project_id AND p.account_id = $1 AND k.prefix = $2 AND k.revoked_at > now()",
            &[&id, &prefix],
        )
        .await
        .map_err(db)?;
    if n > 0 {
        return Ok(Json(json!({ "restored": n })).into_response());
    }
    let gone = c
        .query_opt("SELECT 1 FROM api_keys k JOIN projects p ON p.id = k.project_id WHERE p.account_id = $1 AND k.prefix = $2 AND k.revoked_at <= now()", &[&id, &prefix])
        .await
        .map_err(db)?;
    Err(match gone {
        Some(_) => Failure::new(StatusCode::CONFLICT, "too_late", "that key has already stopped working; make a new one"),
        None => Failure::new(StatusCode::NOT_FOUND, "not_found", "no revoked key of this account's has that prefix"),
    })
}

/// POST /v1/account/debug: a project's prompts and answers kept 7 days, or not.
pub async fn debug(State(api): State<Arc<Api>>, headers: HeaderMap, body: Result<Bytes, axum::extract::rejection::BytesRejection>) -> Result<Response, Failure> {
    let (_, email) = session_account(&api, &headers).await?;
    let o = object(body)?;
    let name = field(&o, "project", 100).unwrap_or("app").to_string();
    let on = o.get("on").and_then(Value::as_bool).ok_or_else(|| Failure::bad("invalid_input", "on is true or false"))?;
    let pool = &api.meter.as_ref().ok_or_else(signup::closed)?.pool;
    accounts::set_debug(pool, &email, &name, on, "customer").await.map_err(|e| if e.starts_with("no project") { Failure::new(StatusCode::NOT_FOUND, "not_found", e) } else { unavailable(e) })?;
    Ok(Json(json!({ "project": name, "debug_logs": on })).into_response())
}

/// POST /v1/signout: this session ends.
pub async fn signout(State(api): State<Arc<Api>>, headers: HeaderMap) -> Result<Response, Failure> {
    if let Some(token) = signup::cookie(&headers, "ms_session") {
        let c = conn(&api).await?;
        c.execute("DELETE FROM sessions WHERE hash = $1 AND kind = 'dashboard'", &[&accounts::hash(&token)]).await.map_err(db)?;
    }
    let clear = "ms_session=; HttpOnly; Secure; SameSite=Lax; Path=/; Max-Age=0";
    Ok(([(header::SET_COOKIE, clear), (header::CACHE_CONTROL, "no-store")], Json(json!({ "signed_out": true }))).into_response())
}
