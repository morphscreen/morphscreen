//! Signing in with GitHub and the customer's dashboard (roadmap N3, H3),
//! end to end on a real database (MORPHSCREEN_DATABASE_URL; skipped
//! without it), with stand-ins on this machine for GitHub, Cloudflare
//! Turnstile and the mail server.

mod common;

use axum::extract::{Form, State};
use axum::http::HeaderMap;
use axum::routing::{get, post};
use axum::{Json, Router};
use common::{mail_server, mails_to, serve, Mails};
use morphscreen_api::github::GitHub;
use morphscreen_api::mail::Mailer;
use morphscreen_api::meter::Meter;
use morphscreen_api::replay::{Pace, Recording, Replay};
use morphscreen_api::signup::Signup;
use morphscreen_api::{accounts, db, Api};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::sync::{Arc, Mutex};

const APP: &str = "https://app.morphscreen.test";

async fn pool() -> Option<deadpool_postgres::Pool> {
    let Ok(url) = std::env::var("MORPHSCREEN_DATABASE_URL") else {
        eprintln!("skipped: set MORPHSCREEN_DATABASE_URL to run the GitHub and dashboard tests");
        return None;
    };
    let pool = db::pool(&url).unwrap();
    db::migrate(&pool).await.unwrap();
    Some(pool)
}

/// GitHub's users by the code a sign-in brings back: their id and their addresses.
type Users = Arc<Mutex<HashMap<String, (i64, Value)>>>;

/// GitHub: the code exchange (only for our app, at our callback) and the
/// two API calls, each needing the token the exchange gave.
async fn github(users: Users) -> String {
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let at = format!("http://{}", l.local_addr().unwrap());
    async fn token(State(users): State<Users>, Form(f): Form<HashMap<String, String>>) -> Json<Value> {
        let ours = f.get("client_id").map(String::as_str) == Some("test-id") && f.get("client_secret").map(String::as_str) == Some("test-secret") && f.get("redirect_uri").map(String::as_str) == Some(&format!("{APP}/v1/signin/github/callback"));
        let code = f.get("code").cloned().unwrap_or_default();
        Json(if ours && users.lock().unwrap().contains_key(&code) { json!({ "access_token": format!("tok-{code}"), "token_type": "bearer", "scope": "user:email" }) } else { json!({ "error": "bad_verification_code" }) })
    }
    fn user(users: &Users, h: &HeaderMap) -> Option<(i64, Value)> {
        let code = h.get("authorization")?.to_str().ok()?.strip_prefix("Bearer tok-")?.to_string();
        h.get("user-agent")?;
        users.lock().unwrap().get(&code).cloned()
    }
    let router = Router::new()
        .route("/login/oauth/access_token", post(token))
        .route("/user", get(|State(users): State<Users>, h: HeaderMap| async move { user(&users, &h).map(|(id, _)| Json(json!({ "id": id, "login": format!("u{id}") }))).ok_or(axum::http::StatusCode::UNAUTHORIZED) }))
        .route("/user/emails", get(|State(users): State<Users>, h: HeaderMap| async move { user(&users, &h).map(|(_, e)| Json(e)).ok_or(axum::http::StatusCode::UNAUTHORIZED) }))
        .with_state(users);
    tokio::spawn(async move { axum::serve(l, router).await.unwrap() });
    at
}

async fn turnstile() -> String {
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let at = format!("http://{}/siteverify", l.local_addr().unwrap());
    let router = Router::new().route("/siteverify", post(|body: String| async move { Json(json!({ "success": body.contains("secret=test-secret") && body.contains("response=pass") })) }));
    tokio::spawn(async move { axum::serve(l, router).await.unwrap() });
    at
}

struct Server {
    at: String,
    mails: Mails,
    users: Users,
    gh: String,
}

