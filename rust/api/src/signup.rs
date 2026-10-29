//! Sign-up (roadmap N3): an address, a magic link to it, and on opening the
//! link an account with its first key and a session. Who may sign up
//! (decided 2026-10-26): a person past Cloudflare Turnstile, at an address
//! that keeps mail (no throwaway domain, a domain that takes mail), one
//! account to an address as people write it (Gmail's dots and any +tag are
//! the same address), a few sign-ups a day from one network and a few links
//! an hour to one address. A second free account from one device
//! (FingerprintJS's visitor id, hashed with a pepper of ours) gets no calls
//! on our key. A link for an address that has an account signs in instead,
//! and no answer says whether an address has one.
//!
//!   POST /v1/signup          {email, consent, turnstile, device, from}   a link to sign up, or in
//!   GET  /v1/signup/status                                               whether links can be mailed today
//!   POST /v1/signup/verify   {token}                                     the account, its first key, a session
//!   POST /v1/account/delete  {email, turnstile}                          a link that deletes everything
//!
//! Links stop when the day's mail is used (mail.rs) and come back at
//! midnight UTC; GitHub (github.rs) goes on.

use crate::events::{track, About, Event};
use crate::{accounts, Api, Client, Failure};
use axum::body::Bytes;
use axum::extract::State;
use axum::http::{header, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::{Extension, Json};
use futures::future::BoxFuture;
use serde_json::{json, Map, Value};
use sha2::{Digest, Sha256};
use std::collections::hash_map::RandomState;
use std::collections::{HashMap, HashSet};
use std::hash::BuildHasher;
use std::io::Read;
use std::net::IpAddr;
use std::sync::{Arc, Mutex, OnceLock};

/// Sign-ups and deletion requests a day from one network (a /24, or a /48).
pub const PER_NETWORK: u32 = 10;
/// Links an hour to one address.
pub const LINKS_PER_HOUR: i64 = 3;
/// Links opened a day from one network (a team signing up together, retries).
pub const VERIFIES_PER_NETWORK: u32 = 60;
/// How long a link works, and a session lasts.
const LINK_MINUTES: i32 = 15;
const SESSION_DAYS: i32 = 30;

/// The throwaway domains (github.com/disposable-email-domains, CC0;
/// tools/disposable-domains.sh refreshes the file).
const DISPOSABLE: &str = include_str!("../data/disposable-domains.txt");

type MailCheck = Arc<dyn Fn(String) -> BoxFuture<'static, bool> + Send + Sync>;

pub struct Signup {
    /// Cloudflare Turnstile's secret and where it's checked; without one, sign-up is closed.
    pub turnstile: Option<(String, String)>,
    /// Where a magic link opens: the site's page that sends its token here.
    pub app_url: String,
    /// The onboarding mail's Book a demo link, when there is one.
    pub demo_url: Option<String>,
    /// Whether a domain takes mail; a test's stand-in.
    pub takes_mail: MailCheck,
    http: reqwest::Client,
    /// Today's requests by hashed network: (day, network -> count), for
    /// sign-ups and for links opened.
    networks: Mutex<(i64, HashMap<u64, u32>)>,
    verifies: Mutex<(i64, HashMap<u64, u32>)>,
    hasher: RandomState,
    pepper: tokio::sync::OnceCell<Vec<u8>>,
    /// The last answer to GET /v1/signup/status and when it was looked up:
    /// a page load doesn't reach the database more than once in a while.
    status: Mutex<Option<(std::time::Instant, Value)>>,
}

impl Default for Signup {
    fn default() -> Signup {
        Signup {
            turnstile: None,
            app_url: "https://morphscreen.com".into(),
            demo_url: None,
            takes_mail: Arc::new(|domain| Box::pin(domain_takes_mail(domain))),
            http: reqwest::Client::builder().timeout(std::time::Duration::from_secs(10)).build().expect("HTTP client"),
            networks: Mutex::default(),
            verifies: Mutex::default(),
            hasher: RandomState::new(),
            pepper: tokio::sync::OnceCell::new(),
            status: Mutex::default(),
        }
    }
}

impl Signup {
    /// From the environment: MORPHSCREEN_TURNSTILE_SECRET (and _URL, for a
    /// stand-in), MORPHSCREEN_APP_URL, MORPHSCREEN_DEMO_URL.
    pub fn from_env() -> Signup {
        let var = |n: &str| std::env::var(n).ok().map(|v| v.trim().to_string()).filter(|v| !v.is_empty());
        let mut s = Signup::default();
        if let Some(secret) = var("MORPHSCREEN_TURNSTILE_SECRET") {
            s.turnstile = Some((secret, var("MORPHSCREEN_TURNSTILE_URL").unwrap_or_else(|| "https://challenges.cloudflare.com/turnstile/v0/siteverify".into())));
        }
        if let Some(u) = var("MORPHSCREEN_APP_URL") {
            s.app_url = u.trim_end_matches('/').to_string();
        }
        s.demo_url = var("MORPHSCREEN_DEMO_URL");
        s
    }

    /// The answer GET /v1/signup/status gives for the next 10 seconds.
    fn remember(&self, v: Value) {
        *self.status.lock().unwrap() = Some((std::time::Instant::now(), v));
    }

    /// Counts a request from `ip`'s network today; false past its share.
    /// This machine's own address (tests, a local run) isn't counted.
    fn network(&self, ip: IpAddr) -> bool {
        self.count(&self.networks, ip, PER_NETWORK)
    }

    /// The same for links opened.
    pub(crate) fn verify_network(&self, ip: IpAddr) -> bool {
        self.count(&self.verifies, ip, VERIFIES_PER_NETWORK)
    }

    fn count(&self, counts: &Mutex<(i64, HashMap<u64, u32>)>, ip: IpAddr, most: u32) -> bool {
        if ip.is_loopback() {
            return true;
        }
        let net = match ip {
            IpAddr::V4(v4) => self.hasher.hash_one(&v4.octets()[..3]),
            IpAddr::V6(v6) => self.hasher.hash_one(&v6.segments()[..3]),
        };
        let day = crate::meter::now_secs() / 86_400;
        let mut n = counts.lock().unwrap();
        if n.0 != day {
            *n = (day, HashMap::new());
        }
        let count = n.1.entry(net).or_default();
        *count += 1;
        *count <= most
    }

    /// Whether Turnstile says a person sent this token.
    async fn human(&self, token: &str, ip: IpAddr) -> Result<bool, String> {
        let (secret, url) = self.turnstile.as_ref().ok_or("no Turnstile secret")?;
        let r = self.http.post(url).form(&[("secret", secret.as_str()), ("response", token), ("remoteip", &ip.to_string())]).send().await.map_err(|e| e.to_string())?;
        let v: Value = r.json().await.map_err(|e| e.to_string())?;
        Ok(v["success"].as_bool() == Some(true))
    }

    /// The device pepper: made once, kept in the database.
    pub(crate) async fn pepper(&self, pool: &deadpool_postgres::Pool) -> Result<Vec<u8>, String> {
        self.pepper
            .get_or_try_init(|| async {
                let c = pool.get().await.map_err(|e| e.to_string())?;
                c.execute("INSERT INTO settings (name, value) VALUES ('device_pepper', $1) ON CONFLICT DO NOTHING", &[&random(32)]).await.map_err(crate::db::said)?;
                let r = c.query_one("SELECT value FROM settings WHERE name = 'device_pepper'", &[]).await.map_err(crate::db::said)?;
                Ok::<_, String>(r.get::<_, Vec<u8>>(0))
            })
            .await
            .cloned()
    }
}

pub(crate) fn random(n: usize) -> Vec<u8> {
    let mut b = vec![0u8; n];
    std::fs::File::open("/dev/urandom").and_then(|mut f| f.read_exact(&mut b)).expect("random bytes");
    b
}

pub(crate) fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn unhex(s: &str) -> Option<Vec<u8>> {
    (s.len() % 2 == 0 && s.bytes().all(|c| c.is_ascii_hexdigit())).then(|| (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap()).collect())
}

/// An address as we take it: lower case, plain ASCII, a domain with a dot
/// and a real top-level part. None for anything else.
pub fn address(email: &str) -> Option<String> {
    let e = email.trim().to_lowercase();
    if e.len() > 254 || !e.is_ascii() || e.chars().any(|c| c.is_whitespace() || c.is_control() || "<>\"(),;:\\[]".contains(c)) {
        return None;
    }
    let (local, domain) = e.rsplit_once('@')?;
    if local.is_empty() || local.len() > 64 || local.contains('@') || local.starts_with('.') || local.ends_with('.') || local.contains("..") {
        return None;
    }
    let labels: Vec<&str> = domain.split('.').collect();
    let label_ok = |l: &&str| !l.is_empty() && l.len() <= 63 && !l.starts_with('-') && !l.ends_with('-') && l.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-');
    let tld = labels.last()?;
    (labels.len() >= 2 && labels.iter().all(label_ok) && tld.len() >= 2 && tld.bytes().all(|c| c.is_ascii_alphabetic())).then_some(e)
}

/// The address as one account: Gmail's dots and any +tag dropped
/// (jane.doe+2@gmail.com is janedoe@gmail.com).
pub fn email_key(email: &str) -> String {
    let e = email.trim().to_lowercase();
    let Some((local, domain)) = e.rsplit_once('@') else { return e };
    let local = local.split('+').next().unwrap_or(local);
    if domain == "gmail.com" || domain == "googlemail.com" {
        format!("{}@gmail.com", local.replace('.', ""))
    } else {
        format!("{local}@{domain}")
    }
}

/// Whether a domain, or one it's under, is a throwaway one.
pub fn disposable(domain: &str) -> bool {
    static SET: OnceLock<HashSet<&'static str>> = OnceLock::new();
    let set = SET.get_or_init(|| DISPOSABLE.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')).collect());
    let mut d = domain;
    loop {
        if set.contains(d) {
            return true;
        }
        match d.split_once('.') {
            Some((_, rest)) if rest.contains('.') => d = rest,
            _ => return false,
        }
    }
}

/// Whether a domain takes mail: an MX that isn't the null one (RFC 7505),
/// or with none, an address record. A lookup that fails for any other
/// reason lets the address through: a slow resolver mustn't turn people away.
pub async fn domain_takes_mail(domain: String) -> bool {
    use hickory_resolver::TokioResolver;
    static RESOLVER: OnceLock<Option<TokioResolver>> = OnceLock::new();
    let Some(r) = RESOLVER.get_or_init(|| TokioResolver::builder_tokio().ok().and_then(|b| b.build().ok())) else { return true };
    let name = format!("{domain}.");
    match r.mx_lookup(name.as_str()).await {
        Ok(mx) => mx.answers().iter().any(|r| matches!(&r.data, hickory_resolver::proto::rr::RData::MX(m) if !m.exchange.is_root())),
        Err(e) if e.is_nx_domain() => false,
        Err(e) if e.is_no_records_found() => r.lookup_ip(name.as_str()).await.is_ok_and(|ips| ips.iter().next().is_some()),
        Err(e) => {
            eprintln!("sign-up: mail check on a domain: {e}");
            true
        }
    }
}

/// The JSON object a request sent.
pub(crate) fn object(body: Result<Bytes, axum::extract::rejection::BytesRejection>) -> Result<Map<String, Value>, Failure> {
    let raw = crate::body(body)?;
    match serde_json::from_slice::<Value>(&raw) {
        Ok(Value::Object(o)) => Ok(o),
        _ => Err(Failure::bad("invalid_json", "the body is a JSON object")),
    }
}

/// The account a dashboard session belongs to, and its address (the
/// ms_session cookie that opening a link sets).
pub async fn session_account(api: &Api, headers: &axum::http::HeaderMap) -> Result<(i64, String), Failure> {
    let nobody = || Failure::new(StatusCode::UNAUTHORIZED, "sign_in_required", "sign in first");
    let token = cookie(headers, "ms_session").ok_or_else(nobody)?;
    let pool = &api.meter.as_ref().ok_or_else(closed)?.pool;
    let c = pool.get().await.map_err(|e| Failure::new(StatusCode::SERVICE_UNAVAILABLE, "accounts_unavailable", e.to_string()))?;
    let r = c
        .query_opt(
            "SELECT a.id, a.email FROM sessions s JOIN accounts a ON a.id = s.account_id WHERE s.hash = $1 AND s.kind = 'dashboard' AND s.expires_at > now() AND NOT a.suspended",
            &[&accounts::hash(&token)],
        )
        .await
        .map_err(|e| Failure::new(StatusCode::SERVICE_UNAVAILABLE, "accounts_unavailable", crate::db::said(e)))?
        .ok_or_else(nobody)?;
    Ok((r.get(0), r.get(1)))
}

/// A cookie's value.
pub(crate) fn cookie(headers: &axum::http::HeaderMap, name: &str) -> Option<String> {
    let prefix = format!("{name}=");
    headers.get_all(header::COOKIE).iter().filter_map(|v| v.to_str().ok()).flat_map(|v| v.split(';')).find_map(|c| c.trim().strip_prefix(prefix.as_str()).map(str::to_string)).filter(|v| !v.is_empty())
}

pub(crate) fn closed() -> Failure {
    Failure::new(StatusCode::SERVICE_UNAVAILABLE, "sign_up_closed", "sign-up isn't open on this server")
}

/// A string field of at most `max` characters, or None.
pub(crate) fn field<'a>(o: &'a Map<String, Value>, name: &str, max: usize) -> Option<&'a str> {
    o.get(name).and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty() && s.chars().count() <= max)
}

