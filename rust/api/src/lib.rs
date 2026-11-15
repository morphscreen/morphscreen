//! The API server. An app sends a conversation, a model writes the answer,
//! and the core reads the answer as it streams, so what reaches the app has
//! been checked on the way.
//!
//!   POST /v1/chat/completions    OpenAI's chat completions, answering in our format (chat.rs)
//!   POST /v1/ui                  an AG-UI run (protocol 1.0), what the SDKs read (ui.rs)
//!   POST /v1/render              an answer the app already has, drawn again with no model (render.rs)
//!   POST /v1/prompt              the system prompt for some packs, for an agent's own model (render.rs)
//!   POST /v1/playground          a prompt from anyone, no account, on our key within a day's budget (playground.rs)
//!   GET  /v1/health              "ok"
//!   GET  /v1/openapi.json        this API described in OpenAPI 3.1 (openapi.json, its contract)
//!   POST /v1/signup              a magic link to sign up or in (signup.rs)
//!   GET  /v1/signup/status       whether those links can be mailed today
//!   POST /v1/signup/verify       the link opened: the account, its first key, a session
//!   POST /v1/signin/github       GitHub's page to sign up or in on; /callback is its way back (github.rs)
//!   POST /v1/account/delete      a link that deletes an account and everything it holds
//!   GET  /v1/account             the dashboard: the account, its usage, keys and calls (dashboard.rs)
//!   GET  /v1/billing             the plan, its subscription, the prices (billing.rs)
//!   POST /v1/billing/subscribe   Dodo Payments' checkout; /confirm, /change, /cancel, /keep, /portal; /dodo its webhooks
//!
//! The admin (admin.rs) is served apart, on the tailnet only (msapi serve --admin-addr).
//!
//! Each takes the same options (options.rs): the packs, the app's own
//! components, where pictures may load from, and what comes back.
//!
//! Models run on the customer's own OpenRouter key, sent with each request as
//! `Authorization: Bearer sk-or-...` and never kept (openrouter.rs). Our own
//! key rides in `X-MorphScreen-Key`: with a database, each request is let in
//! against its plan and counted (accounts.rs, meter.rs, db.rs); without one,
//! the server is open, for tests and demos. Recorded answers play as models
//! too (`msapi serve --replay DIR`).
//!
//! What we judge the business by is tracked as docs/tracking.md defines it:
//! each call's line (meter.rs) and the events no table keeps (events.rs).
//! Where a sign-up came from is a country (country.rs), never an address.
//!
//! The app's own pictures, and with its own photo key the photos its model
//! asks for, are filled in as an answer streams (photos.rs). We serve no
//! photo ourselves: each loads from where the app's pictures or its photo
//! provider keep it.
//!
//! Nothing a reader or a model wrote is logged or kept. A request's log line
//! has its id, route, status and time; a run's adds the model, the answer's
//! size, how the run ended and the core's verdict.

pub mod accounts;
pub mod admin;
pub mod analytics;
pub mod billing;
pub mod chat;
pub mod country;
pub mod dashboard;
pub mod db;
pub mod events;
pub mod github;
pub mod included;
pub mod mail;
pub mod meter;
pub mod model;
pub mod openrouter;
pub mod options;
pub mod photos;
pub mod pipeline;
pub mod plans;
pub mod playground;
pub mod render;
pub mod repair;
pub mod replay;
pub mod signup;
pub mod source;
pub mod totp;
pub mod ui;
pub mod visits;

use axum::extract::{DefaultBodyLimit, Request, State};
use axum::http::{header, HeaderValue, StatusCode};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use morphscreen_core::Catalog;
use sha2::Digest;
use std::collections::HashMap;
use std::io::Read;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Instant;

/// The largest request body: a long conversation fits many times over.
pub const MAX_BODY: usize = 1 << 20;