/// msapi with accounts, mail, sign-up and GitHub, behind a proxy, and a recorded model.
async fn server(pool: &deadpool_postgres::Pool) -> Server {
    let (smtp, mails) = mail_server(Arc::new(AtomicBool::new(false))).await;
    let users: Users = Arc::default();
    let gh = github(users.clone()).await;
    let mut replay = Replay::new(Pace::None);
    replay.add("t/ok", Recording { text: "<Card title=\"Hi\">\nThere.\n</Card>\n".into(), ms: 0, tokens: 10, prompt_tokens: 10, truncated: false, packs: Vec::new() });
    let mut api = Api::new(Some(replay));
    api.trust_proxy = true;
    api.meter = Some(Arc::new(Meter::new(pool.clone())));
    api.mailer = Some(Arc::new(Mailer::new(&smtp, "MorphScreen <support@morphscreen.com>").unwrap()));
    let mut s = Signup::default();
    s.turnstile = Some(("test-secret".into(), turnstile().await));
    s.app_url = APP.into();
    s.takes_mail = Arc::new(|_| Box::pin(async { true }));
    api.signup = Arc::new(s);
    api.github = Some(Arc::new(GitHub::new("test-id", "test-secret", &gh, &gh)));
    Server { at: serve(api).await, mails, users, gh }
}

/// A GitHub id and an address no other run uses.
fn unique(name: &str, domain: &str) -> (i64, String) {
    static N: AtomicI64 = AtomicI64::new(0);
    let n = N.fetch_add(1, Ordering::Relaxed);
    let pid = std::process::id() as i64;
    (pid * 1000 + n, format!("{name}{pid}x{n}@{domain}"))
}

fn primary(email: &str, verified: bool) -> Value {
    json!([{ "email": "noreply@users.github.test", "primary": false, "verified": true }, { "email": email, "primary": true, "verified": verified }])
}

fn http() -> reqwest::Client {
    reqwest::Client::builder().redirect(reqwest::redirect::Policy::none()).build().unwrap()
}

/// The value a response sets a cookie to.
fn set_cookie(h: &reqwest::header::HeaderMap, name: &str) -> Option<(String, String)> {
    h.get_all("set-cookie").iter().filter_map(|v| v.to_str().ok()).find_map(|c| c.strip_prefix(&format!("{name}=")).map(|rest| (rest.split(';').next().unwrap().to_string(), c.to_string())))
}

/// Leaves for GitHub: GitHub's page and the state cookie.
async fn leave(s: &Server, from: &str, device: &str) -> (String, String) {
    let res = http()
        .post(format!("{}/v1/signin/github", s.at))
        .header("x-forwarded-for", from)
        .body(json!({ "consent": "2026-10-26", "turnstile": "pass", "device": device, "from": { "ref": "gh" } }).to_string())
        .send()
        .await
        .unwrap();
    assert_eq!(res.status().as_u16(), 200);
    let (state, cookie) = set_cookie(res.headers(), "ms_github").unwrap();
    assert!(cookie.contains("HttpOnly") && cookie.contains("Secure") && cookie.contains("SameSite=Lax") && cookie.contains("Path=/v1/signin/github"), "{cookie}");
    let v: Value = res.json().await.unwrap();
    (v["url"].as_str().unwrap().to_string(), state)
}

/// Comes back from GitHub with a code: where the browser goes next, and the session.
async fn back(s: &Server, query: &str, cookie: Option<&str>, from: &str) -> (String, Option<String>) {
    let mut r = http().get(format!("{}/v1/signin/github/callback?{query}", s.at)).header("x-forwarded-for", from);
    if let Some(c) = cookie {
        r = r.header("cookie", format!("ms_github={c}"));
    }
    let res = r.send().await.unwrap();
    assert_eq!(res.status().as_u16(), 303);
    let (_, cleared) = set_cookie(res.headers(), "ms_github").unwrap();
    assert!(cleared.contains("Max-Age=0"), "the state cookie goes: {cleared}");
    (res.headers()["location"].to_str().unwrap().to_string(), set_cookie(res.headers(), "ms_session").map(|c| c.0))
}