/// The checks a request that sends mail passes first: a person, from a
/// network with its share left.
pub(crate) async fn gate(api: &Api, o: &Map<String, Value>, ip: IpAddr) -> Result<(), Failure> {
    let token = field(o, "turnstile", 2048).ok_or_else(|| Failure::bad("bot_check_required", "turnstile is the token Cloudflare Turnstile gave the page"))?;
    if !api.signup.network(ip) {
        return Err(Failure::new(StatusCode::TOO_MANY_REQUESTS, "too_many_sign_ups", "too many sign-ups from this network today: try again tomorrow, or write to support@morphscreen.com"));
    }
    match api.signup.human(token, ip).await {
        Ok(true) => Ok(()),
        Ok(false) => Err(Failure::new(StatusCode::FORBIDDEN, "bot_check_failed", "the bot check didn't pass: reload the page and try again")),
        Err(e) => {
            eprintln!("sign-up: Turnstile: {e}");
            Err(Failure::new(StatusCode::SERVICE_UNAVAILABLE, "bot_check_unavailable", "the bot check can't be reached just now: try again in a minute"))
        }
    }
}

/// Links can't be mailed until `until` (RFC 3339): the day's mail is used.
fn paused(purpose: &str, until: &str) -> Failure {
    let when = readable(until);
    let message = match purpose {
        "delete" => format!("email links are unavailable until {when}: try again then, or write to support@morphscreen.com"),
        _ => format!("email sign-in is unavailable until {when}: continue with GitHub, or try again then"),
    };
    Failure::new(StatusCode::SERVICE_UNAVAILABLE, "email_paused", message)
}

