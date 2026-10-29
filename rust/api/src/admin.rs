//! The admin (roadmap V2, V3), for us only. msapi serves it on a listener
//! of its own (--admin-addr), on the box's Tailscale address, and turns
//! away any connection from outside the tailnet besides. Signing in takes
//! an account with the admin role, a magic link to its address and a TOTP
//! code (set up with a QR code the first time); a session lasts 12 hours.
//! Every view and every action goes in admin_audit.
//!
//!   POST   /admin/api/login                   {email}: a link, when the address is an admin's
//!   POST   /admin/api/verify                  {token}: the link opened; the second factor next
//!   POST   /admin/api/totp                    {code}: the second factor, set up the first time
//!   POST   /admin/api/logout
//!   GET    /admin/api/me
//!   GET    /admin/api/accounts?q=&plan=&status=&page=
//!   GET    /admin/api/accounts/{id}
//!   GET    /admin/api/accounts/{id}/export
//!   POST   /admin/api/accounts/{id}/suspend   {suspended}
//!   POST   /admin/api/accounts/{id}/plan      {plan, yearly}: the plan, and its Dodo subscription with it
//!   POST   /admin/api/accounts/{id}/bonus     {calls}: calls a month on top of the plan's
//!   POST   /admin/api/accounts/{id}/resend    a sign-in link to the account's address
//!   POST   /admin/api/accounts/{id}/notes     {text}
//!   POST   /admin/api/accounts/{id}/refund    {payment, amount}: a payment refunded, all or `amount` of it
//!   DELETE /admin/api/accounts/{id}           the account and everything it holds
//!   GET    /admin/api/audit?page=
//!   GET    /admin/api/analytics                every number in docs/tracking.md, by its own query (analytics.rs)
//!
//! Anything else is the admin's page (MORPHSCREEN_ADMIN_DIR, admin/ in the repo).

use crate::{accounts, totp, Api, Failure};
use axum::body::Bytes;
use axum::extract::{ConnectInfo, Path, Query, Request, State};
use axum::http::{header, HeaderMap, HeaderValue, StatusCode};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde_json::{json, Map, Value};
use std::collections::HashMap;
use std::io::Read;
use std::net::{IpAddr, SocketAddr};
use std::path::PathBuf;
use std::sync::Arc;

/// How long an admin session lasts.
const SESSION_HOURS: i32 = 12;
const PAGE: i64 = 50;

pub struct Admin {
    pub api: Arc<Api>,
    /// The built admin page (admin/dist).
    pub dir: PathBuf,
    /// Where the admin is reached, for its sign-in links: http://100.x.y.z:8790.
    pub url: String,
    /// Tests run on this machine; the box's admin never lets loopback in.
    pub allow_loopback: bool,
}

/// Whether an address is on a tailnet: Tailscale's 100.64.0.0/10, or its
/// fd7a:115c:a1e0::/48.
pub fn tailnet(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => v4.octets()[0] == 100 && (v4.octets()[1] & 0xc0) == 64,
        IpAddr::V6(v6) => v6.segments()[..3] == [0xfd7a, 0x115c, 0xa1e0] || v6.to_ipv4_mapped().is_some_and(|v4| tailnet(IpAddr::V4(v4))),
    }
}

pub fn app(admin: Arc<Admin>) -> Router {
    Router::new()
        .route("/admin/api/login", post(login))
        .route("/admin/api/verify", post(verify))
        .route("/admin/api/totp", post(second_factor))
        .route("/admin/api/logout", post(logout))
        .route("/admin/api/me", get(me))
        .route("/admin/api/accounts", get(accounts_list))
        .route("/admin/api/accounts/{id}", get(account).delete(delete_account))
        .route("/admin/api/accounts/{id}/export", get(export))
        .route("/admin/api/accounts/{id}/suspend", post(suspend))
        .route("/admin/api/accounts/{id}/plan", post(plan))
        .route("/admin/api/accounts/{id}/bonus", post(bonus))
        .route("/admin/api/accounts/{id}/resend", post(resend))
        .route("/admin/api/accounts/{id}/notes", post(note))
        .route("/admin/api/accounts/{id}/refund", post(refund))
        .route("/admin/api/audit", get(audit_log))
        .route("/admin/api/analytics", get(analytics))
        .fallback(page)
        // The admin's bodies are a few fields.
        .layer(axum::extract::DefaultBodyLimit::max(64 << 10))
        .layer(middleware::from_fn_with_state(admin.clone(), guard))
        .with_state(admin)
}

/// Nothing at all for a connection from outside the tailnet: not even a
/// sign that something is here. The page and its API set no caching, keep
/// to themselves and frame nowhere.
async fn guard(State(admin): State<Arc<Admin>>, req: Request, next: Next) -> Response {
    let peer = req.extensions().get::<ConnectInfo<SocketAddr>>().map(|c| c.0.ip());
    let ok = peer.is_some_and(|ip| tailnet(ip) || (admin.allow_loopback && ip.is_loopback()));
    if !ok {
        return StatusCode::NOT_FOUND.into_response();
    }
    let mut res = next.run(req).await;
    let h = res.headers_mut();
    h.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    h.insert("x-frame-options", HeaderValue::from_static("DENY"));
    h.insert("x-content-type-options", HeaderValue::from_static("nosniff"));
    h.insert("referrer-policy", HeaderValue::from_static("no-referrer"));
    h.insert(
        "content-security-policy",
        HeaderValue::from_static("default-src 'self'; img-src 'self' data:; style-src 'self' 'unsafe-inline'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'"),
    );
    res
}

fn unavailable(e: impl std::fmt::Display) -> Failure {
    Failure::new(StatusCode::SERVICE_UNAVAILABLE, "accounts_unavailable", format!("accounts can't be reached just now ({e})"))
}

fn pool(admin: &Admin) -> Result<&deadpool_postgres::Pool, Failure> {
    admin.api.meter.as_ref().map(|m| &m.pool).ok_or_else(|| unavailable("no database"))
}