/// A whole trip: GitHub's user `id` with these addresses signs in.
async fn trip(s: &Server, id: i64, emails: Value, from: &str) -> (String, Option<String>) {
    let code = format!("code{id}x{}", rand_suffix());
    s.users.lock().unwrap().insert(code.clone(), (id, emails));
    let (_, state) = leave(s, from, &format!("dev-{id}")).await;
    back(s, &format!("code={code}&state={state}"), Some(&state), from).await
}

fn rand_suffix() -> u64 {
    static N: AtomicI64 = AtomicI64::new(0);
    N.fetch_add(1, Ordering::Relaxed) as u64
}

async fn get_json(s: &Server, path: &str, session: &str) -> (u16, Value) {
    let res = http().get(format!("{}{path}", s.at)).header("cookie", format!("ms_session={session}")).send().await.unwrap();
    (res.status().as_u16(), res.json().await.unwrap_or(Value::Null))
}

async fn post_json(s: &Server, path: &str, session: &str, body: Value) -> (u16, Value) {
    let res = http().post(format!("{}{path}", s.at)).header("cookie", format!("ms_session={session}")).body(body.to_string()).send().await.unwrap();
    (res.status().as_u16(), res.json().await.unwrap_or(Value::Null))
}

async fn chat(s: &Server, key: &str) -> u16 {
    let res = http().post(format!("{}/v1/chat/completions", s.at)).header("x-morphscreen-key", key).body(json!({ "model": "replay/t/ok", "messages": [{ "role": "user", "content": "Hi" }] }).to_string()).send().await.unwrap();
    res.status().as_u16()
}

/// A new person: GitHub's page with our app, its callback and only the
/// scope for addresses; back with a code, a new account at GitHub's
/// verified primary address, a session and the welcome page, where the
/// first key is made and works. A second trip signs in to the same account.
#[tokio::test(flavor = "multi_thread")]
async fn a_new_person_signs_up_with_github_and_makes_a_first_key() {
    let Some(pool) = pool().await else { return };
    let s = server(&pool).await;
    let (id, email) = unique("gh", "example.org");
    // A device no other run used: a second free account from one gets none of our model's calls.
    let (url, state) = leave(&s, "198.51.100.10", &format!("dev-new-{id}")).await;
    let u = reqwest::Url::parse(&url).unwrap();
    let q: HashMap<String, String> = u.query_pairs().into_owned().collect();
    assert!(url.starts_with(&format!("{}/login/oauth/authorize?", s.gh)), "{url}");
    assert_eq!((q["client_id"].as_str(), q["redirect_uri"].as_str(), q["scope"].as_str(), q["state"].as_str()), ("test-id", format!("{APP}/v1/signin/github/callback").as_str(), "user:email", state.as_str()));

    let code = format!("new{id}");
    s.users.lock().unwrap().insert(code.clone(), (id, primary(&email, true)));
    let (to, session) = back(&s, &format!("code={code}&state={state}"), Some(&state), "198.51.100.10").await;
    assert_eq!(to, format!("{APP}/welcome"));
    let session = session.expect("a session");

    let (st, a) = get_json(&s, "/v1/account", &session).await;
    assert_eq!(st, 200, "{a}");
    assert_eq!((&a["email"], &a["github"], &a["plan"]), (&json!(email), &json!(true), &json!("free")));
    assert_eq!(a["projects"], json!([{ "name": "app", "debug_logs": false, "keys": [] }]), "no key until the welcome page makes one");
    assert_eq!(a["limits"]["included"], json!(100));
    let (st, k) = post_json(&s, "/v1/account/keys", &session, json!({})).await;
    assert_eq!((st, &k["project"]), (200, &json!("app")), "{k}");
    let key = k["key"].as_str().unwrap();
    assert_eq!(chat(&s, key).await, 200, "the first call, on the new key");
    let welcome = mails_to(&s.mails, &email, 1).await;
    assert!(welcome[0].contains("Subject: Your first MorphScreen call") && !welcome[0].contains(key));

    let c = pool.get().await.unwrap();
    let r = c.query_one("SELECT a.consent, a.github_id, a.verified_at IS NOT NULL, a.device IS NOT NULL, e.props FROM accounts a JOIN events e ON e.account_id = a.id AND e.name = 'signed_up' WHERE a.email = $1", &[&email]).await.unwrap();
    assert_eq!((r.get::<_, String>(0), r.get::<_, i64>(1), r.get::<_, bool>(2), r.get::<_, bool>(3), r.get::<_, Value>(4)), ("2026-10-26".into(), id, true, true, json!({ "ref": "gh", "with": "github" })));

    let (to, again) = trip(&s, id, primary(&email, true), "198.51.100.10").await;
    assert_eq!(to, format!("{APP}/"), "the same GitHub account signs in");
    let (_, a2) = get_json(&s, "/v1/account", &again.unwrap()).await;
    assert_eq!(a2["projects"][0]["keys"].as_array().unwrap().len(), 1, "the same account, its key");
}