pub struct Api {
    pub replay: Option<replay::Replay>,
    pub openrouter: Option<openrouter::OpenRouter>,
    /// The photo search on an app's own key: it fills a live answer's photo
    /// requests (photos.rs), each line waiting at most `photo_wait`.
    pub media: Option<Arc<morphscreen_media::Media>>,
    pub photo_wait: std::time::Duration,
    /// How long a model's text is gathered into one piece after its first (source.rs).
    pub batch: std::time::Duration,
    /// A line on stderr per request and per run (on unless a test turns it off).
    pub log: bool,
    /// The longest a repair may take; past it the answer stands as it was.
    pub repair_limit: std::time::Duration,
    /// Accounts, plans and counting, when there is a database.
    pub meter: Option<Arc<meter::Meter>>,
    /// The country file (MORPHSCREEN_COUNTRY_DB), for where a sign-up came from.
    pub countries: Option<Arc<country::Countries>>,
    /// Behind Caddy: a request's address is the one in X-Forwarded-For.
    pub trust_proxy: bool,
    /// Our OpenRouter key, for the model included on paid plans (included.rs;
    /// MORPHSCREEN_OPENROUTER_KEY); only with accounts. Never logged.
    pub included: Option<String>,
    /// Our key is down to its reserve: the free trial on it waits (included.rs).
    pub trial_paused: Arc<std::sync::atomic::AtomicBool>,
    /// The free plan's month on our key and its share per network (included.rs).
    pub free: Arc<included::FreeGuard>,
    /// The mail we send (mail.rs), when there's a sender.
    pub mailer: Option<Arc<mail::Mailer>>,
    /// Sign-up's settings and its counts (signup.rs).
    pub signup: Arc<signup::Signup>,
    /// Dodo Payments, when billing is set up (billing.rs).
    pub billing: Option<Arc<billing::Billing>>,
    /// Signing in with GitHub, when its OAuth app is set (github.rs).
    pub github: Option<Arc<github::GitHub>>,
    /// Prompts from anyone, without an account, on our key (playground.rs).
    pub playground: Option<Arc<playground::Playground>>,
    /// Today's visitors to the website, in memory only (visits.rs).
    pub visits: visits::Visits,
    /// Kits built so far.
    kits: Mutex<HashMap<KitKey, Arc<Kit>>>,
}

/// A kit's packs and the app's own components (each as JSON text).
type KitKey = (Vec<String>, Vec<String>);

/// A catalog and the system prompt it teaches, built once and shared by every run.
pub struct Kit {
    pub cat: Arc<Catalog>,
    pub prompt: String,
    /// The prompt's version, as a call's line records it: the first 12 hex
    /// digits of its SHA-256.
    pub version: String,
}

impl Api {
    pub fn new(replay: Option<replay::Replay>) -> Api {
        Api { replay, openrouter: None, media: None, photo_wait: photos::WAIT, batch: source::BATCH, log: true, repair_limit: std::time::Duration::from_secs(30), meter: None, countries: None, trust_proxy: false, included: None, trial_paused: Arc::default(), free: Arc::default(), mailer: None, signup: Arc::default(), billing: None, github: None, playground: None, visits: visits::Visits::default(), kits: Mutex::new(HashMap::new()) }
    }

    /// What fills an answer's image requests: the app's own pictures, and
    /// with its own photo key the photos its model asks for.
    pub fn photos(&self, opts: &options::Options) -> Option<photos::Photos> {
        ((self.media.is_some() && opts.photos.is_some()) || !opts.images.is_empty()).then(|| photos::Photos::new(self.media.clone(), opts, self.photo_wait))
    }

    /// Lets a request in against its key's plan, when there is a database
    /// (None when there isn't: the server is open).
    pub async fn admit(&self, headers: &axum::http::HeaderMap, kind: meter::Kind) -> Result<Option<meter::Admitted>, Failure> {
        let Some(m) = &self.meter else { return Ok(None) };
        let key = headers.get("x-morphscreen-key").and_then(|v| v.to_str().ok()).map(str::trim).filter(|k| !k.is_empty());
        let Some(key) = key else {
            return Err(Failure::new(StatusCode::UNAUTHORIZED, "morphscreen_key_required", "send your MorphScreen key as the X-MorphScreen-Key header"));
        };
        let caller = accounts::caller(&m.pool, key).await.map_err(|_| Failure::new(StatusCode::SERVICE_UNAVAILABLE, "accounts_unavailable", "accounts can't be read just now; try again"))?;
        let Some(caller) = caller else {
            return Err(Failure::new(StatusCode::UNAUTHORIZED, "morphscreen_key_invalid", "that MorphScreen key isn't one of ours, or it was revoked"));
        };
        m.admit(caller, kind).await.map(Some)
    }

