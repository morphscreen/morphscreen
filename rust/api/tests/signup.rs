//! Sign-up (roadmap N3) end to end, on a real database
//! (MORPHSCREEN_DATABASE_URL; skipped without it), with stand-ins on this
//! machine for Cloudflare Turnstile and the mail server.

mod common;

use axum::routing::post;
use axum::Router;
use common::{mail_server, mails_to, serve, Mails};
use morphscreen_api::mail::{Mailer, Unsent};
use morphscreen_api::meter::Meter;
use morphscreen_api::replay::{Pace, Recording, Replay};
use morphscreen_api::signup::Signup;
use morphscreen_api::{db, Api};
use serde_json::{json, Value};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::Arc;

async fn pool() -> Option<deadpool_postgres::Pool> {
    let Ok(url) = std::env::var("MORPHSCREEN_DATABASE_URL") else {
        eprintln!("skipped: set MORPHSCREEN_DATABASE_URL to run the sign-up tests");
        return None;
    };
    let pool = db::pool(&url).unwrap();
    db::migrate(&pool).await.unwrap();
    Some(pool)
}

/// Turnstile's siteverify: the token "pass" is a person, anything else isn't.
async fn turnstile() -> String {
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let at = format!("http://{}/siteverify", l.local_addr().unwrap());
    let router = Router::new().route(
        "/siteverify",
        post(|body: String| async move {
            let ok = body.contains("secret=test-secret") && body.contains("response=pass");
            axum::Json(json!({ "success": ok }))
        }),
    );
    tokio::spawn(async move { axum::serve(l, router).await.unwrap() });
    at
}

/// msapi with accounts, mail and sign-up open, behind a proxy (so
/// X-Forwarded-For is believed), and a recorded model to make a first call to.
async fn server(pool: &deadpool_postgres::Pool) -> (String, Mails) {
    let (at, mails, _) = server_with(pool, None).await;
    (at, mails)
}

/// The same, its mail counted against caps a day and a month when given;
/// with the mail server's URL.
async fn server_with(pool: &deadpool_postgres::Pool, caps: Option<(i32, i32)>) -> (String, Mails, String) {
    let (smtp, mails) = mail_server(Arc::new(AtomicBool::new(false))).await;
    let mut replay = Replay::new(Pace::None);
    replay.add("t/ok", Recording { text: "<Card title=\"Hi\">\nThere.\n</Card>\n".into(), ms: 0, tokens: 10, prompt_tokens: 10, truncated: false, packs: Vec::new() });
    let mut api = Api::new(Some(replay));
    api.trust_proxy = true;
    api.meter = Some(Arc::new(Meter::new(pool.clone())));
    let mailer = Mailer::new(&smtp, "MorphScreen <support@morphscreen.com>").unwrap();
    api.mailer = Some(Arc::new(match caps {
        Some((day, month)) => mailer.counted(pool.clone(), day, month),
        None => mailer,
    }));
    let mut s = Signup::default();
    s.turnstile = Some(("test-secret".into(), turnstile().await));
    s.app_url = "https://morphscreen.test".into();
    s.demo_url = Some("https://cal.example/demo".into());
    s.takes_mail = Arc::new(|d: String| Box::pin(async move { d != "nomail.test" }));
    api.signup = Arc::new(s);
    (serve(api).await, mails, smtp)
}

/// An address no other run uses.
fn unique(name: &str, domain: &str) -> String {
    static N: AtomicU32 = AtomicU32::new(0);
    format!("{name}{}x{}@{domain}", std::process::id(), N.fetch_add(1, Ordering::Relaxed))
}

async fn post_json(at: &str, path: &str, body: Value, from: &str) -> (u16, Value, reqwest::header::HeaderMap) {
    let res = reqwest::Client::new().post(format!("{at}{path}")).header("x-forwarded-for", from).body(body.to_string()).send().await.unwrap();
    let (status, headers) = (res.status().as_u16(), res.headers().clone());
    (status, res.json().await.unwrap_or(Value::Null), headers)
}

fn sign_up(email: &str, device: &str) -> Value {
    json!({ "email": email, "consent": "2026-10-26", "turnstile": "pass", "device": device, "from": { "ref": "hn", "utm_source": "launch", "evil": "x" } })
}

/// The token in the newest link mailed to `to`.
async fn link(mails: &Mails, to: &str, n: usize) -> (String, String) {
    let all = mails_to(mails, to, n).await;
    let mail = all.last().unwrap_or_else(|| panic!("no mail to {to}")).clone();
    let token = mail.split("/verify#t=").nth(1).unwrap().chars().take(64).collect();
    (token, mail)
}