/// "2026-10-31T00:00:00Z" as "00:00 UTC on 31 October".
fn readable(until: &str) -> String {
    const MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
    let mut d = until.get(..10).unwrap_or("").split('-').map(|n| n.parse::<usize>().unwrap_or(0)).skip(1);
    match (d.next(), d.next()) {
        (Some(m @ 1..=12), Some(day)) => format!("00:00 UTC on {day} {}", MONTHS[m - 1]),
        _ => format!("{until} UTC"),
    }
}

/// Paused links, told before anything else is looked at, so the answer is
/// the same whether or not the address has an account.
async fn mail_open(api: &Api, purpose: &str) -> Result<(), Failure> {
    let mailer = api.mailer.as_ref().ok_or_else(closed)?;
    let until = mailer.paused(crate::mail::Kind::Link).await.map_err(unavailable)?;
    api.signup.remember(mail_status(until.as_deref()));
    match until {
        None => Ok(()),
        Some(until) => Err(paused(purpose, &until)),
    }
}

fn mail_status(until: Option<&str>) -> Value {
    match until {
        None => json!({ "email": "open" }),
        Some(until) => json!({ "email": "paused", "until": until }),
    }
}

/// GET /v1/signup/status: whether sign-in links can be mailed now, and if
/// not, until when. Looked up at most every 10 seconds.
pub async fn status(State(api): State<Arc<Api>>) -> Result<Response, Failure> {
    let cached = api.signup.status.lock().unwrap().clone().filter(|(at, _)| at.elapsed() < std::time::Duration::from_secs(10));
    let v = match cached {
        Some((_, v)) => v,
        None => {
            let v = match (&api.mailer, api.meter.is_some() && api.signup.turnstile.is_some()) {
                (Some(m), true) => mail_status(m.paused(crate::mail::Kind::Link).await.map_err(unavailable)?.as_deref()),
                _ => json!({ "email": "closed" }),
            };
            api.signup.remember(v.clone());
            v
        }
    };
    Ok(([(header::CACHE_CONTROL, "no-store")], Json(v)).into_response())
}

