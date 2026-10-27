//! The admin (roadmap V2, V3) on a real database (MORPHSCREEN_DATABASE_URL;
//! skipped without it), with a stand-in mail server: who gets in, how, and
//! that every view and action is in the audit log.

mod common;

use common::{mail_server, mails_to, Mails};
use morphscreen_api::admin::{app, Admin};
use morphscreen_api::billing::Billing;
use morphscreen_api::mail::Mailer;
use morphscreen_api::meter::Meter;
use morphscreen_api::{accounts, db, listen, totp, Api};
use serde_json::{json, Value};
use std::net::SocketAddr;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

async fn pool() -> Option<deadpool_postgres::Pool> {
    let Ok(url) = std::env::var("MORPHSCREEN_DATABASE_URL") else {
        eprintln!("skipped: set MORPHSCREEN_DATABASE_URL to run the admin tests");
        return None;
    };
    let pool = db::pool(&url).unwrap();
    db::migrate(&pool).await.unwrap();
    Some(pool)
}

/// The admin on a free port; this machine's address let in or not.
async fn server(pool: &deadpool_postgres::Pool, allow_loopback: bool) -> (String, Mails) {
    server_with(pool, allow_loopback, None).await
}

/// The same, with billing on (against a stand-in for Razorpay).
async fn server_with(pool: &deadpool_postgres::Pool, allow_loopback: bool, billing: Option<Billing>) -> (String, Mails) {
    let (smtp, mails) = mail_server(Arc::new(AtomicBool::new(false))).await;
    let mut api = Api::new(None);
    api.billing = billing.map(Arc::new);
    api.log = false;
    api.meter = Some(Arc::new(Meter::new(pool.clone())));
    api.mailer = Some(Arc::new(Mailer::new(&smtp, "MorphScreen <support@morphscreen.com>").unwrap()));
    let dir = std::env::temp_dir().join(format!("ms-admin-page-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("index.html"), "<!doctype html><title>Admin</title>").unwrap();
    let l = listen("127.0.0.1:0").await.unwrap();
    let at = format!("http://{}", axum::serve::Listener::local_addr(&l).unwrap());
    let admin = Arc::new(Admin { api: Arc::new(api), dir, url: at.clone(), allow_loopback });
    tokio::spawn(async move { axum::serve(l, app(admin).into_make_service_with_connect_info::<SocketAddr>()).await.unwrap() });
    (at, mails)
}

fn unique(name: &str) -> String {
    static N: AtomicU32 = AtomicU32::new(0);
    format!("{name}{}x{}@test.morphscreen.com", std::process::id(), N.fetch_add(1, Ordering::Relaxed))
}

/// A request with the admin's cookie, if any: its status, body and Set-Cookie.
async fn ask(method: &str, url: String, cookie: Option<&str>, body: Option<Value>) -> (u16, Value, Option<String>) {
    let c = reqwest::Client::new();
    let mut r = match method {
        "GET" => c.get(url),
        "DELETE" => c.delete(url),
        _ => c.post(url),
    };
    if let Some(k) = cookie {
        r = r.header("cookie", format!("ms_admin={k}"));
    }
    if let Some(b) = body {
        r = r.body(b.to_string());
    }
    let res = r.send().await.unwrap();
    let status = res.status().as_u16();
    let set = res.headers().get("set-cookie").and_then(|v| v.to_str().ok()).and_then(|v| v.strip_prefix("ms_admin=")).map(|v| v.split(';').next().unwrap().to_string());
    let text = res.text().await.unwrap();
    (status, serde_json::from_str(&text).unwrap_or(Value::String(text)), set)
}

/// An admin account, signed in past its second factor: (account id, email, cookie).
async fn signed_in_admin(pool: &deadpool_postgres::Pool, at: &str, mails: &Mails) -> (i64, String, String) {
    let email = unique("admin");
    let id = accounts::create_account(pool, &email, "free").await.unwrap();
    morphscreen_api::admin::set_role(pool, &email, true).await.unwrap();
    assert_eq!(ask("POST", format!("{at}/admin/api/login"), None, Some(json!({ "email": email }))).await.0, 202);
    let mail = mails_to(mails, &email, 1).await.pop().expect("the sign-in link");
    let token: String = mail.split("/#t=").nth(1).unwrap().chars().take(64).collect();
    let (s, v, cookie) = ask("POST", format!("{at}/admin/api/verify"), None, Some(json!({ "token": token }))).await;
    assert_eq!((s, v["second_factor"].as_str()), (200, Some("set_up")), "{v}");
    assert!(v["uri"].as_str().unwrap().starts_with("otpauth://totp/MorphScreen:") && v["qr"].as_array().is_some_and(|q| q.len() > 20), "a QR code to set up with");
    let cookie = cookie.unwrap();
    let secret: Vec<u8> = pool.get().await.unwrap().query_one("SELECT totp_pending FROM sessions WHERE hash = $1", &[&accounts::hash(&cookie)]).await.unwrap().get(0);
    assert_eq!(totp::base32(&secret), v["secret"].as_str().unwrap());
    // Not signed in until the code: nothing to see yet.
    assert_eq!(ask("GET", format!("{at}/admin/api/accounts"), Some(&cookie), None).await.0, 401);
    assert_eq!(ask("POST", format!("{at}/admin/api/totp"), Some(&cookie), Some(json!({ "code": "000000" }))).await.0, 401);
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
    let code = totp::code(&secret, now / totp::STEP);
    assert_eq!(ask("POST", format!("{at}/admin/api/totp"), Some(&cookie), Some(json!({ "code": code }))).await.0, 200);
    (id, email, cookie)
}

/// From outside the tailnet, nothing at all: no page, no API, not even a
/// sign of an admin here.
#[tokio::test(flavor = "multi_thread")]
async fn from_outside_the_tailnet_nothing() {
    let Some(pool) = pool().await else { return };
    let (at, mails) = server(&pool, false).await;
    for (method, path) in [("GET", "/"), ("GET", "/admin/api/me"), ("POST", "/admin/api/login"), ("GET", "/admin/api/accounts"), ("GET", "/index.html")] {
        let (s, v, _) = ask(method, format!("{at}{path}"), None, Some(json!({ "email": "a@test.morphscreen.com" }))).await;
        assert_eq!((s, v), (404, Value::String(String::new())), "{method} {path}");
    }
    assert!(mails.lock().unwrap().is_empty());
}

/// An account without the role gets nothing: no link, and a sign-up's own
/// session isn't an admin's.
#[tokio::test(flavor = "multi_thread")]
async fn an_account_without_the_role_gets_nothing() {
    let Some(pool) = pool().await else { return };
    let (at, mails) = server(&pool, true).await;
    let email = unique("plain");
    let id = accounts::create_account(&pool, &email, "build").await.unwrap();
    assert_eq!(ask("POST", format!("{at}/admin/api/login"), None, Some(json!({ "email": email }))).await.0, 202, "the same answer as an admin's");
    assert!(mails.lock().unwrap().iter().all(|(to, _)| *to != email), "but no link");
    assert_eq!(morphscreen_api::admin::admin_link(&pool, &email, &at).await.unwrap(), None);
    // A dashboard session, even past a second factor, opens nothing here.
    let token = format!("{id:064}");
    pool.get().await.unwrap().execute("INSERT INTO sessions (hash, account_id, kind, expires_at, second_factor_at) VALUES ($1, $2, 'dashboard', now() + interval '1 hour', now())", &[&accounts::hash(&token), &id]).await.unwrap();
    for path in ["/admin/api/me", "/admin/api/accounts", "/admin/api/audit", &format!("/admin/api/accounts/{id}")] {
        assert_eq!(ask("GET", format!("{at}{path}"), Some(&token), None).await.0, 401, "{path}");
        assert_eq!(ask("GET", format!("{at}{path}"), None, None).await.0, 401, "{path} with no cookie");
    }
    // The page itself loads (it's what asks to sign in); the API behind it doesn't.
    assert_eq!(ask("GET", format!("{at}/"), None, None).await.0, 200);
}

/// A link and a code: the code set up the first time, never used twice,
/// and the session over when it ends or the role goes.
#[tokio::test(flavor = "multi_thread")]
async fn an_admin_signs_in_with_a_link_and_a_code() {
    let Some(pool) = pool().await else { return };
    let (at, mails) = server(&pool, true).await;
    let (_, email, cookie) = signed_in_admin(&pool, &at, &mails).await;
    assert_eq!(ask("GET", format!("{at}/admin/api/me"), Some(&cookie), None).await.1, json!({ "email": email }));

    // The next sign-in asks for a code, and shows no secret.
    let link = morphscreen_api::admin::admin_link(&pool, &email, &at).await.unwrap().unwrap();
    let token = link.split("#t=").nth(1).unwrap();
    let (s, v, again) = ask("POST", format!("{at}/admin/api/verify"), None, Some(json!({ "token": token }))).await;
    assert_eq!((s, v["second_factor"].as_str(), v.get("secret")), (200, Some("code"), None), "{v}");
    let again = again.unwrap();
    let secret: Vec<u8> = pool.get().await.unwrap().query_one("SELECT totp_secret FROM accounts WHERE email = $1", &[&email]).await.unwrap().get(0);
    let step = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs() / totp::STEP;
    assert_eq!(ask("POST", format!("{at}/admin/api/totp"), Some(&again), Some(json!({ "code": totp::code(&secret, step) }))).await.0, 401, "the code just used, used again");
    assert_eq!(ask("POST", format!("{at}/admin/api/totp"), Some(&again), Some(json!({ "code": totp::code(&secret, step + 1) }))).await.0, 200, "the next one, a clock a little ahead");
    assert_eq!(ask("POST", format!("{at}/admin/api/verify"), None, Some(json!({ "token": token }))).await.0, 410, "a link works once");

    // A session past its end, and one whose role went, open nothing.
    pool.get().await.unwrap().execute("UPDATE sessions SET expires_at = now() - interval '1 second' WHERE hash = $1", &[&accounts::hash(&again)]).await.unwrap();
    assert_eq!(ask("GET", format!("{at}/admin/api/me"), Some(&again), None).await.0, 401);
    morphscreen_api::admin::set_role(&pool, &email, false).await.unwrap();
    assert_eq!(ask("GET", format!("{at}/admin/api/me"), Some(&cookie), None).await.0, 401);
}

/// Every view and action, each in the audit log: the list and an account,
/// suspend and restore, a plan given free, calls on top, a note, an export,
/// a sign-in link sent, and a deletion.
#[tokio::test(flavor = "multi_thread")]
async fn every_view_and_action_is_in_the_audit_log() {
    let Some(pool) = pool().await else { return };
    let (at, mails) = server(&pool, true).await;
    let (admin_id, admin_email, cookie) = signed_in_admin(&pool, &at, &mails).await;
    let email = unique("customer");
    let id = accounts::create_account(&pool, &email, "free").await.unwrap();
    accounts::create_project(&pool, &email, "app").await.unwrap();
    accounts::create_key(&pool, &email, "app").await.unwrap();
    let post = |path: String, body: Value| ask("POST", format!("{at}{path}"), Some(&cookie), Some(body));

    let (s, v, _) = ask("GET", format!("{at}/admin/api/accounts?q={}", &email[..12]), Some(&cookie), None).await;
    assert_eq!(s, 200);
    assert!(v["accounts"].as_array().unwrap().iter().any(|a| a["email"] == json!(email) && a["first_key"].as_str().is_some_and(|k| k.starts_with("ms_live_"))), "{v}");
    let (s, v, _) = ask("GET", format!("{at}/admin/api/accounts/{id}"), Some(&cookie), None).await;
    assert_eq!((s, &v["account"]["email"], v["projects"][0]["keys"][0]["prefix"].as_str().map(|p| p.len())), (200, &json!(email), Some(12)), "the key's prefix, never the key");
    assert_eq!(post(format!("/admin/api/accounts/{id}/suspend"), json!({ "suspended": true })).await.0, 200);
    assert_eq!(post(format!("/admin/api/accounts/{id}/suspend"), json!({ "suspended": false })).await.0, 200);
    assert_eq!(post(format!("/admin/api/accounts/{id}/plan"), json!({ "plan": "build" })).await.0, 200);
    assert_eq!(post(format!("/admin/api/accounts/{id}/bonus"), json!({ "calls": 5000 })).await.0, 200);
    assert_eq!(post(format!("/admin/api/accounts/{id}/notes"), json!({ "text": "Asked about yearly." })).await.0, 200);
    let (s, v, _) = ask("GET", format!("{at}/admin/api/accounts/{id}/export"), Some(&cookie), None).await;
    assert_eq!((s, &v["account"]["plan"], &v["account"]["bonus_calls"], &v["notes"][0]["text"]), (200, &json!("build"), &json!(5000), &json!("Asked about yearly.")));
    assert_eq!(post(format!("/admin/api/accounts/{id}/resend"), json!({})).await.0, 200);
    assert!(mails_to(&mails, &email, 1).await[0].contains("Subject: Your MorphScreen sign-in link"));
    assert_eq!(ask("DELETE", format!("{at}/admin/api/accounts/{admin_id}"), Some(&cookie), None).await.0, 400, "not one's own account");
    assert_eq!(ask("DELETE", format!("{at}/admin/api/accounts/{id}"), Some(&cookie), None).await.0, 200);
    assert_eq!(ask("GET", format!("{at}/admin/api/accounts/{id}"), Some(&cookie), None).await.0, 404);

    let lines: Vec<(String, Option<i64>)> = pool
        .get()
        .await
        .unwrap()
        .query("SELECT action, account_id FROM admin_audit WHERE admin_email = $1 ORDER BY id", &[&admin_email])
        .await
        .unwrap()
        .iter()
        .map(|r| (r.get(0), r.get(1)))
        .collect();
    let want = ["sign_in", "view_accounts", "view_account", "suspend", "restore", "plan", "bonus", "note", "export", "resend_link", "delete"];
    let actions: Vec<&str> = lines.iter().map(|(a, _)| a.as_str()).collect();
    for w in want {
        assert!(actions.contains(&w), "{w} in {actions:?}");
    }
    assert!(lines.iter().filter(|(a, _)| a != "sign_in" && a != "view_accounts").all(|(_, acc)| *acc == Some(id)), "each about the account: {lines:?}");
    let (s, v, _) = ask("GET", format!("{at}/admin/api/audit"), Some(&cookie), None).await;
    assert_eq!((s, v["audit"][0]["action"].as_str()), (200, Some("view_audit")), "reading the log is in it too");
}

/// The analytics: every number the tracking plan defines, run by its own
/// query, with its definition; signed in only, and in the audit log.
#[tokio::test(flavor = "multi_thread")]
async fn the_analytics_are_the_tracking_plans_numbers() {
    let Some(pool) = pool().await else { return };
    let (at, mails) = server(&pool, true).await;
    assert_eq!(ask("GET", format!("{at}/admin/api/analytics"), None, None).await.0, 401);
    let (_, admin_email, cookie) = signed_in_admin(&pool, &at, &mails).await;
    let (s, v, _) = ask("GET", format!("{at}/admin/api/analytics"), Some(&cookie), None).await;
    assert_eq!(s, 200, "{v}");
    let numbers = v["numbers"].as_array().unwrap();
    assert_eq!(numbers.len(), morphscreen_api::analytics::numbers().len());
    for n in numbers {
        assert!(n.get("error").is_none(), "{n}");
        assert!(n["definition"].as_str().unwrap().len() > 20 && n["columns"].as_array().is_some_and(|c| !c.is_empty()), "{n}");
    }
    let calls = numbers.iter().find(|n| n["title"] == json!("Calls a day")).unwrap();
    assert_eq!(calls["columns"], json!(["day", "calls", "renders", "accounts_calling"]));
    let audited: i64 = pool.get().await.unwrap().query_one("SELECT count(*) FROM admin_audit WHERE admin_email = $1 AND action = 'view_analytics'", &[&admin_email]).await.unwrap().get(0);
    assert_eq!(audited, 1);
}

type Calls = Arc<Mutex<Vec<(String, String, Value)>>>;

/// Razorpay's API as far as a plan set by the admin uses it, each call kept.
async fn razorpay() -> (String, Calls) {
    use axum::extract::{Path, State};
    use axum::http::Method;
    let calls: Calls = Arc::default();
    async fn answer(State(calls): State<Calls>, method: Method, Path(path): Path<String>, body: axum::body::Bytes) -> axum::Json<Value> {
        let b: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);
        calls.lock().unwrap().push((method.to_string(), format!("/{path}"), b.clone()));
        let p: Vec<&str> = path.split('/').collect();
        axum::Json(match (method.as_str(), p.as_slice()) {
            ("POST", ["plans"]) => json!({ "id": format!("plan_a{}{}", std::process::id(), calls.lock().unwrap().len()) }),
            ("PATCH", ["subscriptions", id]) => json!({ "id": id, "status": "active" }),
            ("POST", ["subscriptions", id, "cancel"]) => json!({ "id": id, "status": "cancelled" }),
            ("POST", ["payments", id, "refund"]) => json!({ "id": format!("rfnd_{id}"), "payment_id": id, "status": "processed" }),
            _ => json!({ "error": { "description": "not in the stand-in" } }),
        })
    }
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let at = format!("http://{}/v1", l.local_addr().unwrap());
    let router = axum::Router::new().route("/v1/{*path}", axum::routing::any(answer)).with_state(calls.clone());
    tokio::spawn(async move { axum::serve(l, router).await.unwrap() });
    (at, calls)
}

/// A plan set here for an account paying through Razorpay moves what Razorpay
/// charges with it, or cancels it for free; before, only the plan changed, the
/// subscription kept charging and its next renewal put the plan back.
#[tokio::test(flavor = "multi_thread")]
async fn a_plan_set_here_moves_or_cancels_what_razorpay_charges() {
    let Some(pool) = pool().await else { return };
    let (base, calls) = razorpay().await;
    let mut b = Billing::new("rzp_test_k", "s", "whsec");
    b.base = base;
    let (at, mails) = server_with(&pool, true, Some(b)).await;
    let (_, _, cookie) = signed_in_admin(&pool, &at, &mails).await;
    let post = |path: String, body: Value| ask("POST", format!("{at}{path}"), Some(&cookie), Some(body));
    let c = pool.get().await.unwrap();

    let email = unique("payer");
    let id = accounts::create_account(&pool, &email, "build").await.unwrap();
    let sub = format!("sub_a{}{id}", std::process::id());
    c.execute("INSERT INTO subscriptions (id, account_id, plan, yearly, currency, status) VALUES ($1, $2, 'build', false, 'INR', 'active')", &[&sub, &id]).await.unwrap();
    let (_, v, _) = ask("GET", format!("{at}/admin/api/accounts/{id}"), Some(&cookie), None).await;
    assert_eq!((&v["subscription"]["plan"], &v["subscription"]["status"]), (&json!("build"), &json!("active")), "the admin sees what Razorpay charges");

    // Another paid plan: Razorpay charges that one from now.
    let (s, v, _) = post(format!("/admin/api/accounts/{id}/plan"), json!({ "plan": "scale" })).await;
    assert_eq!((s, &v["subscription"]), (200, &json!("changed")), "{v}");
    assert!(calls.lock().unwrap().iter().any(|(m, p, b)| m == "PATCH" && *p == format!("/subscriptions/{sub}") && b["schedule_change_at"] == json!("now")));
    let r = c.query_one("SELECT s.plan, a.plan FROM subscriptions s JOIN accounts a ON a.id = s.account_id WHERE s.id = $1", &[&sub]).await.unwrap();
    assert_eq!((r.get::<_, String>(0), r.get::<_, String>(1)), ("scale".into(), "scale".into()));

    // Free: the subscription is cancelled at once, so nothing more is charged.
    let (s, v, _) = post(format!("/admin/api/accounts/{id}/plan"), json!({ "plan": "free", "yearly": true })).await;
    assert_eq!((s, &v["subscription"], &v["yearly"]), (200, &json!("cancelled"), &json!(false)), "{v}");
    assert!(calls.lock().unwrap().iter().any(|(m, p, b)| m == "POST" && *p == format!("/subscriptions/{sub}/cancel") && b["cancel_at_cycle_end"] == json!(0)));
    let r = c.query_one("SELECT s.status, a.plan FROM subscriptions s JOIN accounts a ON a.id = s.account_id WHERE s.id = $1", &[&sub]).await.unwrap();
    assert_eq!((r.get::<_, String>(0), r.get::<_, String>(1)), ("cancelled".into(), "free".into()));

    // An account with no subscription: a plan given free, nothing sent to Razorpay.
    let before = calls.lock().unwrap().len();
    let other = accounts::create_account(&pool, &unique("gift"), "free").await.unwrap();
    let (s, v, _) = post(format!("/admin/api/accounts/{other}/plan"), json!({ "plan": "build" })).await;
    assert_eq!((s, &v["subscription"]), (200, &json!("none")), "{v}");
    assert_eq!(calls.lock().unwrap().len(), before);
}

/// Suspending a paying account cancels its subscription at once: suspended,
/// it can't open the dashboard to cancel, and Razorpay used to go on
/// charging it. A refund can end the plan too; on its own it leaves the plan
/// running (and charging), as the dialog says. The account's page lists its
/// payments to refund from.
#[tokio::test(flavor = "multi_thread")]
async fn suspending_or_refunding_with_the_plan_ended_stops_the_charges() {
    let Some(pool) = pool().await else { return };
    let (base, calls) = razorpay().await;
    let mut b = Billing::new("rzp_test_k", "s", "whsec");
    b.base = base;
    let (at, mails) = server_with(&pool, true, Some(b)).await;
    let (_, _, cookie) = signed_in_admin(&pool, &at, &mails).await;
    let post = |path: String, body: Value| ask("POST", format!("{at}{path}"), Some(&cookie), Some(body));
    let c = pool.get().await.unwrap();
    // A paying account, with a subscription and a payment.
    let paying = |tag: &'static str| {
        let pool = pool.clone();
        async move {
            let id = accounts::create_account(&pool, &unique(tag), "build").await.unwrap();
            let (sub, pay) = (format!("sub_{tag}{}{id}", std::process::id()), format!("pay_{tag}{}{id}", std::process::id()));
            let c = pool.get().await.unwrap();
            c.execute("UPDATE accounts SET plan_by = 'billing' WHERE id = $1", &[&id]).await.unwrap();
            c.execute("INSERT INTO subscriptions (id, account_id, plan, yearly, currency, status) VALUES ($1, $2, 'build', false, 'INR', 'active')", &[&sub, &id]).await.unwrap();
            c.execute("INSERT INTO payments (id, account_id, subscription_id, amount, currency) VALUES ($1, $2, $3, 399900, 'INR')", &[&pay, &id, &sub]).await.unwrap();
            (id, sub, pay)
        }
    };
    let state = |id: i64| {
        let pool = pool.clone();
        async move {
            let r = pool.get().await.unwrap().query_one("SELECT a.plan, s.status FROM accounts a JOIN subscriptions s ON s.account_id = a.id WHERE a.id = $1", &[&id]).await.unwrap();
            (r.get::<_, String>(0), r.get::<_, String>(1))
        }
    };
    let cancelled_now = |sub: &str| calls.lock().unwrap().iter().any(|(m, p, b)| m == "POST" && *p == format!("/subscriptions/{sub}/cancel") && b["cancel_at_cycle_end"] == json!(0));

    let (id, sub, pay) = paying("held").await;
    let (_, v, _) = ask("GET", format!("{at}/admin/api/accounts/{id}"), Some(&cookie), None).await;
    assert_eq!((&v["payments"][0]["id"], &v["payments"][0]["refunded"], &v["account"]["plan_by"]), (&json!(pay), &json!(0), &json!("billing")), "{v}");
    let (s, v, _) = post(format!("/admin/api/accounts/{id}/suspend"), json!({ "suspended": true })).await;
    assert_eq!((s, &v["subscription"]), (200, &json!("cancelled")), "{v}");
    assert!(cancelled_now(&sub), "at once");
    assert_eq!(state(id).await, ("free".into(), "cancelled".into()));

    let (id, sub, pay) = paying("ended").await;
    let (s, v, _) = post(format!("/admin/api/accounts/{id}/refund"), json!({ "payment": pay, "cancel": true })).await;
    assert_eq!((s, &v["cancelled"]), (200, &json!(true)), "{v}");
    assert!(calls.lock().unwrap().iter().any(|(m, p, _)| m == "POST" && *p == format!("/payments/{pay}/refund")));
    assert!(cancelled_now(&sub));
    assert_eq!(state(id).await, ("free".into(), "cancelled".into()));

    let (id, sub, pay) = paying("kept").await;
    let (s, v, _) = post(format!("/admin/api/accounts/{id}/refund"), json!({ "payment": pay })).await;
    assert_eq!((s, &v["cancelled"]), (200, &json!(false)), "{v}");
    assert!(!cancelled_now(&sub), "a refund alone leaves the plan");
    assert_eq!(state(id).await, ("build".into(), "active".into()));
    let _ = c;
}