fn reason(v: &Value) -> &str {
    v["error"]["type"].as_str().unwrap_or("")
}

async fn one(pool: &deadpool_postgres::Pool, sql: &str, email: &str) -> i64 {
    pool.get().await.unwrap().query_one(sql, &[&email]).await.unwrap().get(0)
}

/// From the form to a first call: a link, the account with its first key
/// and a session, the welcome mail, and a call that runs on that key.
#[tokio::test(flavor = "multi_thread")]
async fn a_sign_up_goes_from_the_form_to_a_first_call() {
    let Some(pool) = pool().await else { return };
    let (at, mails) = server(&pool).await;
    let email = unique("ana", "example.org");
    // A device no other run used: a second account from one is the next test's.
    let (s, v, _) = post_json(&at, "/v1/signup", sign_up(&email, &format!("dev-ana-{}-{}", std::process::id(), email.len())), "198.51.100.1").await;
    assert_eq!((s, &v), (202, &json!({ "sent": true })));
    let (token, mail) = link(&mails, &email, 1).await;
    assert!(mail.contains("Subject: Finish signing up to MorphScreen") && mail.contains(&format!("https://morphscreen.test/verify#t={token}")), "{mail}");

    let (s, v, headers) = post_json(&at, "/v1/signup/verify", json!({ "token": token }), "198.51.100.1").await;
    assert_eq!(s, 200, "{v}");
    assert_eq!((&v["email"], &v["new"], &v["project"]), (&json!(email), &json!(true), &json!("app")));
    let key = v["key"].as_str().unwrap().to_string();
    assert!(key.starts_with("ms_live_"));
    let cookie = headers.get("set-cookie").unwrap().to_str().unwrap();
    assert!(cookie.starts_with("ms_session=") && cookie.contains("HttpOnly") && cookie.contains("Secure") && cookie.contains("SameSite=Lax"), "{cookie}");
    let welcome = mails_to(&mails, &email, 2).await;
    assert!(welcome[1].contains("Subject: Your first MorphScreen call") && !welcome[1].contains(&key) && welcome[1].contains("https://cal.example/demo"), "{}", welcome[1]);

    // What the account holds: the consent, the address as one, where it came from, never the key itself.
    let c = pool.get().await.unwrap();
    let r = c.query_one("SELECT consent, verified_at IS NOT NULL, email_key, included_off, device IS NOT NULL FROM accounts WHERE email = $1", &[&email]).await.unwrap();
    assert_eq!((r.get::<_, String>(0), r.get::<_, bool>(1), r.get::<_, String>(2), r.get::<_, bool>(3), r.get::<_, bool>(4)), ("2026-10-26".into(), true, email.clone(), false, true));
    let from: Value = c.query_one("SELECT e.props FROM events e JOIN accounts a ON a.id = e.account_id WHERE a.email = $1 AND e.name = 'signed_up'", &[&email]).await.unwrap().get(0);
    assert_eq!(from, json!({ "ref": "hn", "utm_source": "launch" }), "only ref and utm_* are kept");
    assert_eq!(one(&pool, "SELECT count(*) FROM events e JOIN accounts a ON a.id = e.account_id WHERE a.email = $1 AND e.name = 'email_verified'", &email).await, 1);

    let res = reqwest::Client::new()
        .post(format!("{at}/v1/chat/completions"))
        .header("x-morphscreen-key", &key)
        .body(json!({ "model": "replay/t/ok", "messages": [{ "role": "user", "content": "Hi" }] }).to_string())
        .send()
        .await
        .unwrap();
    assert_eq!(res.status().as_u16(), 200, "the first call, on the new key");

    let (s, v, _) = post_json(&at, "/v1/signup/verify", json!({ "token": token }), "198.51.100.1").await;
    assert_eq!((s, reason(&v)), (410, "link_expired"), "a link works once");
}