/// Makes a link for `email` and mails it; at most LINKS_PER_HOUR an hour to one address.
async fn send_link(api: &Api, purpose: &str, email: &str, key: &str, props: Value) -> Result<(), Failure> {
    let (pool, mailer) = (&api.meter.as_ref().ok_or_else(closed)?.pool, api.mailer.as_ref().ok_or_else(closed)?);
    let c = pool.get().await.map_err(|e| unavailable(e.to_string()))?;
    let recent: i64 = c.query_one("SELECT count(*) FROM magic_links WHERE email_key = $1 AND created_at > now() - interval '1 hour'", &[&key]).await.map_err(|e| unavailable(crate::db::said(e)))?.get(0);
    if recent >= LINKS_PER_HOUR {
        return Err(Failure::new(StatusCode::TOO_MANY_REQUESTS, "too_many_links", "a few links went to this address in the last hour: use the newest, or try again later"));
    }
    let token = hex(&random(32));
    let h = accounts::hash(&token);
    c.execute(
        "INSERT INTO magic_links (hash, purpose, email, email_key, props, expires_at) VALUES ($1, $2, $3, $4, $5, now() + make_interval(mins => $6))",
        &[&h, &purpose, &email, &key, &props, &LINK_MINUTES],
    )
    .await
    .map_err(|e| unavailable(crate::db::said(e)))?;
    let link = format!("{}/verify#t={token}", api.signup.app_url);
    let (subject, first) = match purpose {
        "signup" => ("Finish signing up to MorphScreen", "Open this link to finish signing up and get your first API key:"),
        "signin" => ("Your MorphScreen sign-in link", "Open this link to sign in to MorphScreen:"),
        _ => ("Confirm deleting your MorphScreen account", "Open this link to delete your MorphScreen account and everything it holds. This can't be undone:"),
    };
    let text = format!("Hi,\n\n{first}\n\n{link}\n\nIt works once, for {LINK_MINUTES} minutes. If you didn't ask for it, ignore this mail: nothing happens without the link.\n\nMorphScreen\n");
    if let Err(e) = mailer.send_link(email, subject, text).await {
        eprintln!("sign-up: a {purpose} link: {e}");
        let _ = c.execute("DELETE FROM magic_links WHERE hash = $1", &[&h]).await;
        if let crate::mail::Unsent::Used { until } = &e {
            api.signup.remember(mail_status(Some(until)));
        }
        return Err(match e {
            crate::mail::Unsent::Used { until } => paused(purpose, &until),
            crate::mail::Unsent::Failed(_) => Failure::new(StatusCode::SERVICE_UNAVAILABLE, "mail_unavailable", "the mail couldn't be sent just now: try again in a minute"),
        });
    }
    Ok(())
}