    /// The core plus the packs and the app's own components the options name.
    pub fn kit(&self, opts: &options::Options) -> Result<Arc<Kit>, Failure> {
        let mut packs: Vec<String> = Vec::new();
        for p in &opts.packs {
            if !packs.contains(p) {
                packs.push(p.clone());
            }
        }
        let key = (packs, opts.components.clone());
        if let Some(k) = self.kits.lock().unwrap().get(&key) {
            return Ok(k.clone());
        }
        let names: Vec<&str> = key.0.iter().map(String::as_str).collect();
        let custom: Vec<&str> = key.1.iter().map(String::as_str).collect();
        let cat = Catalog::build(&names, &custom).map_err(|e| Failure::bad("invalid_catalog", e))?;
        let prompt = morphscreen_core::prompt::system_prompt(&cat);
        let version = sha2::Sha256::digest(prompt.as_bytes()).iter().take(6).map(|b| format!("{b:02x}")).collect();
        let kit = Arc::new(Kit { prompt, version, cat: Arc::new(cat) });
        let mut built = self.kits.lock().unwrap();
        // Apps use a few; this only bounds a caller cycling through many.
        if built.len() >= 64 {
            built.clear();
        }
        built.insert(key, kit.clone());
        Ok(kit)
    }
}

/// Where the server listens, with TCP_NODELAY on each connection, so an
/// event (a few words of the answer) isn't held back until the one before it
/// is acknowledged. Go, and so Caddy in front of us, does the same by default.
pub async fn listen(addr: &str) -> std::io::Result<axum::serve::TapIo<tokio::net::TcpListener, fn(&mut tokio::net::TcpStream)>> {
    use axum::serve::ListenerExt;
    fn nodelay(tcp: &mut tokio::net::TcpStream) {
        let _ = tcp.set_nodelay(true);
    }
    Ok(tokio::net::TcpListener::bind(addr).await?.tap_io(nodelay as fn(&mut tokio::net::TcpStream)))
}

/// The API's description (OpenAPI 3.1), the contract the docs and SDK
/// generators read; tests/contract.rs holds the server to it.
pub const OPENAPI: &str = include_str!("../openapi.json");

/// The API's routes, as (method, path): the router is built from this list,
/// and the contract test checks it against the description's paths.
pub const ROUTES: &[(&str, &str)] = &[
    ("POST", "/v1/chat/completions"),
    ("POST", "/v1/ui"),
    ("POST", "/v1/render"),
    ("POST", "/v1/prompt"),
    ("GET", "/v1/health"),
    ("GET", "/v1/openapi.json"),
    ("POST", "/v1/visit"),
    ("POST", "/v1/playground"),
    ("GET", "/v1/playground/status"),
    ("POST", "/v1/signup"),
    ("GET", "/v1/signup/status"),
    ("POST", "/v1/signup/verify"),
    ("POST", "/v1/signin/github"),
    ("GET", "/v1/signin/github/callback"),
    ("POST", "/v1/account/delete"),
    ("GET", "/v1/account"),
    ("GET", "/v1/account/calls"),
    ("POST", "/v1/account/keys"),
    ("POST", "/v1/account/keys/revoke"),
    ("POST", "/v1/account/keys/restore"),
    ("POST", "/v1/account/debug"),
    ("POST", "/v1/signout"),
    ("GET", "/v1/billing"),
    ("POST", "/v1/billing/subscribe"),
    ("POST", "/v1/billing/confirm"),
    ("POST", "/v1/billing/change"),
    ("POST", "/v1/billing/cancel"),
    ("POST", "/v1/billing/keep"),
    ("POST", "/v1/billing/portal"),
    ("POST", "/v1/billing/dodo"),
];