/// One account to an address as people write it: the same address another
/// way gets a sign-in link, and opening it signs in, with no new key.
#[tokio::test(flavor = "multi_thread")]
async fn the_same_address_written_another_way_signs_in() {
    let Some(pool) = pool().await else { return };
    let (at, mails) = server(&pool).await;
    let base = unique("jane.doe", "gmail.com");
    let (local, _) = base.split_once('@').unwrap();
    let first = format!("{local}+news@gmail.com");
    assert_eq!(post_json(&at, "/v1/signup", sign_up(&first, "dev-jane"), "198.51.100.2").await.0, 202);
    let (token, _) = link(&mails, &first, 1).await;
    assert_eq!(post_json(&at, "/v1/signup/verify", json!({ "token": token }), "198.51.100.2").await.1["new"], json!(true));

    let again = format!("{}@googlemail.com", local.replace('.', ""));
    assert_eq!(post_json(&at, "/v1/signup", sign_up(&again, "dev-jane"), "198.51.100.2").await.0, 202, "the same answer as a new address gets");
    let (token, mail) = link(&mails, &again, 1).await;
    assert!(mail.contains("Subject: Your MorphScreen sign-in link"), "{mail}");
    let (s, v, headers) = post_json(&at, "/v1/signup/verify", json!({ "token": token }), "198.51.100.2").await;
    assert_eq!((s, &v["new"], v.get("key")), (200, &json!(false), None), "{v}");
    assert!(headers.get("set-cookie").is_some(), "a sign-in is a session");
    let key = format!("{}@gmail.com", local.replace('.', ""));
    assert_eq!(one(&pool, "SELECT count(*) FROM accounts WHERE email_key = $1", &key).await, 1);
}

/// Who may not: throwaway domains, domains that take no mail, a failed bot
/// check, no consent, no address; a fourth link in an hour; an eleventh
/// sign-up from one network.
#[tokio::test(flavor = "multi_thread")]
async fn who_may_not_sign_up() {
    let Some(pool) = pool().await else { return };
    let (at, mails) = server(&pool).await;
    let cases = [
        (sign_up(&unique("a", "mailinator.com"), "d"), 400, "email_not_allowed"),
        (sign_up(&unique("a", "x.mailinator.com"), "d"), 400, "email_not_allowed"),
        (sign_up(&unique("a", "nomail.test"), "d"), 400, "email_takes_no_mail"),
        (json!({ "email": unique("a", "example.org"), "consent": "2026-10-26", "turnstile": "fail" }), 403, "bot_check_failed"),
        (json!({ "email": unique("a", "example.org"), "consent": "2026-10-26" }), 400, "bot_check_required"),
        (json!({ "email": unique("a", "example.org"), "turnstile": "pass" }), 400, "consent_required"),
        (json!({ "email": "not an address", "consent": "2026-10-26", "turnstile": "pass" }), 400, "invalid_email"),
    ];
    for (k, (body, status, why)) in cases.into_iter().enumerate() {
        let (s, v, _) = post_json(&at, "/v1/signup", body, &format!("203.0.113.{k}")).await;
        assert_eq!((s, reason(&v)), (status, why), "{v}");
    }
    assert_eq!(post_json(&at, "/v1/signup", json!("[]"), "203.0.113.50").await.0, 400);

    let email = unique("busy", "example.org");
    for k in 0..3 {
        assert_eq!(post_json(&at, "/v1/signup", sign_up(&email, "d"), &format!("192.0.2.{}", 100 + k)).await.0, 202);
    }
    let (s, v, _) = post_json(&at, "/v1/signup", sign_up(&email, "d"), "192.0.2.110").await;
    assert_eq!((s, reason(&v)), (429, "too_many_links"));
    assert_eq!(mails_to(&mails, &email, 3).await.len(), 3);

    for k in 0..10 {
        assert_eq!(post_json(&at, "/v1/signup", sign_up(&unique("net", "example.org"), "d"), &format!("100.64.7.{k}")).await.0, 202);
    }
    let (s, v, _) = post_json(&at, "/v1/signup", sign_up(&unique("net", "example.org"), "d"), "100.64.7.99").await;
    assert_eq!((s, reason(&v)), (429, "too_many_sign_ups"));
    assert_eq!(post_json(&at, "/v1/signup", sign_up(&unique("net", "example.org"), "d"), "100.64.8.1").await.0, 202, "another network");

    let (s, v, _) = post_json(&at, "/v1/signup/verify", json!({ "token": "ab".repeat(32) }), "100.64.8.1").await;
    assert_eq!((s, reason(&v)), (410, "link_expired"), "a token we never made");
    let (s, v, _) = post_json(&at, "/v1/signup/verify", json!({ "token": "nope" }), "100.64.8.1").await;
    assert_eq!((s, reason(&v)), (400, "invalid_token"));
}