fn sent() -> Response {
    (StatusCode::ACCEPTED, Json(json!({ "sent": true }))).into_response()
}

/// POST /v1/signup: a link to sign up, or to sign in when the address has an account.
pub async fn signup(State(api): State<Arc<Api>>, Extension(Client(ip)): Extension<Client>, body: Result<Bytes, axum::extract::rejection::BytesRejection>) -> Result<Response, Failure> {
    if api.meter.is_none() || api.mailer.is_none() || api.signup.turnstile.is_none() {
        return Err(closed());
    }
    let o = object(body)?;
    let email = o.get("email").and_then(Value::as_str).and_then(address).ok_or_else(|| Failure::bad("invalid_email", "email is an address, like you@example.com"))?;
    let consent = field(&o, "consent", 40).ok_or_else(|| Failure::bad("consent_required", "consent is the version of the terms and privacy notice agreed to"))?.to_string();
    mail_open(&api, "signup").await?;
    gate(&api, &o, ip).await?;
    let domain = email.rsplit_once('@').map_or("", |(_, d)| d).to_string();
    if disposable(&domain) {
        return Err(Failure::bad("email_not_allowed", "sign up with an address you keep: throwaway domains can't have an account"));
    }
    if !(api.signup.takes_mail)(domain).await {
        return Err(Failure::bad("email_takes_no_mail", "that address's domain takes no mail"));
    }
    let key = email_key(&email);
    let pool = &api.meter.as_ref().ok_or_else(closed)?.pool;
    let c = pool.get().await.map_err(|e| unavailable(e.to_string()))?;
    let exists = c.query_opt("SELECT 1 FROM accounts WHERE email_key = $1", &[&key]).await.map_err(|e| unavailable(crate::db::said(e)))?.is_some();
    drop(c);
    let props = sign_up_props(&api, &o, ip, consent).await?;
    send_link(&api, if exists { "signin" } else { "signup" }, &email, &key, props).await?;
    Ok(sent())
}

/// What a suspended account hears when it tries to sign in.
pub(crate) fn suspended() -> Failure {
    Failure::new(StatusCode::FORBIDDEN, "account_suspended", "this account is suspended: write to support@morphscreen.com")
}

pub(crate) fn unavailable(e: String) -> Failure {
    Failure::new(StatusCode::SERVICE_UNAVAILABLE, "accounts_unavailable", format!("accounts can't be reached just now; try again ({e})"))
}

/// What a new account will hold, from the page's request: the consent, the
/// device's hash, where the sign-up came from (ref, utm_*), the country.
pub(crate) async fn sign_up_props(api: &Api, o: &Map<String, Value>, ip: IpAddr, consent: String) -> Result<Value, Failure> {
    let pool = &api.meter.as_ref().ok_or_else(closed)?.pool;
    let device = match field(o, "device", 200) {
        Some(d) => {
            let pepper = api.signup.pepper(pool).await.map_err(unavailable)?;
            Some(hex(&Sha256::digest([pepper.as_slice(), b"|", d.as_bytes()].concat())))
        }
        None => None,
    };
    let from: Map<String, Value> = o
        .get("from")
        .and_then(Value::as_object)
        .map(|f| f.iter().filter(|(k, v)| (k.as_str() == "ref" || k.starts_with("utm_")) && k.len() <= 20 && v.as_str().is_some_and(|s| s.chars().count() <= 200)).take(8).map(|(k, v)| (k.clone(), v.clone())).collect())
        .unwrap_or_default();
    let country = api.countries.as_ref().and_then(|c| c.country(ip));
    Ok(json!({ "consent": consent, "device": device, "from": from, "country": country }))
}