fn handler(path: &str) -> axum::routing::MethodRouter<Arc<Api>> {
    match path {
        "/v1/chat/completions" => post(chat::completions),
        "/v1/ui" => post(ui::ui),
        "/v1/render" => post(render::render),
        "/v1/prompt" => post(render::prompt),
        "/v1/health" => get(|| async { ([(header::CACHE_CONTROL, "no-store")], "ok") }),
        "/v1/openapi.json" => get(|| async { ([(header::CONTENT_TYPE, "application/json"), (header::CACHE_CONTROL, "public, max-age=300")], OPENAPI) }),
        "/v1/visit" => post(visits::visit),
        "/v1/playground" => post(playground::run),
        "/v1/playground/status" => get(playground::status),
        "/v1/signup" => post(signup::signup),
        "/v1/signup/status" => get(signup::status),
        "/v1/signup/verify" => post(signup::verify),
        "/v1/signin/github" => post(github::start),
        "/v1/signin/github/callback" => get(github::callback),
        "/v1/account/delete" => post(signup::delete),
        "/v1/account" => get(dashboard::account),
        "/v1/account/calls" => get(dashboard::calls),
        "/v1/account/keys" => post(dashboard::new_key),
        "/v1/account/keys/revoke" => post(dashboard::revoke),
        "/v1/account/keys/restore" => post(dashboard::restore),
        "/v1/account/debug" => post(dashboard::debug),
        "/v1/signout" => post(dashboard::signout),
        "/v1/billing" => get(billing::status),
        "/v1/billing/subscribe" => post(billing::subscribe),
        "/v1/billing/confirm" => post(billing::confirm),
        "/v1/billing/change" => post(billing::change),
        "/v1/billing/cancel" => post(billing::cancel),
        "/v1/billing/keep" => post(billing::keep),
        "/v1/billing/portal" => post(billing::portal),
        "/v1/billing/dodo" => post(billing::webhook),
        p => unreachable!("no handler for {p}"),
    }
}

/// The routes, every request logged and its body bounded.
pub fn app(api: Arc<Api>) -> Router {
    let mut r = Router::new();
    for (_, path) in ROUTES {
        r = r.route(path, handler(path));
    }
    r.with_state(api.clone())
        .fallback(|| async { Failure::new(StatusCode::NOT_FOUND, "not_found", "no such route") })
        .layer(DefaultBodyLimit::max(MAX_BODY))
        .layer(middleware::from_fn_with_state(api, log))
}

/// The id a request is known by in the logs, sent back as X-Request-Id.
#[derive(Clone)]
pub struct RequestId(pub String);

/// Where a request came from (country.rs): behind Caddy, the address it
/// forwarded. Held for the request only, never logged or kept.
#[derive(Clone, Copy)]
pub struct Client(pub std::net::IpAddr);

async fn log(State(api): State<Arc<Api>>, mut req: Request, next: Next) -> Response {
    let id = new_id("req");
    let t0 = Instant::now();
    let (method, path) = (req.method().clone(), req.uri().path().to_string());
    req.extensions_mut().insert(RequestId(id.clone()));
    let peer = req.extensions().get::<axum::extract::ConnectInfo<std::net::SocketAddr>>().map_or(std::net::SocketAddr::from(([127, 0, 0, 1], 0)), |c| c.0);
    let client = country::address(peer, req.headers(), api.trust_proxy);
    req.extensions_mut().insert(Client(client));
    let mut res = next.run(req).await;
    res.headers_mut().insert("x-request-id", HeaderValue::from_str(&id).unwrap());
    if api.log {
        eprintln!("{id} {method} {path} {} {}ms", res.status().as_u16(), t0.elapsed().as_millis());
    }
    res
}

/// A new id like "req_9f3c27d1e0b64a85": unique in this process, and not
/// guessable from the ones before it.
pub fn new_id(kind: &str) -> String {
    static SEED: OnceLock<u64> = OnceLock::new();
    static N: AtomicU64 = AtomicU64::new(0);
    let seed = *SEED.get_or_init(|| {
        let mut b = [0u8; 8];
        std::fs::File::open("/dev/urandom").and_then(|mut f| f.read_exact(&mut b)).expect("random seed");
        u64::from_le_bytes(b)
    });
    // splitmix64: a bijection, so distinct counts give distinct ids.
    let mut z = seed.wrapping_add(N.fetch_add(1, Ordering::Relaxed).wrapping_mul(0x9e3779b97f4a7c15));
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
    format!("{kind}_{:016x}", z ^ (z >> 31))
}