/// An address that already has an account is linked to the GitHub
/// account, so it signs in there even after its address on GitHub changes;
/// a second GitHub account at the same address is turned away.
#[tokio::test(flavor = "multi_thread")]
async fn an_existing_account_is_linked_once() {
    let Some(pool) = pool().await else { return };
    let s = server(&pool).await;
    let (id, email) = unique("link", "example.org");
    accounts::create_account(&pool, &email, "build").await.unwrap();
    let (to, session) = trip(&s, id, primary(&email.to_uppercase(), true), "198.51.100.20").await;
    assert_eq!(to, format!("{APP}/"));
    let (_, a) = get_json(&s, "/v1/account", &session.unwrap()).await;
    assert_eq!((&a["email"], &a["plan"], &a["github"]), (&json!(email), &json!("build"), &json!(true)));

    let (to, session) = trip(&s, id, primary("moved@example.net", true), "198.51.100.20").await;
    assert_eq!(to, format!("{APP}/"), "linked by GitHub's id, whatever its address now");
    assert_eq!(get_json(&s, "/v1/account", &session.unwrap()).await.1["email"], json!(email));

    let (to, session) = trip(&s, id + 500_000, primary(&email, true), "198.51.100.20").await;
    assert_eq!((to.as_str(), session), (format!("{APP}/signin?error=github_other_account").as_str(), None));
}

/// Every way back that isn't a sign-in lands on the sign-in page with its
/// reason, and makes nothing.
#[tokio::test(flavor = "multi_thread")]
async fn a_bad_way_back_signs_no_one_in() {
    let Some(pool) = pool().await else { return };
    let s = server(&pool).await;
    let ip = "198.51.100.30";
    let err = |r: &str| format!("{APP}/signin?error={r}");

    // Another browser's state, or none: a link someone else started.
    let (id, email) = unique("csrf", "example.org");
    s.users.lock().unwrap().insert(format!("c{id}"), (id, primary(&email, true)));
    let (_, state) = leave(&s, ip, "d1").await;
    assert_eq!(back(&s, &format!("code=c{id}&state={state}"), Some("someone-elses"), ip).await, (err("github_failed"), None));
    assert_eq!(back(&s, &format!("code=c{id}&state={state}"), None, ip).await, (err("github_failed"), None));
    // A state works once.
    let (to, _) = back(&s, &format!("code=c{id}&state={state}"), Some(&state), ip).await;
    assert_eq!(to, format!("{APP}/welcome"));
    assert_eq!(back(&s, &format!("code=c{id}&state={state}"), Some(&state), ip).await, (err("github_expired"), None));

    // The person said no at GitHub; GitHub turned the code down.
    let (_, state) = leave(&s, ip, "d2").await;
    assert_eq!(back(&s, &format!("error=access_denied&state={state}"), Some(&state), ip).await, (err("github_cancelled"), None));
    let (_, state) = leave(&s, ip, "d3").await;
    assert_eq!(back(&s, &format!("code=nobody&state={state}"), Some(&state), ip).await, (err("github_failed"), None));

    // No verified primary address; a throwaway one.
    let (id, email) = unique("unverified", "example.org");
    assert_eq!(trip(&s, id, primary(&email, false), ip).await, (err("github_email_unverified"), None));
    let (id, email) = unique("throwaway", "mailinator.com");
    assert_eq!(trip(&s, id, primary(&email, true), ip).await, (err("email_not_allowed"), None));
    let c = pool.get().await.unwrap();
    let made: i64 = c.query_one("SELECT count(*) FROM accounts WHERE email = $1 OR github_id = $2", &[&email, &id]).await.unwrap().get(0);
    assert_eq!(made, 0);

    // Leaving takes the bot check and the consent, as a sign-up by mail does.
    let r = http().post(format!("{}/v1/signin/github", s.at)).header("x-forwarded-for", ip).body(json!({ "consent": "2026-10-26", "turnstile": "bot" }).to_string()).send().await.unwrap();
    assert_eq!(r.status().as_u16(), 403);
    let r = http().post(format!("{}/v1/signin/github", s.at)).header("x-forwarded-for", ip).body(json!({ "turnstile": "pass" }).to_string()).send().await.unwrap();
    assert_eq!(r.status().as_u16(), 400);
}