/// A new free account from a sign-up's props, with its first project: a
/// second from one device gets no calls on our key. GitHub's id when it
/// came that way. Its sign-up and verified address are events.
pub(crate) async fn open_account(t: &deadpool_postgres::Transaction<'_>, email: &str, key: &str, props: &Value, github: Option<i64>) -> Result<(i64, i64), Failure> {
    let db = |e: tokio_postgres::Error| unavailable(crate::db::said(e));
    let device = props["device"].as_str().and_then(unhex);
    let shared: bool = match &device {
        Some(d) => t.query_one("SELECT EXISTS (SELECT 1 FROM accounts WHERE device = $1)", &[d]).await.map_err(db)?.get(0),
        None => false,
    };
    let consent = props["consent"].as_str().unwrap_or("").to_string();
    let id: i64 = t
        .query_one(
            "INSERT INTO accounts (email, email_key, plan, verified_at, consent, consented_at, device, included_off, github_id) VALUES ($1, $2, 'free', now(), $3, now(), $4, $5, $6) RETURNING id",
            &[&email, &key, &consent, &device, &shared, &github],
        )
        .await
        .map_err(db)?
        .get(0);
    let project: i64 = t.query_one("INSERT INTO projects (account_id, name) VALUES ($1, 'app') RETURNING id", &[&id]).await.map_err(db)?.get(0);
    let country = props["country"].as_str();
    let about = About { account: Some(id), project: Some(project), country };
    let mut from = props["from"].clone();
    if github.is_some() {
        from["with"] = json!("github");
    }
    track(t, Event::SignedUp, about, from).await.map_err(unavailable)?;
    track(t, Event::EmailVerified, about, json!({})).await.map_err(unavailable)?;
    if shared {
        eprintln!("sign-up: account {id} shares a device with another; no calls on our key");
    }
    Ok((id, project))
}

/// A dashboard session for the account, as its Set-Cookie.
pub(crate) async fn start_session(t: &deadpool_postgres::Transaction<'_>, account: i64) -> Result<String, Failure> {
    let session = hex(&random(32));
    t.execute("INSERT INTO sessions (hash, account_id, kind, expires_at) VALUES ($1, $2, 'dashboard', now() + make_interval(days => $3))", &[&accounts::hash(&session), &account, &SESSION_DAYS])
        .await
        .map_err(|e| unavailable(crate::db::said(e)))?;
    Ok(format!("ms_session={session}; HttpOnly; Secure; SameSite=Lax; Path=/; Max-Age={}", SESSION_DAYS * 86_400))
}

/// The welcome mail, sent after the reply.
pub(crate) fn welcome(api: &Api, to: String) {
    if let Some(m) = api.mailer.clone() {
        let (subject, text) = onboarding(&api.signup.app_url, api.signup.demo_url.as_deref());
        tokio::spawn(async move {
            if let Err(e) = m.send(&to, &subject, text).await {
                eprintln!("sign-up: the onboarding mail: {e}");
            }
        });
    }
}

/// POST /v1/account/delete: a link that deletes the account, when the address has one.
pub async fn delete(State(api): State<Arc<Api>>, Extension(Client(ip)): Extension<Client>, body: Result<Bytes, axum::extract::rejection::BytesRejection>) -> Result<Response, Failure> {
    if api.meter.is_none() || api.mailer.is_none() || api.signup.turnstile.is_none() {
        return Err(closed());
    }
    let o = object(body)?;
    let email = o.get("email").and_then(Value::as_str).and_then(address).ok_or_else(|| Failure::bad("invalid_email", "email is an address, like you@example.com"))?;
    mail_open(&api, "delete").await?;
    gate(&api, &o, ip).await?;
    let key = email_key(&email);
    let pool = &api.meter.as_ref().ok_or_else(closed)?.pool;
    let c = pool.get().await.map_err(|_| Failure::new(StatusCode::SERVICE_UNAVAILABLE, "accounts_unavailable", "accounts can't be reached just now; try again"))?;
    let exists = c.query_opt("SELECT 1 FROM accounts WHERE email_key = $1", &[&key]).await.ok().flatten().is_some();
    drop(c);
    // The same answer either way: nothing says whether an address has an account.
    if exists {
        send_link(&api, "delete", &email, &key, json!({})).await?;
    }
    Ok(sent())
}