/// A request the API turned down, as JSON both OpenRouter's SDK and OpenAI's
/// read: `{"error": {"code": 401, "message": "...", "type": "openrouter_key_invalid",
/// "metadata": {"error_type": "authentication", "reason": "openrouter_key_invalid"}}}`.
/// `code` is the HTTP status (OpenRouter's SDK requires a number there),
/// `type` our reason (what OpenAI's SDK shows), and `metadata` OpenRouter's
/// category with our reason beside it (what OpenRouter's SDK keeps).
#[derive(Debug)]
pub struct Failure {
    pub status: StatusCode,
    pub code: &'static str,
    pub message: String,
    /// Sent on as Retry-After (a rate limit upstream).
    pub retry_after: Option<String>,
}

impl Failure {
    pub fn new(status: StatusCode, code: &'static str, message: impl Into<String>) -> Failure {
        Failure { status, code, message: message.into(), retry_after: None }
    }

    pub fn bad(code: &'static str, message: impl Into<String>) -> Failure {
        Failure::new(StatusCode::BAD_REQUEST, code, message)
    }
}

impl IntoResponse for Failure {
    fn into_response(self) -> Response {
        let body = serde_json::json!({ "error": error_body(self.status.as_u16(), self.code, &self.message) });
        let mut res = (self.status, [(header::CACHE_CONTROL, "no-store")], Json(body)).into_response();
        if let Some(v) = self.retry_after.and_then(|r| HeaderValue::from_str(&r).ok()) {
            res.headers_mut().insert(header::RETRY_AFTER, v);
        }
        res
    }
}

/// An error's fields, the same before a stream and inside one.
pub fn error_body(status: u16, reason: &str, message: &str) -> serde_json::Value {
    serde_json::json!({ "code": status, "message": message, "type": reason, "metadata": { "error_type": category(reason), "reason": reason } })
}

/// OpenRouter's category for each of our reasons (its `metadata.error_type`).
fn category(reason: &str) -> &'static str {
    match reason {
        "openrouter_key_required" | "openrouter_key_invalid" | "morphscreen_key_required" | "morphscreen_key_invalid" => "authentication",
        "openrouter_out_of_credit" | "plan_quota_reached" | "included_calls_used" | "included_calls_paused" | "extra_limit_reached" => "payment_required",
        "openrouter_rate_limited" | "rate_limited" | "playground_full" | "playground_prompts_used" | "playground_busy" | "daily_limit_reached" | "too_many_streams" | "render_limit_reached" => "rate_limit_exceeded",
        "account_suspended" => "permission_denied",
        "model_refused" => "content_policy_violation",
        "model_not_found" | "not_found" => "not_found",
        "model_timeout" => "timeout",
        "payload_too_large" | "conversation_too_long" | "prompt_too_long" => "payload_too_large",
        "model_unavailable" | "model_error" | "model_stream_failed" | "model_stream_ended" => "provider_unavailable",
        _ if reason.starts_with("invalid_") || matches!(reason, "model_required" | "text_required" | "unsupported_parameter" | "model_request_invalid" | "model_needs_your_key") => "invalid_request",
        _ => "server",
    }
}

/// The body, or why it couldn't be read (over the limit, mostly) as one of our errors.
pub fn body(b: Result<axum::body::Bytes, axum::extract::rejection::BytesRejection>) -> Result<axum::body::Bytes, Failure> {
    b.map_err(|r| match r.status() {
        StatusCode::PAYLOAD_TOO_LARGE => Failure::new(StatusCode::PAYLOAD_TOO_LARGE, "payload_too_large", format!("the body is over {} KB", MAX_BODY >> 10)),
        s => Failure::new(s, "invalid_body", "the body couldn't be read"),
    })
}

/// The customer's OpenRouter key, from `Authorization: Bearer ...`.
pub fn bearer(h: &axum::http::HeaderMap) -> Option<String> {
    let v = h.get(header::AUTHORIZATION)?.to_str().ok()?;
    let k = v.strip_prefix("Bearer ").or_else(|| v.strip_prefix("bearer "))?.trim();
    (!k.is_empty()).then(|| k.to_string())
}

/// What a caller wrote, quoted back in an error at a bounded length.
pub fn quote(s: &str) -> String {
    let mut q: String = s.chars().take(80).collect();
    if q.len() < s.len() {
        q.push_str("...");
    }
    format!("\"{q}\"")
}
