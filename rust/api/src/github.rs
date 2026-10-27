//! Signing in with GitHub (decided 2026-10-26: a magic link or GitHub, no
//! other provider). The page sends what a sign-up by mail sends (Turnstile's
//! token, the consent, the device, where it came from) and gets GitHub's
//! page to go to; GitHub sends the browser back with a code. The account is
//! the one linked to that GitHub account, else the one at its verified
//! primary address (linked from then on), else a new one under sign-up's
//! rules. The callback is on the dashboard's own host (MORPHSCREEN_APP_URL,
//! which sends /v1 here), so the session is the dashboard's cookie, and a
//! state cookie ties the return to the browser that left.
//!
//!   POST /v1/signin/github           {consent, turnstile, device, from}   {url}: GitHub's page
//!   GET  /v1/signin/github/callback  ?code&state                          the session, then the dashboard

use crate::signup::{self, address, disposable, email_key, field, hex, object, random, unavailable};
use crate::{accounts, Api, Client, Failure};
use axum::body::Bytes;
use axum::extract::{Query, State};
use axum::http::{header, HeaderMap, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::{Extension, Json};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::net::IpAddr;
use std::sync::Arc;

/// How long a sign-in may stay at GitHub.
const STATE_MINUTES: i32 = 10;
const STATE_COOKIE: &str = "ms_github";

pub struct GitHub {
    pub client_id: String,
    client_secret: String,
    /// github.com and api.github.com, or a test's stand-in.
    pub web: String,
    pub api: String,
    http: reqwest::Client,
}

impl GitHub {
    pub fn new(client_id: &str, client_secret: &str, web: &str, api: &str) -> GitHub {
        GitHub {
            client_id: client_id.into(),
            client_secret: client_secret.into(),
            web: web.trim_end_matches('/').into(),
            api: api.trim_end_matches('/').into(),
            http: reqwest::Client::builder().timeout(std::time::Duration::from_secs(10)).build().expect("HTTP client"),
        }
    }

    /// From MORPHSCREEN_GITHUB_CLIENT_ID and _CLIENT_SECRET (an OAuth app's;
    /// _URL and _API_URL for a stand-in); None until both are set.
    pub fn from_env() -> Option<GitHub> {
        let var = |n: &str| std::env::var(n).ok().map(|v| v.trim().to_string()).filter(|v| !v.is_empty());
        let (id, secret) = (var("MORPHSCREEN_GITHUB_CLIENT_ID")?, var("MORPHSCREEN_GITHUB_CLIENT_SECRET")?);
        Some(GitHub::new(&id, &secret, &var("MORPHSCREEN_GITHUB_URL").unwrap_or_else(|| "https://github.com".into()), &var("MORPHSCREEN_GITHUB_API_URL").unwrap_or_else(|| "https://api.github.com".into())))
    }

    /// The GitHub account a code is for: its id, and its primary address when GitHub verified it.
    async fn who(&self, code: &str, redirect: &str) -> Result<(i64, Option<String>), String> {
        let v: Value = self
            .http
            .post(format!("{}/login/oauth/access_token", self.web))
            .header(header::ACCEPT, "application/json")
            .form(&[("client_id", self.client_id.as_str()), ("client_secret", self.client_secret.as_str()), ("code", code), ("redirect_uri", redirect)])
            .send()
            .await
            .map_err(|e| e.to_string())?
            .json()
            .await
            .map_err(|e| e.to_string())?;
        let token = v["access_token"].as_str().ok_or_else(|| format!("GitHub turned the code down: {}", v["error"].as_str().unwrap_or("no token")))?;
        let get = |path: &str| {
            self.http.get(format!("{}{path}", self.api)).bearer_auth(token).header(header::USER_AGENT, "MorphScreen").header(header::ACCEPT, "application/vnd.github+json").header("X-GitHub-Api-Version", "2022-11-28").send()
        };
        let user: Value = get("/user").await.and_then(|r| r.error_for_status()).map_err(|e| e.to_string())?.json().await.map_err(|e| e.to_string())?;
        let id = user["id"].as_i64().ok_or("GitHub sent no user id")?;
        let emails: Value = get("/user/emails").await.and_then(|r| r.error_for_status()).map_err(|e| e.to_string())?.json().await.map_err(|e| e.to_string())?;
        let email = emails.as_array().into_iter().flatten().find(|e| e["primary"] == json!(true) && e["verified"] == json!(true)).and_then(|e| e["email"].as_str()).map(str::to_string);
        Ok((id, email))
    }
}

fn closed() -> Failure {
    Failure::new(StatusCode::SERVICE_UNAVAILABLE, "github_closed", "signing in with GitHub isn't set up on this server")
}

fn callback_url(api: &Api) -> String {
    format!("{}/v1/signin/github/callback", api.signup.app_url)
}

/// POST /v1/signin/github: GitHub's page to sign in on, after sign-up's checks.
pub async fn start(State(api): State<Arc<Api>>, Extension(Client(ip)): Extension<Client>, body: Result<Bytes, axum::extract::rejection::BytesRejection>) -> Result<Response, Failure> {
    let gh = api.github.as_ref().ok_or_else(closed)?;
    if api.meter.is_none() || api.signup.turnstile.is_none() {
        return Err(signup::closed());
    }
    let o = object(body)?;
    let consent = field(&o, "consent", 40).ok_or_else(|| Failure::bad("consent_required", "consent is the version of the terms and privacy notice agreed to"))?.to_string();
    signup::gate(&api, &o, ip).await?;
    let props = signup::sign_up_props(&api, &o, ip, consent).await?;
    let state = hex(&random(32));
    let pool = &api.meter.as_ref().ok_or_else(signup::closed)?.pool;
    let c = pool.get().await.map_err(|e| unavailable(e.to_string()))?;
    c.execute("INSERT INTO oauth_states (hash, props, expires_at) VALUES ($1, $2, now() + make_interval(mins => $3))", &[&accounts::hash(&state), &props, &STATE_MINUTES])
        .await
        .map_err(|e| unavailable(crate::db::said(e)))?;
    let redirect = callback_url(&api);
    let url = reqwest::Url::parse_with_params(&format!("{}/login/oauth/authorize", gh.web), &[("client_id", gh.client_id.as_str()), ("redirect_uri", redirect.as_str()), ("scope", "user:email"), ("state", state.as_str())])
        .map_err(|e| Failure::new(StatusCode::INTERNAL_SERVER_ERROR, "github_closed", e.to_string()))?;
    let cookie = format!("{STATE_COOKIE}={state}; HttpOnly; Secure; SameSite=Lax; Path=/v1/signin/github; Max-Age={}", STATE_MINUTES * 60);
    Ok(([(header::SET_COOKIE, cookie), (header::CACHE_CONTROL, "no-store".to_string())], Json(json!({ "url": url.as_str() }))).into_response())
}

/// GET /v1/signin/github/callback: back from GitHub. A session and the
/// dashboard (its welcome page for a new account), or the sign-in page with
/// the reason it didn't work.
pub async fn callback(State(api): State<Arc<Api>>, Extension(Client(ip)): Extension<Client>, headers: HeaderMap, Query(back): Query<HashMap<String, String>>) -> Response {
    let app = &api.signup.app_url;
    let mut out = HeaderMap::new();
    out.append(header::SET_COOKIE, HeaderValue::from_str(&format!("{STATE_COOKIE}=; HttpOnly; Secure; SameSite=Lax; Path=/v1/signin/github; Max-Age=0")).unwrap());
    out.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    let to = match signed_in(&api, ip, &headers, back).await {
        Ok((session, new)) => {
            out.append(header::SET_COOKIE, HeaderValue::from_str(&session).unwrap());
            if new {
                format!("{app}/welcome")
            } else {
                format!("{app}/")
            }
        }
        Err(reason) => format!("{app}/signin?error={reason}"),
    };
    out.insert(header::LOCATION, HeaderValue::from_str(&to).unwrap());
    (StatusCode::SEE_OTHER, out).into_response()
}

/// The session's cookie and whether the account is new, or why not.
async fn signed_in(api: &Api, ip: IpAddr, headers: &HeaderMap, mut back: HashMap<String, String>) -> Result<(String, bool), &'static str> {
    let gh = api.github.as_ref().ok_or("github_closed")?;
    let pool = &api.meter.as_ref().ok_or("github_closed")?.pool;
    if back.contains_key("error") {
        return Err("github_cancelled");
    }
    let (Some(code), Some(state)) = (back.remove("code").filter(|c| !c.is_empty() && c.len() <= 200), back.remove("state")) else { return Err("github_failed") };
    // The state GitHub sent back is the one this browser left with.
    if signup::cookie(headers, STATE_COOKIE).as_deref() != Some(state.as_str()) {
        return Err("github_failed");
    }
    if !api.signup.verify_network(ip) {
        return Err("too_many_sign_ups");
    }
    let failed = |f: Failure| f.code;
    let mut c = pool.get().await.map_err(|_| "accounts_unavailable")?;
    let props: Value = c
        .query_opt("DELETE FROM oauth_states WHERE hash = $1 AND expires_at > now() RETURNING props", &[&accounts::hash(&state)])
        .await
        .map_err(|_| "accounts_unavailable")?
        .ok_or("github_expired")?
        .get(0);
    let (github, email) = gh.who(&code, &callback_url(api)).await.map_err(|e| {
        eprintln!("github: {e}");
        "github_failed"
    })?;
    let email = email.as_deref().and_then(address).ok_or("github_email_unverified")?;
    let key = email_key(&email);
    let t = c.transaction().await.map_err(|_| "accounts_unavailable")?;
    let db = |_| "accounts_unavailable";
    let linked = t.query_opt("SELECT id FROM accounts WHERE github_id = $1", &[&github]).await.map_err(db)?.map(|r| r.get::<_, i64>(0));
    // A suspended account is told why rather than signed in and turned away.
    let suspended: bool = t.query_one("SELECT EXISTS (SELECT 1 FROM accounts WHERE (github_id = $1 OR email_key = $2) AND suspended)", &[&github, &key]).await.map_err(db)?.get(0);
    if suspended {
        return Err("account_suspended");
    }
    let (account, new) = match linked {
        Some(id) => (id, false),
        None => match t.query_opt("SELECT id, github_id FROM accounts WHERE email_key = $1 FOR UPDATE", &[&key]).await.map_err(db)? {
            // The address's account, linked to this GitHub account from now on.
            Some(r) => {
                let (id, other): (i64, Option<i64>) = (r.get(0), r.get(1));
                if other.is_some() {
                    return Err("github_other_account");
                }
                t.execute("UPDATE accounts SET github_id = $2, verified_at = coalesce(verified_at, now()) WHERE id = $1", &[&id, &github]).await.map_err(db)?;
                (id, false)
            }
            None => {
                let domain = email.rsplit_once('@').map_or("", |(_, d)| d);
                if disposable(domain) {
                    return Err("email_not_allowed");
                }
                let (id, _) = signup::open_account(&t, &email, &key, &props, Some(github)).await.map_err(failed)?;
                (id, true)
            }
        },
    };
    let session = signup::start_session(&t, account).await.map_err(failed)?;
    t.commit().await.map_err(db)?;
    if new {
        signup::welcome(api, email);
    }
    Ok((session, new))
}