/// POST /v1/signup/verify: opens a link. A sign-up gets its account, a
/// project and its first key (shown this once) and a session; a sign-in a
/// session; a deletion deletes everything the account holds.
pub async fn verify(State(api): State<Arc<Api>>, Extension(Client(ip)): Extension<Client>, body: Result<Bytes, axum::extract::rejection::BytesRejection>) -> Result<Response, Failure> {
    let pool = api.meter.as_ref().map(|m| m.pool.clone()).ok_or_else(closed)?;
    if !api.signup.verify_network(ip) {
        return Err(Failure::new(StatusCode::TOO_MANY_REQUESTS, "too_many_sign_ups", "too many links opened from this network today: try again tomorrow, or write to support@morphscreen.com"));
    }
    let o = object(body)?;
    let token = field(&o, "token", 64).filter(|t| t.len() == 64 && unhex(t).is_some()).ok_or_else(|| Failure::bad("invalid_token", "token is the 64 characters after #t= in the link"))?;
    let mut c = pool.get().await.map_err(|e| unavailable(e.to_string()))?;
    let t = c.transaction().await.map_err(|e| unavailable(crate::db::said(e)))?;
    let link = t
        .query_opt("UPDATE magic_links SET used_at = now() WHERE hash = $1 AND used_at IS NULL AND expires_at > now() RETURNING purpose, email, email_key, props", &[&accounts::hash(token)])
        .await
        .map_err(|e| unavailable(crate::db::said(e)))?
        .ok_or_else(|| Failure::new(StatusCode::GONE, "link_expired", "this link was used or has expired: ask for a new one"))?;
    let (purpose, email, key, props): (String, String, String, Value) = (link.get(0), link.get(1), link.get(2), link.get(3));
    let db = |e: tokio_postgres::Error| unavailable(crate::db::said(e));
    let row = t.query_opt("SELECT id, suspended FROM accounts WHERE email_key = $1 FOR UPDATE", &[&key]).await.map_err(db)?;
    let found = row.as_ref().map(|r| r.get::<_, i64>(0));
    // A suspended account isn't signed in only for the dashboard to turn it away: it's told why.
    if purpose != "delete" && row.is_some_and(|r| r.get::<_, bool>(1)) {
        return Err(suspended());
    }

    if purpose == "delete" {
        if let Some(id) = found {
            // A paid plan stops being charged before the account goes.
            if let Some(b) = &api.billing {
                b.cancel_now(&pool, id).await.map_err(|e| Failure::new(StatusCode::BAD_GATEWAY, "billing_unavailable", format!("the plan couldn't be cancelled, so nothing was deleted; try again: {e}")))?;
            }
            t.execute("DELETE FROM accounts WHERE id = $1", &[&id]).await.map_err(db)?;
        }
        t.execute("DELETE FROM magic_links WHERE email_key = $1", &[&key]).await.map_err(db)?;
        t.commit().await.map_err(db)?;
        if found.is_some() {
            if let Some(m) = api.mailer.clone() {
                tokio::spawn(async move {
                    let text = "Hi,\n\nYour MorphScreen account and everything it held are deleted: its projects, keys, usage and records. Backups hold them a while longer and age out on their own.\n\nMorphScreen\n".to_string();
                    let _ = m.send(&email, "Your MorphScreen account is deleted", text).await;
                });
            }
        }
        return Ok(Json(json!({ "deleted": true })).into_response());
    }

    let (account, new_key) = match found {
        Some(id) => {
            t.execute("UPDATE accounts SET verified_at = coalesce(verified_at, now()) WHERE id = $1", &[&id]).await.map_err(db)?;
            (id, None)
        }
        None => {
            let (id, project) = open_account(&t, &email, &key, &props, None).await?;
            let k = accounts::new_key();
            t.execute("INSERT INTO api_keys (project_id, prefix, hash) VALUES ($1, $2, $3)", &[&project, &accounts::prefix(&k), &accounts::hash(&k)]).await.map_err(db)?;
            (id, Some(k))
        }
    };
    let cookie = start_session(&t, account).await?;
    t.commit().await.map_err(db)?;

    if new_key.is_some() {
        welcome(&api, email.clone());
    }
    let mut body = json!({ "email": email, "new": new_key.is_some() });
    if let Some(k) = new_key {
        body["key"] = json!(k);
        body["project"] = json!("app");
    }
    Ok(([(header::SET_COOKIE, cookie), (header::CACHE_CONTROL, "no-store".to_string())], Json(body)).into_response())
}