/// The dashboard's keys, calls, debug logs and signing out, each only ever
/// the signed-in account's.
#[tokio::test(flavor = "multi_thread")]
async fn the_dashboard_keeps_to_its_own_account() {
    let Some(pool) = pool().await else { return };
    let s = server(&pool).await;
    let (id, email) = unique("dash", "example.org");
    let (_, session) = trip(&s, id, primary(&email, true), "198.51.100.40").await;
    let session = session.unwrap();
    let (oid, other) = unique("other", "example.org");
    let (_, other_session) = trip(&s, oid, primary(&other, true), "198.51.100.41").await;
    let other_session = other_session.unwrap();

    // Keys: at most 20 live in a project; a revoked one stops working; another account's can't be revoked.
    let mut keys = Vec::new();
    for _ in 0..20 {
        let (st, k) = post_json(&s, "/v1/account/keys", &session, json!({ "project": "app" })).await;
        assert_eq!(st, 200, "{k}");
        keys.push((k["key"].as_str().unwrap().to_string(), k["prefix"].as_str().unwrap().to_string()));
    }
    let (st, v) = post_json(&s, "/v1/account/keys", &session, json!({})).await;
    assert_eq!((st, v["error"]["type"].as_str()), (409, Some("too_many_keys")));
    assert_eq!(post_json(&s, "/v1/account/keys", &session, json!({ "project": "nope" })).await.0, 404);
    let (key, prefix) = keys[0].clone();
    assert_eq!(chat(&s, &key).await, 200);
    assert_eq!(post_json(&s, "/v1/account/keys/revoke", &other_session, json!({ "prefix": prefix })).await.0, 404, "not the other account's to revoke");
    // A revoke takes effect 8 s later, so it can be undone; after that the key is refused and it's too late.
    let (st, v) = post_json(&s, "/v1/account/keys/revoke", &session, json!({ "prefix": prefix })).await;
    assert_eq!((st, &v["revoked"]), (200, &json!(1)), "{v}");
    assert!(v["stops_at"].is_string(), "{v}");
    assert_eq!(chat(&s, &key).await, 200, "still working while the revoke can be undone");
    assert_eq!(post_json(&s, "/v1/account/keys/restore", &other_session, json!({ "prefix": prefix })).await.0, 404, "not the other account's to restore");
    assert_eq!(post_json(&s, "/v1/account/keys/restore", &session, json!({ "prefix": prefix })).await, (200, json!({ "restored": 1 })));
    assert_eq!(chat(&s, &key).await, 200, "restored");
    assert_eq!(post_json(&s, "/v1/account/keys/revoke", &session, json!({ "prefix": prefix })).await.0, 200);
    pool.get().await.unwrap().execute("UPDATE api_keys SET revoked_at = now() - interval '1 second' WHERE prefix = $1", &[&prefix]).await.unwrap();
    assert_eq!(chat(&s, &key).await, 401, "revoked, the 8 s passed");
    let (st, v) = post_json(&s, "/v1/account/keys/restore", &session, json!({ "prefix": prefix })).await;
    assert_eq!((st, v["error"]["type"].as_str()), (409, Some("too_late")));
    let (_, a) = get_json(&s, "/v1/account", &session).await;
    assert_eq!(a["projects"][0]["keys"].as_array().unwrap().len(), 19);
    assert_eq!(a["usage"]["month_calls"], json!(3));
    assert_eq!(a["days"].as_array().unwrap().len(), 1);

    // Calls: the three that worked, and a failed one only under ?failed=true.
    let (st, v) = get_json(&s, "/v1/account/calls", &session).await;
    assert_eq!(st, 200);
    let calls = v["calls"].as_array().unwrap();
    assert_eq!(calls.len(), 3);
    assert_eq!((&calls[0]["outcome"], &calls[0]["model"], &calls[0]["valid"], &calls[0]["project"]), (&json!("done"), &json!("replay/t/ok"), &json!(true), &json!("app")));
    assert!(calls[0].get("request").is_none() && calls[0].get("answer").is_none(), "never a prompt or an answer");
    assert_eq!(get_json(&s, "/v1/account/calls?failed=true", &session).await.1["calls"], json!([]));
    assert_eq!(get_json(&s, "/v1/account/calls", &other_session).await.1["calls"], json!([]), "another account sees none of them");

    // Debug logs: on, as an event by the customer.
    assert_eq!(post_json(&s, "/v1/account/debug", &session, json!({ "on": true })).await, (200, json!({ "project": "app", "debug_logs": true })));
    assert_eq!(get_json(&s, "/v1/account", &session).await.1["projects"][0]["debug_logs"], json!(true));
    let c = pool.get().await.unwrap();
    let by: Value = c.query_one("SELECT e.props FROM events e JOIN accounts a ON a.id = e.account_id WHERE a.email = $1 AND e.name = 'debug_logs_changed'", &[&email]).await.unwrap().get(0);
    assert_eq!(by, json!({ "on": true, "by": "customer" }));

    // A second account from one device has no calls on our model on the free
    // plan; once it pays, it has every call there, and the dashboard says so
    // (it used to say none).
    c.execute("UPDATE accounts SET included_off = true WHERE email = $1", &[&email]).await.unwrap();
    assert_eq!(get_json(&s, "/v1/account", &session).await.1["limits"]["included"], json!(0));
    c.execute("UPDATE accounts SET plan = 'build' WHERE email = $1", &[&email]).await.unwrap();
    assert_eq!(get_json(&s, "/v1/account", &session).await.1["limits"]["included"], Value::Null, "paid: every call");
    c.execute("UPDATE accounts SET plan = 'free', included_off = false WHERE email = $1", &[&email]).await.unwrap();

    // Signing out ends this session only.
    let res = http().post(format!("{}/v1/signout", s.at)).header("cookie", format!("ms_session={session}")).send().await.unwrap();
    assert!(set_cookie(res.headers(), "ms_session").unwrap().1.contains("Max-Age=0"));
    assert_eq!(get_json(&s, "/v1/account", &session).await.0, 401);
    assert_eq!(get_json(&s, "/v1/account", &other_session).await.0, 200);
}

/// A suspended account signing in with GitHub is told why, rather than
/// signed in and turned away by the dashboard with no word.
#[tokio::test(flavor = "multi_thread")]
async fn a_suspended_account_is_told_so_at_sign_in() {
    let Some(pool) = pool().await else { return };
    let s = server(&pool).await;
    let (id, email) = unique("held", "example.org");
    let (to, session) = trip(&s, id, primary(&email, true), "198.51.100.60").await;
    assert!(session.is_some(), "{to}");
    pool.get().await.unwrap().execute("UPDATE accounts SET suspended = true WHERE email = $1", &[&email]).await.unwrap();
    let (to, session) = trip(&s, id, primary(&email, true), "198.51.100.60").await;
    assert!(to.ends_with("/signin?error=account_suspended"), "{to}");
    assert!(session.is_none(), "no session for it");
}