/// A second free account from one device: the first keeps its calls on our
/// key, the second has none (included.rs turns its calls down).
#[tokio::test(flavor = "multi_thread")]
async fn a_second_account_from_one_device_gets_no_calls_on_our_key() {
    let Some(pool) = pool().await else { return };
    let (at, mails) = server(&pool).await;
    let device = format!("dev-shared-{}", std::process::id());
    let (a, b) = (unique("first", "example.org"), unique("second", "example.org"));
    for e in [&a, &b] {
        assert_eq!(post_json(&at, "/v1/signup", sign_up(e, &device), "198.51.100.3").await.0, 202);
        let (token, _) = link(&mails, e, 1).await;
        assert_eq!(post_json(&at, "/v1/signup/verify", json!({ "token": token }), "198.51.100.3").await.0, 200);
    }
    let off = |e: String| {
        let pool = pool.clone();
        async move { pool.get().await.unwrap().query_one("SELECT included_off FROM accounts WHERE email = $1", &[&e]).await.unwrap().get::<_, bool>(0) }
    };
    assert_eq!((off(a.clone()).await, off(b.clone()).await), (false, true));
}

/// A deletion request: a link to the address, and opening it removes the
/// account and everything it held. An address with no account gets no mail
/// and the same answer.
#[tokio::test(flavor = "multi_thread")]
async fn a_deletion_request_removes_everything() {
    let Some(pool) = pool().await else { return };
    let (at, mails) = server(&pool).await;
    let email = unique("gone", "example.org");
    assert_eq!(post_json(&at, "/v1/signup", sign_up(&email, "dev-gone"), "198.51.100.4").await.0, 202);
    let (token, _) = link(&mails, &email, 1).await;
    let key = post_json(&at, "/v1/signup/verify", json!({ "token": token }), "198.51.100.4").await.1["key"].as_str().unwrap().to_string();
    reqwest::Client::new()
        .post(format!("{at}/v1/chat/completions"))
        .header("x-morphscreen-key", &key)
        .body(json!({ "model": "replay/t/ok", "messages": [{ "role": "user", "content": "Hi" }] }).to_string())
        .send()
        .await
        .unwrap();
    let id = one(&pool, "SELECT id FROM accounts WHERE email = $1", &email).await;
    let c = pool.get().await.unwrap();
    let count = |sql: &'static str| {
        let c = &c;
        async move { c.query_one(sql, &[&id]).await.unwrap().get::<_, i64>(0) }
    };
    assert!(count("SELECT count(*) FROM calls WHERE account_id = $1").await >= 1);

    let nobody = unique("nobody", "example.org");
    assert_eq!(post_json(&at, "/v1/account/delete", json!({ "email": nobody, "turnstile": "pass" }), "198.51.100.4").await.0, 202);
    let (s, _, _) = post_json(&at, "/v1/account/delete", json!({ "email": email, "turnstile": "pass" }), "198.51.100.4").await;
    assert_eq!(s, 202);
    let (token, mail) = link(&mails, &email, 3).await;
    assert!(mail.contains("Subject: Confirm deleting your MorphScreen account"), "{mail}");
    let (s, v, _) = post_json(&at, "/v1/signup/verify", json!({ "token": token }), "198.51.100.4").await;
    assert_eq!((s, &v), (200, &json!({ "deleted": true })));
    for sql in [
        "SELECT count(*) FROM accounts WHERE id = $1",
        "SELECT count(*) FROM projects WHERE account_id = $1",
        "SELECT count(*) FROM calls WHERE account_id = $1",
        "SELECT count(*) FROM usage_daily WHERE account_id = $1",
        "SELECT count(*) FROM sessions WHERE account_id = $1",
    ] {
        assert_eq!(count(sql).await, 0, "{sql}");
    }
    // What happened stays counted, with nothing of the account but its number.
    assert!(count("SELECT count(*) FROM events WHERE account_id = $1 AND name = 'signed_up'").await >= 1, "the sign-up still counts");
    assert_eq!(one(&pool, "SELECT count(*) FROM magic_links WHERE email = $1", &email).await, 0);
    let res = reqwest::Client::new().post(format!("{at}/v1/chat/completions")).header("x-morphscreen-key", &key).body(json!({ "model": "replay/t/ok", "messages": [{ "role": "user", "content": "Hi" }] }).to_string()).send().await.unwrap();
    assert_eq!(res.status().as_u16(), 401, "its key is gone with it");
    // Links go out before the answer does, so there's nothing to wait for.
    assert!(mails.lock().unwrap().iter().all(|(to, _)| *to != nobody), "no mail to an address with no account");
    assert!(mails_to(&mails, &email, 4).await.last().unwrap().contains("Subject: Your MorphScreen account is deleted"));
}