/// The mail after a sign-up: the first call to make. The key itself is
/// never mailed: it was shown once, on the page.
pub fn onboarding(app_url: &str, demo_url: Option<&str>) -> (String, String) {
    let demo = demo_url.map(|d| format!("\nWant a hand? Book a 30-minute call: {d}\n")).unwrap_or_default();
    let text = format!(
        "Hi,\n\nYour MorphScreen account is ready. Your API key was shown once when you signed up; if it's lost, make a new one in the dashboard.\n\n\
Your first call:\n\n\
curl https://api.morphscreen.com/v1/chat/completions \\\n  -H \"X-MorphScreen-Key: $MORPHSCREEN_KEY\" \\\n  -H \"Content-Type: application/json\" \\\n  -d '{{\"model\": \"deepseek/deepseek-v4.1-flash\", \"messages\": [{{\"role\": \"user\", \"content\": \"Plan a weekend in Lisbon\"}}]}}'\n\n\
The free plan has 3,000 calls a month (100 a day), and 100 of them run on our model, so you don't need an OpenRouter key to start. With your own key in Authorization, any model runs.\n\n\
Your keys, usage and calls: {app_url}\n{demo}\nQuestions? Reply to this mail.\n\nMorphScreen\n"
    );
    ("Your first MorphScreen call".to_string(), text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_address_as_we_take_it() {
        assert_eq!(address(" Jane.Doe+news@Gmail.com ").as_deref(), Some("jane.doe+news@gmail.com"));
        for bad in ["", "jane", "jane@", "@example.com", "jane@localhost", "jane@example", "jane@exa_mple.com", "jane doe@example.com", "jané@example.com", "jane@example.c0m", "a..b@example.com", ".a@example.com", "jane@-example.com", "<jane@example.com>", "jane@example.com,bob@example.com"] {
            assert_eq!(address(bad), None, "{bad}");
        }
        assert_eq!(address(&format!("{}@example.com", "a".repeat(65))), None, "a local part past 64");
    }

    #[test]
    fn a_pause_says_when_links_come_back() {
        assert_eq!(readable("2026-10-31T00:00:00Z"), "00:00 UTC on 31 October");
        assert_eq!(readable("2026-11-01T00:00:00Z"), "00:00 UTC on 1 November");
        let f = paused("signin", "2026-10-31T00:00:00Z");
        assert_eq!((f.status.as_u16(), f.code), (503, "email_paused"));
        assert_eq!(f.message, "email sign-in is unavailable until 00:00 UTC on 31 October: continue with GitHub, or try again then");
        assert!(paused("delete", "2026-10-31T00:00:00Z").message.contains("support@morphscreen.com"));
    }

    #[test]
    fn gmail_dots_and_any_tag_are_one_address() {
        assert_eq!(email_key("Jane.Doe+news@gmail.com"), "janedoe@gmail.com");
        assert_eq!(email_key("janedoe@googlemail.com"), "janedoe@gmail.com");
        assert_eq!(email_key("jane.doe+x@outlook.com"), "jane.doe@outlook.com", "dots matter elsewhere, tags don't");
        assert_ne!(email_key("jane.doe@outlook.com"), email_key("janedoe@outlook.com"));
    }

    #[test]
    fn throwaway_domains_and_those_under_them() {
        assert!(disposable("mailinator.com") && disposable("guerrillamail.com"));
        assert!(disposable("x.mailinator.com"), "a subdomain of one");
        assert!(!disposable("gmail.com") && !disposable("outlook.com") && !disposable("morphscreen.com"));
        assert!(!disposable("com"));
    }

    #[test]
    fn a_network_has_ten_requests_a_day_and_this_machine_none_counted() {
        let s = Signup::default();
        let ip = |x: &str| x.parse::<IpAddr>().unwrap();
        for k in 0..PER_NETWORK {
            assert!(s.network(ip(&format!("192.0.2.{k}"))));
        }
        assert!(!s.network(ip("192.0.2.200")), "the eleventh from 192.0.2.0/24");
        assert!(s.network(ip("192.0.3.1")), "another network");
        for _ in 0..20 {
            assert!(s.network(ip("::1")));
        }
    }

    /// Real DNS, so not in every run: cargo test -p morphscreen-api -- --ignored domains_that_take_mail
    #[tokio::test]
    #[ignore]
    async fn domains_that_take_mail() {
        assert!(domain_takes_mail("gmail.com".into()).await);
        assert!(!domain_takes_mail("example.com".into()).await, "example.com's MX is the null one: it takes no mail");
        assert!(!domain_takes_mail("no-such-domain-for-morphscreen-tests.com".into()).await);
    }

    #[test]
    fn the_onboarding_mail_never_carries_the_key() {
        let (_, t) = onboarding("https://morphscreen.com", Some("https://cal.example/demo"));
        assert!(t.contains("$MORPHSCREEN_KEY") && !t.contains("ms_live_") && t.contains("https://cal.example/demo") && t.contains("Your keys, usage and calls: https://morphscreen.com\n"), "{t}");
        assert!(!onboarding("https://morphscreen.com", None).1.contains("Book a 30-minute call"));
    }
}