fn object(body: Bytes) -> Result<Map<String, Value>, Failure> {
    match serde_json::from_slice::<Value>(&body) {
        Ok(Value::Object(o)) => Ok(o),
        _ => Err(Failure::bad("invalid_json", "the body is a JSON object")),
    }
}

fn random_hex(n: usize) -> String {
    let mut b = vec![0u8; n];
    std::fs::File::open("/dev/urandom").and_then(|mut f| f.read_exact(&mut b)).expect("random bytes");
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn cookie(headers: &HeaderMap) -> Option<String> {
    headers.get_all(header::COOKIE).iter().filter_map(|v| v.to_str().ok()).flat_map(|v| v.split(';')).find_map(|c| c.trim().strip_prefix("ms_admin=").map(str::to_string))
}

fn set_cookie(admin: &Admin, value: &str, max_age: i64) -> (header::HeaderName, String) {
    // Secure only where the admin is reached over HTTPS (Tailscale's own certificate, say).
    let secure = if admin.url.starts_with("https://") { "; Secure" } else { "" };
    (header::SET_COOKIE, format!("ms_admin={value}; HttpOnly; SameSite=Strict; Path=/; Max-Age={max_age}{secure}"))
}

/// Who's signed in: an admin's account and address, past the second
/// factor; or why not.
struct Who {
    id: i64,
    email: String,
}

async fn signed_in(admin: &Admin, headers: &HeaderMap) -> Result<Who, Failure> {
    let nobody = || Failure::new(StatusCode::UNAUTHORIZED, "admin_sign_in", "sign in");
    let token = cookie(headers).ok_or_else(nobody)?;
    let c = pool(admin)?.get().await.map_err(unavailable)?;
    let r = c
        .query_opt(
            "SELECT a.id, a.email FROM sessions s JOIN accounts a ON a.id = s.account_id
             WHERE s.hash = $1 AND s.kind = 'admin' AND s.expires_at > now() AND s.second_factor_at IS NOT NULL AND a.admin AND NOT a.suspended",
            &[&accounts::hash(&token)],
        )
        .await
        .map_err(|e| unavailable(crate::db::said(e)))?
        .ok_or_else(nobody)?;
    Ok(Who { id: r.get(0), email: r.get(1) })
}

/// One line in the audit log.
async fn audit(admin: &Admin, who: &Who, action: &str, account: Option<i64>, detail: Value) -> Result<(), Failure> {
    let c = pool(admin)?.get().await.map_err(unavailable)?;
    c.execute("INSERT INTO admin_audit (admin_id, admin_email, action, account_id, detail) VALUES ($1, $2, $3, $4, $5)", &[&who.id, &who.email, &action, &account, &detail])
        .await
        .map_err(|e| unavailable(crate::db::said(e)))?;
    Ok(())
}

/// A sign-in link for an admin's address, mailed or returned (`msapi admin link`).
pub async fn admin_link(pool: &deadpool_postgres::Pool, email: &str, url: &str) -> Result<Option<String>, String> {
    let c = pool.get().await.map_err(|e| e.to_string())?;
    let key = crate::signup::email_key(email);
    if c.query_opt("SELECT 1 FROM accounts WHERE email_key = $1 AND admin AND NOT suspended", &[&key]).await.map_err(crate::db::said)?.is_none() {
        return Ok(None);
    }
    let token = random_hex(32);
    c.execute(
        "INSERT INTO magic_links (hash, purpose, email, email_key, expires_at) VALUES ($1, 'admin', $2, $3, now() + interval '15 minutes')",
        &[&accounts::hash(&token), &email.trim().to_lowercase(), &key],
    )
    .await
    .map_err(crate::db::said)?;
    Ok(Some(format!("{}/#t={token}", url.trim_end_matches('/'))))
}

/// POST /admin/api/login: a link to an admin's address; the same answer for any other.
async fn login(State(admin): State<Arc<Admin>>, body: Bytes) -> Result<Response, Failure> {
    let o = object(body)?;
    let email = o.get("email").and_then(Value::as_str).and_then(crate::signup::address).ok_or_else(|| Failure::bad("invalid_email", "email is an address"))?;
    let mailer = admin.api.mailer.clone().ok_or_else(|| Failure::new(StatusCode::SERVICE_UNAVAILABLE, "mail_unavailable", "no mail sender on this server: run msapi admin link EMAIL on the box"))?;
    if let Some(link) = admin_link(pool(&admin)?, &email, &admin.url).await.map_err(unavailable)? {
        let text = format!("Hi,\n\nOpen this link to sign in to MorphScreen's admin, on the tailnet:\n\n{link}\n\nIt works once, for 15 minutes.\n\nMorphScreen\n");
        mailer.send_link(&email, "MorphScreen admin sign-in", text).await.map_err(|e| Failure::new(StatusCode::SERVICE_UNAVAILABLE, "mail_unavailable", e))?;
    }
    Ok((StatusCode::ACCEPTED, Json(json!({ "sent": true }))).into_response())
}

/// POST /admin/api/verify: the link opened. A session starts, waiting for
/// its second factor: a code, or the first time a secret to set one up.
async fn verify(State(admin): State<Arc<Admin>>, body: Bytes) -> Result<Response, Failure> {
    let o = object(body)?;
    let token = o.get("token").and_then(Value::as_str).filter(|t| t.len() == 64 && t.bytes().all(|c| c.is_ascii_hexdigit())).ok_or_else(|| Failure::bad("invalid_token", "token is the 64 characters after #t="))?;
    let c = pool(&admin)?.get().await.map_err(unavailable)?;
    let link = c
        .query_opt("UPDATE magic_links SET used_at = now() WHERE hash = $1 AND purpose = 'admin' AND used_at IS NULL AND expires_at > now() RETURNING email_key", &[&accounts::hash(token)])
        .await
        .map_err(|e| unavailable(crate::db::said(e)))?
        .ok_or_else(|| Failure::new(StatusCode::GONE, "link_expired", "this link was used or has expired"))?;
    let key: String = link.get(0);
    let a = c
        .query_opt("SELECT id, email, totp_secret IS NOT NULL FROM accounts WHERE email_key = $1 AND admin AND NOT suspended", &[&key])
        .await
        .map_err(|e| unavailable(crate::db::said(e)))?
        .ok_or_else(|| Failure::new(StatusCode::GONE, "link_expired", "this link was used or has expired"))?;
    let (id, email, enrolled): (i64, String, bool) = (a.get(0), a.get(1), a.get(2));
    let session = random_hex(32);
    // The first time, a secret to set the authenticator up with, kept with the session until a code confirms it.
    let pending: Option<Vec<u8>> = (!enrolled).then(|| {
        let mut b = vec![0u8; 20];
        std::fs::File::open("/dev/urandom").and_then(|mut f| f.read_exact(&mut b)).expect("random bytes");
        b
    });
    c.execute(
        "INSERT INTO sessions (hash, account_id, kind, expires_at, totp_pending) VALUES ($1, $2, 'admin', now() + make_interval(hours => $3), $4)",
        &[&accounts::hash(&session), &id, &SESSION_HOURS, &pending],
    )
    .await
    .map_err(|e| unavailable(crate::db::said(e)))?;
    let mut out = json!({ "email": email, "second_factor": if enrolled { "code" } else { "set_up" } });
    if let Some(secret) = &pending {
        let uri = totp::uri(secret, &email);
        out["secret"] = json!(totp::base32(secret));
        out["uri"] = json!(uri);
        out["qr"] = json!(morphscreen_core::qr::encode(&uri));
    }
    Ok(([set_cookie(&admin, &session, SESSION_HOURS as i64 * 3600)], Json(out)).into_response())
}

/// POST /admin/api/totp: the second factor. The first time, the code
/// confirms the new secret and keeps it.
async fn second_factor(State(admin): State<Arc<Admin>>, headers: HeaderMap, body: Bytes) -> Result<Response, Failure> {
    let o = object(body)?;
    let given = o.get("code").and_then(Value::as_str).unwrap_or("").to_string();
    let token = cookie(&headers).ok_or_else(|| Failure::new(StatusCode::UNAUTHORIZED, "admin_sign_in", "open the sign-in link first"))?;
    let mut c = pool(&admin)?.get().await.map_err(unavailable)?;
    let t = c.transaction().await.map_err(|e| unavailable(crate::db::said(e)))?;
    let s = t
        .query_opt(
            "SELECT s.account_id, a.email, coalesce(s.totp_pending, a.totp_secret), s.totp_pending IS NOT NULL, a.totp_last FROM sessions s JOIN accounts a ON a.id = s.account_id
             WHERE s.hash = $1 AND s.kind = 'admin' AND s.expires_at > now() AND a.admin AND NOT a.suspended FOR UPDATE OF a",
            &[&accounts::hash(&token)],
        )
        .await
        .map_err(|e| unavailable(crate::db::said(e)))?
        .ok_or_else(|| Failure::new(StatusCode::UNAUTHORIZED, "admin_sign_in", "open the sign-in link first"))?;
    let (id, email, secret, setting_up, last): (i64, String, Option<Vec<u8>>, bool, Option<i64>) = (s.get(0), s.get(1), s.get(2), s.get(3), s.get(4));
    let secret = secret.ok_or_else(|| Failure::new(StatusCode::UNAUTHORIZED, "admin_sign_in", "open the sign-in link first"))?;
    let now = crate::meter::now_secs() as u64;
    let step = totp::check(&secret, &given, now, if setting_up { None } else { last.map(|l| l as u64) })
        .ok_or_else(|| Failure::new(StatusCode::UNAUTHORIZED, "admin_code_wrong", "that code isn't the one the authenticator shows now"))?;
    if setting_up {
        t.execute("UPDATE accounts SET totp_secret = $2 WHERE id = $1", &[&id, &secret]).await.map_err(|e| unavailable(crate::db::said(e)))?;
    }
    t.execute("UPDATE accounts SET totp_last = $2 WHERE id = $1", &[&id, &(step as i64)]).await.map_err(|e| unavailable(crate::db::said(e)))?;
    t.execute("UPDATE sessions SET second_factor_at = now(), totp_pending = NULL WHERE hash = $1", &[&accounts::hash(&token)]).await.map_err(|e| unavailable(crate::db::said(e)))?;
    t.execute(
        "INSERT INTO admin_audit (admin_id, admin_email, action, detail) VALUES ($1, $2, 'sign_in', $3)",
        &[&id, &email, &json!({ "second_factor": if setting_up { "set up" } else { "code" } })],
    )
    .await
    .map_err(|e| unavailable(crate::db::said(e)))?;
    t.commit().await.map_err(|e| unavailable(crate::db::said(e)))?;
    Ok(Json(json!({ "email": email })).into_response())
}

async fn logout(State(admin): State<Arc<Admin>>, headers: HeaderMap) -> Result<Response, Failure> {
    if let Some(token) = cookie(&headers) {
        let c = pool(&admin)?.get().await.map_err(unavailable)?;
        c.execute("DELETE FROM sessions WHERE hash = $1 AND kind = 'admin'", &[&accounts::hash(&token)]).await.map_err(|e| unavailable(crate::db::said(e)))?;
    }
    Ok(([set_cookie(&admin, "", 0)], Json(json!({ "signed_out": true }))).into_response())
}

async fn me(State(admin): State<Arc<Admin>>, headers: HeaderMap) -> Result<Response, Failure> {
    let who = signed_in(&admin, &headers).await?;
    Ok(Json(json!({ "email": who.email })).into_response())
}

/// GET /admin/api/accounts: every sign-up, newest first, with where it came
/// from, its first key and call, its plan and this month's calls.
async fn accounts_list(State(admin): State<Arc<Admin>>, headers: HeaderMap, Query(q): Query<HashMap<String, String>>) -> Result<Response, Failure> {
    let who = signed_in(&admin, &headers).await?;
    let text = q.get("q").map(|s| s.trim().to_lowercase()).unwrap_or_default();
    let plan = q.get("plan").cloned().unwrap_or_default();
    let status = q.get("status").cloned().unwrap_or_default();
    let page: i64 = q.get("page").and_then(|p| p.parse().ok()).filter(|p| *p >= 1).unwrap_or(1);
    audit(&admin, &who, "view_accounts", None, json!({ "q": text, "plan": plan, "status": status, "page": page })).await?;
    let c = pool(&admin)?.get().await.map_err(unavailable)?;
    let rows = c
        .query(
            "SELECT a.id, a.email, a.created_at::text, a.plan, a.yearly, a.suspended, a.verified_at IS NOT NULL, a.consent, a.included_off, a.admin, a.bonus_calls,
                    e.country, coalesce(e.props, '{}'),
                    (SELECT k.prefix FROM api_keys k JOIN projects p ON p.id = k.project_id WHERE p.account_id = a.id ORDER BY k.created_at LIMIT 1),
                    (SELECT min(c.at)::text FROM calls c WHERE c.account_id = a.id AND c.endpoint <> 'render'),
                    (SELECT coalesce(sum(u.calls), 0)::bigint FROM usage_daily u WHERE u.account_id = a.id AND u.day >= date_trunc('month', now() AT TIME ZONE 'utc')::date),
                    count(*) OVER ()
             FROM accounts a
             LEFT JOIN LATERAL (SELECT country, props FROM events WHERE account_id = a.id AND name = 'signed_up' ORDER BY at LIMIT 1) e ON true
             WHERE ($1 = '' OR strpos(a.email, $1) > 0)
               AND ($2 = '' OR a.plan = $2)
               AND ($3 = '' OR ($3 = 'verified' AND a.verified_at IS NOT NULL) OR ($3 = 'unverified' AND a.verified_at IS NULL)
                    OR ($3 = 'suspended' AND a.suspended) OR ($3 = 'shared_device' AND a.included_off) OR ($3 = 'admin' AND a.admin))
             ORDER BY a.created_at DESC, a.id DESC LIMIT $4 OFFSET $5",
            &[&text, &plan, &status, &PAGE, &((page - 1) * PAGE)],
        )
        .await
        .map_err(|e| unavailable(crate::db::said(e)))?;
    let total: i64 = rows.first().map_or(0, |r| r.get(16));
    let list: Vec<Value> = rows
        .iter()
        .map(|r| {
            json!({
                "id": r.get::<_, i64>(0), "email": r.get::<_, String>(1), "created_at": r.get::<_, String>(2), "plan": r.get::<_, String>(3),
                "yearly": r.get::<_, bool>(4), "suspended": r.get::<_, bool>(5), "verified": r.get::<_, bool>(6), "consent": r.get::<_, Option<String>>(7),
                "shared_device": r.get::<_, bool>(8), "admin": r.get::<_, bool>(9), "bonus_calls": r.get::<_, i32>(10),
                "country": r.get::<_, Option<String>>(11), "source": r.get::<_, Value>(12), "first_key": r.get::<_, Option<String>>(13),
                "first_call": r.get::<_, Option<String>>(14), "month_calls": r.get::<_, i64>(15),
            })
        })
        .collect();
    Ok(Json(json!({ "accounts": list, "total": total, "page": page, "per_page": PAGE })).into_response())
}

/// Everything an account holds, as the admin shows it and an export gives it.
async fn holdings(c: &deadpool_postgres::Object, id: i64, all_calls: bool) -> Result<Value, Failure> {
    let db = |e: tokio_postgres::Error| unavailable(crate::db::said(e));
    let a = c
        .query_opt(
            "SELECT id, email, created_at::text, plan, yearly, suspended, verified_at::text, consent, consented_at::text, included_off, admin, bonus_calls, device IS NOT NULL,
                    (SELECT count(*) FROM accounts o WHERE o.device = accounts.device AND o.id <> accounts.id), plan_by
             FROM accounts WHERE id = $1",
            &[&id],
        )
        .await
        .map_err(db)?
        .ok_or_else(|| Failure::new(StatusCode::NOT_FOUND, "not_found", "no such account"))?;
    let projects: Vec<Value> = c
        .query(
            "SELECT p.id, p.name, p.debug_logs, p.created_at::text,
                    coalesce(json_agg(json_build_object('prefix', k.prefix, 'created_at', k.created_at, 'last_used', k.last_used, 'revoked_at', k.revoked_at) ORDER BY k.created_at) FILTER (WHERE k.id IS NOT NULL), '[]')
             FROM projects p LEFT JOIN api_keys k ON k.project_id = p.id WHERE p.account_id = $1 GROUP BY p.id ORDER BY p.created_at",
            &[&id],
        )
        .await
        .map_err(db)?
        .iter()
        .map(|r| json!({ "id": r.get::<_, i64>(0), "name": r.get::<_, String>(1), "debug_logs": r.get::<_, bool>(2), "created_at": r.get::<_, String>(3), "keys": r.get::<_, Value>(4) }))
        .collect();
    let usage: Vec<Value> = c
        .query("SELECT day::text, calls, renders, included FROM usage_daily WHERE account_id = $1 ORDER BY day DESC LIMIT 62", &[&id])
        .await
        .map_err(db)?
        .iter()
        .map(|r| json!({ "day": r.get::<_, String>(0), "calls": r.get::<_, i32>(1), "renders": r.get::<_, i32>(2), "included": r.get::<_, i32>(3) }))
        .collect();
    let limit: i64 = if all_calls { i64::MAX } else { 20 };
    let calls: Vec<Value> = c
        .query(
            "SELECT at::text, endpoint, model, outcome, counted, ms, first_ms, valid, repaired, answered_by, ours, cost FROM calls WHERE account_id = $1 ORDER BY at DESC LIMIT $2",
            &[&id, &limit],
        )
        .await
        .map_err(db)?
        .iter()
        .map(|r| {
            json!({ "at": r.get::<_, String>(0), "endpoint": r.get::<_, String>(1), "model": r.get::<_, String>(2), "outcome": r.get::<_, String>(3), "counted": r.get::<_, bool>(4),
                    "ms": r.get::<_, i32>(5), "first_ms": r.get::<_, Option<i32>>(6), "valid": r.get::<_, Option<bool>>(7), "repaired": r.get::<_, Option<bool>>(8),
                    "answered_by": r.get::<_, Option<String>>(9), "ours": r.get::<_, bool>(10), "cost": r.get::<_, Option<f64>>(11) })
        })
        .collect();
    let events: Vec<Value> = c
        .query("SELECT at::text, name, country, props FROM events WHERE account_id = $1 ORDER BY at DESC", &[&id])
        .await
        .map_err(db)?
        .iter()
        .map(|r| json!({ "at": r.get::<_, String>(0), "name": r.get::<_, String>(1), "country": r.get::<_, Option<String>>(2), "props": r.get::<_, Value>(3) }))
        .collect();
    let notes: Vec<Value> = c
        .query("SELECT at::text, by_email, text FROM notes WHERE account_id = $1 ORDER BY at DESC", &[&id])
        .await
        .map_err(db)?
        .iter()
        .map(|r| json!({ "at": r.get::<_, String>(0), "by": r.get::<_, String>(1), "text": r.get::<_, String>(2) }))
        .collect();
    let u = accounts::usage_with(c, id).await.map_err(unavailable)?;
    // Its payments, each with what's been refunded of it, newest first.
    let payments: Vec<Value> = c
        .query("SELECT id, amount, currency, refunded, at::text, subscription_id FROM payments WHERE account_id = $1 ORDER BY at DESC", &[&id])
        .await
        .map_err(db)?
        .iter()
        .map(|r| json!({ "id": r.get::<_, String>(0), "amount": r.get::<_, i64>(1), "currency": r.get::<_, String>(2), "refunded": r.get::<_, i64>(3), "at": r.get::<_, String>(4), "subscription": r.get::<_, Option<String>>(5) }))
        .collect();
    // The newest subscription, so a plan isn't changed without knowing what Dodo charges.
    let subscription = c
        .query_opt("SELECT id, plan, yearly, status, current_end::text, currency, ends_at::text, next_plan FROM subscriptions WHERE account_id = $1 ORDER BY created_at DESC LIMIT 1", &[&id])
        .await
        .map_err(db)?
        .map(|r| {
            json!({
                "id": r.get::<_, String>(0), "plan": r.get::<_, String>(1), "yearly": r.get::<_, bool>(2), "status": r.get::<_, String>(3), "current_end": r.get::<_, Option<String>>(4),
                "currency": r.get::<_, String>(5), "ends_at": r.get::<_, Option<String>>(6), "next_plan": r.get::<_, Option<String>>(7),
            })
        });
    Ok(json!({
        "account": {
            "id": a.get::<_, i64>(0), "email": a.get::<_, String>(1), "created_at": a.get::<_, String>(2), "plan": a.get::<_, String>(3), "yearly": a.get::<_, bool>(4),
            "suspended": a.get::<_, bool>(5), "verified_at": a.get::<_, Option<String>>(6), "consent": a.get::<_, Option<String>>(7), "consented_at": a.get::<_, Option<String>>(8),
            "shared_device": a.get::<_, bool>(9), "admin": a.get::<_, bool>(10), "bonus_calls": a.get::<_, i32>(11), "device_known": a.get::<_, bool>(12),
            "same_device_accounts": a.get::<_, i64>(13), "plan_by": a.get::<_, String>(14),
        },
        "this_month": { "calls": u.month_calls, "today": u.today_calls, "renders": u.month_renders, "on_our_key": u.month_included },
        "subscription": subscription, "payments": payments,
        "projects": projects, "usage": usage, "calls": calls, "events": events, "notes": notes,
    }))
}

fn id_of(id: &str) -> Result<i64, Failure> {
    id.parse().map_err(|_| Failure::new(StatusCode::NOT_FOUND, "not_found", "no such account"))
}

async fn account(State(admin): State<Arc<Admin>>, headers: HeaderMap, Path(id): Path<String>) -> Result<Response, Failure> {
    let who = signed_in(&admin, &headers).await?;
    let id = id_of(&id)?;
    audit(&admin, &who, "view_account", Some(id), json!({})).await?;
    let c = pool(&admin)?.get().await.map_err(unavailable)?;
    Ok(Json(holdings(&c, id, false).await?).into_response())
}

/// GET /admin/api/accounts/{id}/export: everything the account holds, every call's line included.
async fn export(State(admin): State<Arc<Admin>>, headers: HeaderMap, Path(id): Path<String>) -> Result<Response, Failure> {
    let who = signed_in(&admin, &headers).await?;
    let id = id_of(&id)?;
    audit(&admin, &who, "export", Some(id), json!({})).await?;
    let c = pool(&admin)?.get().await.map_err(unavailable)?;
    let body = holdings(&c, id, true).await?;
    Ok(([(header::CONTENT_DISPOSITION, format!("attachment; filename=\"morphscreen-account-{id}.json\""))], Json(body)).into_response())
}

async fn email_of(admin: &Admin, id: i64) -> Result<String, Failure> {
    let c = pool(admin)?.get().await.map_err(unavailable)?;
    c.query_opt("SELECT email FROM accounts WHERE id = $1", &[&id])
        .await
        .map_err(|e| unavailable(crate::db::said(e)))?
        .map(|r| r.get(0))
        .ok_or_else(|| Failure::new(StatusCode::NOT_FOUND, "not_found", "no such account"))
}

/// POST /admin/api/accounts/{id}/suspend: the account stopped, or let go
/// on. A suspended account can't call the API or open the dashboard, so it
/// couldn't cancel its own plan: suspending cancels its subscription at once
/// and puts it on free. Restoring doesn't bring a plan back; the customer
/// subscribes again.
async fn suspend(State(admin): State<Arc<Admin>>, headers: HeaderMap, Path(id): Path<String>, body: Bytes) -> Result<Response, Failure> {
    let who = signed_in(&admin, &headers).await?;
    let id = id_of(&id)?;
    let on = object(body)?.get("suspended").and_then(Value::as_bool).ok_or_else(|| Failure::bad("invalid_input", "suspended is true or false"))?;
    let email = email_of(&admin, id).await?;
    let pool = pool(&admin)?;
    let mut billing = "none";
    if on {
        if let Some(b) = &admin.api.billing {
            let n = b.cancel_now(pool, id).await.map_err(|e| Failure::new(StatusCode::BAD_GATEWAY, "billing_unavailable", format!("its subscription couldn't be cancelled, so it wasn't suspended: {e}")))?;
            if n > 0 {
                billing = "cancelled";
                free(pool, id).await?;
            }
        }
    }
    accounts::set_suspended(pool, &email, on, "admin").await.map_err(unavailable)?;
    audit(&admin, &who, if on { "suspend" } else { "restore" }, Some(id), json!({ "subscription": billing })).await?;
    Ok(Json(json!({ "suspended": on, "subscription": billing })).into_response())
}

/// The account on the free plan, nobody's (its subscription just cancelled).
async fn free(pool: &deadpool_postgres::Pool, id: i64) -> Result<(), Failure> {
    let mut c = pool.get().await.map_err(unavailable)?;
    let t = c.transaction().await.map_err(|e| unavailable(crate::db::said(e)))?;
    accounts::set_plan_tx(&t, id, "free", false, "admin", "signup").await.map_err(unavailable)?;
    t.commit().await.map_err(|e| unavailable(crate::db::said(e)))
}

/// POST /admin/api/accounts/{id}/plan: the account's plan, and its billing
/// with it. An account paying through Dodo has its subscription cancelled
/// at once for free, or moved to the plan given (charged as that plan from
/// now); without one, a plan given here isn't billed (a plan given free).
/// Before 2026-10-27 only the plan changed, and the subscription kept
/// charging and put the plan back at its next renewal.
async fn plan(State(admin): State<Arc<Admin>>, headers: HeaderMap, Path(id): Path<String>, body: Bytes) -> Result<Response, Failure> {
    let who = signed_in(&admin, &headers).await?;
    let id = id_of(&id)?;
    let o = object(body)?;
    let chosen = o.get("plan").and_then(Value::as_str).and_then(crate::plans::plan).ok_or_else(|| Failure::bad("invalid_input", "plan is free, build or scale"))?;
    let yearly = o.get("yearly").and_then(Value::as_bool).unwrap_or(false) && chosen.name != "free";
    email_of(&admin, id).await?;
    let pool = pool(&admin)?;
    let mut billing = "none";
    if let Some(b) = &admin.api.billing {
        if chosen.name == "free" {
            let n = b.cancel_now(pool, id).await.map_err(|e| Failure::new(StatusCode::BAD_GATEWAY, "billing_unavailable", format!("its subscription couldn't be cancelled, so the plan wasn't changed: {e}")))?;
            if n > 0 {
                billing = "cancelled";
            }
        } else if b.change_now(pool, id, chosen, yearly).await?.is_some() {
            billing = "changed";
        }
    }
    // What carries the plan from now: the subscription it was moved on, or the admin's word.
    let source = match (billing, chosen.name) {
        ("changed", _) => "billing",
        (_, "free") => "signup",
        _ => "admin",
    };
    let mut c = pool.get().await.map_err(unavailable)?;
    let t = c.transaction().await.map_err(|e| unavailable(crate::db::said(e)))?;
    accounts::set_plan_tx(&t, id, chosen.name, yearly, "admin", source).await.map_err(unavailable)?;
    t.commit().await.map_err(|e| unavailable(crate::db::said(e)))?;
    audit(&admin, &who, "plan", Some(id), json!({ "plan": chosen.name, "yearly": yearly, "subscription": billing })).await?;
    Ok(Json(json!({ "plan": chosen.name, "yearly": yearly, "subscription": billing })).into_response())
}

/// POST /admin/api/accounts/{id}/bonus: calls a month on top of the plan's.
async fn bonus(State(admin): State<Arc<Admin>>, headers: HeaderMap, Path(id): Path<String>, body: Bytes) -> Result<Response, Failure> {
    let who = signed_in(&admin, &headers).await?;
    let id = id_of(&id)?;
    let calls = object(body)?.get("calls").and_then(Value::as_i64).filter(|n| (0..=10_000_000).contains(n)).ok_or_else(|| Failure::bad("invalid_input", "calls is a number from 0 to 10,000,000"))?;
    let c = pool(&admin)?.get().await.map_err(unavailable)?;
    let n = c.execute("UPDATE accounts SET bonus_calls = $2 WHERE id = $1", &[&id, &(calls as i32)]).await.map_err(|e| unavailable(crate::db::said(e)))?;
    if n == 0 {
        return Err(Failure::new(StatusCode::NOT_FOUND, "not_found", "no such account"));
    }
    audit(&admin, &who, "bonus", Some(id), json!({ "calls": calls })).await?;
    Ok(Json(json!({ "bonus_calls": calls })).into_response())
}

/// POST /admin/api/accounts/{id}/resend: a sign-in link to the account's address.
async fn resend(State(admin): State<Arc<Admin>>, headers: HeaderMap, Path(id): Path<String>) -> Result<Response, Failure> {
    let who = signed_in(&admin, &headers).await?;
    let id = id_of(&id)?;
    let email = email_of(&admin, id).await?;
    let mailer = admin.api.mailer.clone().ok_or_else(|| Failure::new(StatusCode::SERVICE_UNAVAILABLE, "mail_unavailable", "no mail sender on this server"))?;
    let token = random_hex(32);
    let c = pool(&admin)?.get().await.map_err(unavailable)?;
    c.execute(
        "INSERT INTO magic_links (hash, purpose, email, email_key, expires_at) VALUES ($1, 'signin', $2, $3, now() + interval '15 minutes')",
        &[&accounts::hash(&token), &email, &crate::signup::email_key(&email)],
    )
    .await
    .map_err(|e| unavailable(crate::db::said(e)))?;
    let link = format!("{}/verify#t={token}", admin.api.signup.app_url);
    let text = format!("Hi,\n\nOpen this link to sign in to MorphScreen:\n\n{link}\n\nIt works once, for 15 minutes.\n\nMorphScreen\n");
    mailer.send_link(&email, "Your MorphScreen sign-in link", text).await.map_err(|e| Failure::new(StatusCode::SERVICE_UNAVAILABLE, "mail_unavailable", e))?;
    audit(&admin, &who, "resend_link", Some(id), json!({})).await?;
    Ok(Json(json!({ "sent": true })).into_response())
}

async fn note(State(admin): State<Arc<Admin>>, headers: HeaderMap, Path(id): Path<String>, body: Bytes) -> Result<Response, Failure> {
    let who = signed_in(&admin, &headers).await?;
    let id = id_of(&id)?;
    let text = object(body)?.get("text").and_then(Value::as_str).map(str::trim).filter(|t| !t.is_empty() && t.chars().count() <= 4000).map(str::to_string).ok_or_else(|| Failure::bad("invalid_input", "text is the note, up to 4,000 characters"))?;
    let c = pool(&admin)?.get().await.map_err(unavailable)?;
    c.execute("INSERT INTO notes (account_id, by_email, text) VALUES ($1, $2, $3)", &[&id, &who.email, &text]).await.map_err(|_| Failure::new(StatusCode::NOT_FOUND, "not_found", "no such account"))?;
    audit(&admin, &who, "note", Some(id), json!({})).await?;
    Ok(Json(json!({ "noted": true })).into_response())
}

/// DELETE /admin/api/accounts/{id}: the account and everything it holds, as
/// a deletion request does.
async fn delete_account(State(admin): State<Arc<Admin>>, headers: HeaderMap, Path(id): Path<String>) -> Result<Response, Failure> {
    let who = signed_in(&admin, &headers).await?;
    let id = id_of(&id)?;
    if id == who.id {
        return Err(Failure::bad("invalid_input", "an admin doesn't delete their own account here"));
    }
    // A paid plan stops being charged before the account goes.
    if let Some(b) = &admin.api.billing {
        b.cancel_now(pool(&admin)?, id).await.map_err(|e| Failure::new(StatusCode::BAD_GATEWAY, "billing_unavailable", format!("its subscription couldn't be cancelled, so nothing was deleted: {e}")))?;
    }
    let mut c = pool(&admin)?.get().await.map_err(unavailable)?;
    let t = c.transaction().await.map_err(|e| unavailable(crate::db::said(e)))?;
    let key: String = t
        .query_opt("DELETE FROM accounts WHERE id = $1 RETURNING email_key", &[&id])
        .await
        .map_err(|e| unavailable(crate::db::said(e)))?
        .ok_or_else(|| Failure::new(StatusCode::NOT_FOUND, "not_found", "no such account"))?
        .get(0);
    t.execute("DELETE FROM magic_links WHERE email_key = $1", &[&key]).await.map_err(|e| unavailable(crate::db::said(e)))?;
    t.execute("INSERT INTO admin_audit (admin_id, admin_email, action, account_id) VALUES ($1, $2, 'delete', $3)", &[&who.id, &who.email, &id]).await.map_err(|e| unavailable(crate::db::said(e)))?;
    t.commit().await.map_err(|e| unavailable(crate::db::said(e)))?;
    Ok(Json(json!({ "deleted": true })).into_response())
}

/// POST /admin/api/accounts/{id}/refund: one of the account's payments
/// refunded, all of it or `amount` of it, and with `cancel` its plan ended
/// at once too (a refund on its own leaves the plan running and charging);
/// Dodo's webhook records the refund when it's processed.
async fn refund(State(admin): State<Arc<Admin>>, headers: HeaderMap, Path(id): Path<String>, body: Bytes) -> Result<Response, Failure> {
    let who = signed_in(&admin, &headers).await?;
    let id = id_of(&id)?;
    let o = object(body)?;
    let payment = o.get("payment").and_then(Value::as_str).unwrap_or("").to_string();
    let amount = o.get("amount").and_then(Value::as_i64).filter(|a| *a > 0);
    let cancel = o.get("cancel").and_then(Value::as_bool).unwrap_or(false);
    let b = admin.api.billing.clone().ok_or_else(|| Failure::new(StatusCode::SERVICE_UNAVAILABLE, "billing_closed", "billing isn't open on this server"))?;
    let c = pool(&admin)?.get().await.map_err(unavailable)?;
    if c.query_opt("SELECT 1 FROM payments WHERE id = $1 AND account_id = $2", &[&payment, &id]).await.map_err(|e| unavailable(crate::db::said(e)))?.is_none() {
        return Err(Failure::bad("invalid_input", "payment is one of this account's payments (pay_...)"));
    }
    let r = b.refund(pool(&admin)?, &payment, amount).await.map_err(|e| Failure::new(StatusCode::BAD_GATEWAY, "billing_unavailable", format!("Dodo Payments: {e}")))?;
    let mut cancelled = false;
    if cancel {
        let n = b.cancel_now(pool(&admin)?, id).await.map_err(|e| Failure::new(StatusCode::BAD_GATEWAY, "billing_unavailable", format!("refunded, but its subscription couldn't be cancelled: {e}")))?;
        cancelled = n > 0;
        if cancelled {
            free(pool(&admin)?, id).await?;
        }
    }
    audit(&admin, &who, "refund", Some(id), json!({ "payment": payment, "amount": amount, "refund": r["refund_id"], "cancelled": cancelled })).await?;
    Ok(Json(json!({ "refund": r["refund_id"], "status": r["status"], "cancelled": cancelled })).into_response())
}

async fn audit_log(State(admin): State<Arc<Admin>>, headers: HeaderMap, Query(q): Query<HashMap<String, String>>) -> Result<Response, Failure> {
    let who = signed_in(&admin, &headers).await?;
    let page: i64 = q.get("page").and_then(|p| p.parse().ok()).filter(|p| *p >= 1).unwrap_or(1);
    audit(&admin, &who, "view_audit", None, json!({ "page": page })).await?;
    let c = pool(&admin)?.get().await.map_err(unavailable)?;
    let rows = c
        .query("SELECT at::text, admin_email, action, account_id, detail, count(*) OVER () FROM admin_audit ORDER BY id DESC LIMIT $1 OFFSET $2", &[&PAGE, &((page - 1) * PAGE)])
        .await
        .map_err(|e| unavailable(crate::db::said(e)))?;
    let total: i64 = rows.first().map_or(0, |r| r.get(5));
    let lines: Vec<Value> = rows
        .iter()
        .map(|r| json!({ "at": r.get::<_, String>(0), "admin": r.get::<_, String>(1), "action": r.get::<_, String>(2), "account": r.get::<_, Option<i64>>(3), "detail": r.get::<_, Value>(4) }))
        .collect();
    Ok(Json(json!({ "audit": lines, "total": total, "page": page, "per_page": PAGE })).into_response())
}

/// GET /admin/api/analytics: each number the tracking plan defines, run by
/// its own query in a read-only transaction; one that fails says why
/// without stopping the rest.
async fn analytics(State(admin): State<Arc<Admin>>, headers: HeaderMap) -> Result<Response, Failure> {
    let who = signed_in(&admin, &headers).await?;
    audit(&admin, &who, "view_analytics", None, json!({})).await?;
    let mut c = pool(&admin)?.get().await.map_err(unavailable)?;
    let t = c.build_transaction().read_only(true).start().await.map_err(|e| unavailable(crate::db::said(e)))?;
    t.execute("SET LOCAL statement_timeout = '10s'", &[]).await.map_err(|e| unavailable(crate::db::said(e)))?;
    let mut out = Vec::new();
    for n in crate::analytics::numbers() {
        // A failed query ends the transaction, so each runs past a savepoint.
        t.execute("SAVEPOINT number", &[]).await.map_err(|e| unavailable(crate::db::said(e)))?;
        match crate::analytics::run(&t, &n).await {
            Ok(v) => out.push(v),
            Err(e) => {
                t.execute("ROLLBACK TO SAVEPOINT number", &[]).await.map_err(|e| unavailable(crate::db::said(e)))?;
                out.push(json!({ "section": n.section, "title": n.title, "definition": n.definition, "error": e }));
            }
        }
    }
    t.commit().await.map_err(|e| unavailable(crate::db::said(e)))?;
    Ok(([(header::CACHE_CONTROL, "no-store")], Json(json!({ "numbers": out, "at": crate::meter::now_secs() }))).into_response())
}

/// The admin's page: its files, or index.html for any path it routes itself.
async fn page(State(admin): State<Arc<Admin>>, req: Request) -> Response {
    let path = req.uri().path().trim_start_matches('/');
    if path.starts_with("admin/api") {
        return Failure::new(StatusCode::NOT_FOUND, "not_found", "no such route").into_response();
    }
    let safe = !path.split('/').any(|p| p == ".." || p.starts_with('.')) && !path.contains('\\');
    let file = if path.is_empty() || !safe { admin.dir.join("index.html") } else { admin.dir.join(path) };
    let file = if file.is_file() { file } else { admin.dir.join("index.html") };
    let Ok(bytes) = std::fs::read(&file) else { return (StatusCode::NOT_FOUND, "the admin page isn't built here").into_response() };
    let kind = match file.extension().and_then(|e| e.to_str()) {
        Some("html") => "text/html; charset=utf-8",
        Some("js") => "text/javascript",
        Some("css") => "text/css",
        Some("svg") => "image/svg+xml",
        Some("woff2") => "font/woff2",
        Some("png") => "image/png",
        _ => "application/octet-stream",
    };
    ([(header::CONTENT_TYPE, kind)], bytes).into_response()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_tailnet_and_nothing_else() {
        let ip = |s: &str| s.parse::<IpAddr>().unwrap();
        for yes in ["100.64.0.1", "100.73.64.48", "100.127.255.254", "fd7a:115c:a1e0::1", "::ffff:100.100.1.1"] {
            assert!(tailnet(ip(yes)), "{yes}");
        }
        for no in ["100.63.255.255", "100.128.0.1", "10.89.0.1", "192.168.1.5", "127.0.0.1", "8.8.8.8", "fd7a:115c:a1e1::1", "::1"] {
            assert!(!tailnet(ip(no)), "{no}");
        }
    }

    #[test]
    fn the_admin_cookie_is_read_from_among_others() {
        let mut h = HeaderMap::new();
        h.insert(header::COOKIE, "a=1; ms_admin=abc123; ms_session=x".parse().unwrap());
        assert_eq!(cookie(&h).as_deref(), Some("abc123"));
        assert_eq!(cookie(&HeaderMap::new()), None);
    }
}

/// Grants or takes away the admin role (msapi admin role EMAIL on|off).
pub async fn set_role(pool: &deadpool_postgres::Pool, email: &str, on: bool) -> Result<u64, String> {
    let c = pool.get().await.map_err(|e| e.to_string())?;
    let n = c.execute("UPDATE accounts SET admin = $2 WHERE email_key = $1", &[&crate::signup::email_key(email), &on]).await.map_err(crate::db::said)?;
    if !on {
        c.execute("DELETE FROM sessions s USING accounts a WHERE a.id = s.account_id AND a.email_key = $1 AND s.kind = 'admin'", &[&crate::signup::email_key(email)]).await.map_err(crate::db::said)?;
    }
    Ok(n)
}

/// A lost authenticator: the next sign-in sets one up again (msapi admin totp-reset EMAIL).
pub async fn reset_totp(pool: &deadpool_postgres::Pool, email: &str) -> Result<u64, String> {
    let c = pool.get().await.map_err(|e| e.to_string())?;
    c.execute("UPDATE accounts SET totp_secret = NULL, totp_last = NULL WHERE email_key = $1", &[&crate::signup::email_key(email)]).await.map_err(crate::db::said)
}