/// A suspended account's sign-in link says so, rather than starting a
/// session the dashboard then turns away with no word.
#[tokio::test(flavor = "multi_thread")]
async fn a_suspended_account_is_told_so_at_sign_in() {
    let Some(pool) = pool().await else { return };
    let (at, mails) = server(&pool).await;
    let email = unique("held", "example.org");
    morphscreen_api::accounts::create_account(&pool, &email, "free").await.unwrap();
    pool.get().await.unwrap().execute("UPDATE accounts SET suspended = true, verified_at = now() WHERE email = $1", &[&email]).await.unwrap();
    assert_eq!(post_json(&at, "/v1/signup", sign_up(&email, "dev-held"), "198.51.100.70").await.0, 202);
    let (token, _) = link(&mails, &email, 1).await;
    let (s, v, h) = post_json(&at, "/v1/signup/verify", json!({ "token": token }), "198.51.100.70").await;
    assert_eq!((s, reason(&v)), (403, "account_suspended"), "{v}");
    assert!(h.get("set-cookie").is_none(), "no session");
}

async fn status(at: &str) -> Value {
    reqwest::get(format!("{at}/v1/signup/status")).await.unwrap().json().await.unwrap()
}

/// The provider sends 100 a day: other mail stops a fifth short, a link may
/// take the last one, then sign-in by mail pauses (the same answer for any
/// address, before anything else is checked) and comes back the next day.
#[tokio::test(flavor = "multi_thread")]
async fn sign_in_by_mail_pauses_when_the_days_mail_is_used_and_comes_back_the_next_day() {
    let Some(pool) = pool().await else { return };
    let (at, mails, smtp) = server_with(&pool, Some((5, 0))).await;
    assert_eq!(status(&at).await, json!({ "email": "open" }));

    // The same server's other mail: 4 of the day's 5.
    let other = Mailer::new(&smtp, "MorphScreen <support@morphscreen.com>").unwrap().counted(pool.clone(), 5, 0);
    for _ in 0..4 {
        other.send(&unique("note", "example.org"), "A note", "Hi.\n".into()).await.unwrap();
    }
    let tomorrow: String = pool.get().await.unwrap().query_one("SELECT ((now() AT TIME ZONE 'utc')::date + 1)::text", &[]).await.unwrap().get(0);
    let until = format!("{tomorrow}T00:00:00Z");
    match other.send(&unique("note", "example.org"), "A note", "Hi.\n".into()).await {
        Err(Unsent::Used { until: u }) => assert_eq!(u, until),
        r => panic!("a fifth mail that isn't a link went: {r:?}"),
    }

    // A link takes the last one.
    let email = unique("lena", "example.org");
    let device = format!("dev-lena-{}-{}", std::process::id(), email.len());
    let (s, v, _) = post_json(&at, "/v1/signup", sign_up(&email, &device), "198.51.100.40").await;
    assert_eq!(s, 202, "{v}");
    assert_eq!(mails_to(&mails, &email, 1).await.len(), 1);

    // Then none: told before the bot check, and the same for an address with no account.
    let mut failing = sign_up(&unique("mo", "example.org"), &device);
    failing["turnstile"] = json!("fail");
    let (s, v, _) = post_json(&at, "/v1/signup", failing, "198.51.100.40").await;
    assert_eq!((s, reason(&v)), (503, "email_paused"), "{v}");
    assert!(v["error"]["message"].as_str().unwrap().contains("continue with GitHub"), "{v}");
    let (s, v, _) = post_json(&at, "/v1/account/delete", json!({ "email": unique("nobody", "example.org"), "turnstile": "pass" }), "198.51.100.40").await;
    assert_eq!((s, reason(&v)), (503, "email_paused"), "{v}");
    assert_eq!(status(&at).await, json!({ "email": "paused", "until": until }));

    // The next day: today's count becomes yesterday's.
    let server = smtp.trim_start_matches("smtp://").to_string();
    pool.get().await.unwrap().execute("UPDATE mail_daily SET day = day - 1 WHERE server = $1", &[&server]).await.unwrap();
    let (s, v, _) = post_json(&at, "/v1/signup", sign_up(&email, &device), "198.51.100.40").await;
    assert_eq!(s, 202, "{v}");
    assert_eq!(mails_to(&mails, &email, 2).await.len(), 2);
    assert_eq!(status(&at).await, json!({ "email": "open" }));
    let sent: i32 = pool.get().await.unwrap().query_one("SELECT sent FROM mail_daily WHERE server = $1 AND day = (now() AT TIME ZONE 'utc')::date", &[&server]).await.unwrap().get(0);
    assert_eq!(sent, 1);
}
