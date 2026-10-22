//! The API server. An app sends a conversation, a model writes the answer,
//! and the core reads the answer as it streams, so what reaches the app has
//! been checked on the way.
//!
//!   POST /v1/ui                  an AG-UI run (protocol 1.0): RunAgentInput in, events out as SSE
//!   GET  /v1/health              "ok"
//!   GET  /v1/media/...           photos and map tiles (morphscreen-media), when mounted
//!
//! A run's options ride in AG-UI's `forwardedProps`:
//!
//!   {"model": "replay/nemotron-v03/b1-invoice__r1", "packs": ["data"]}
//!
//! The only models so far are recorded answers (`msapi serve --replay DIR`),
//! played at the pace they were written; the customer's own OpenRouter key
//! comes next (roadmap P2).
//!
//! Nothing a reader or a model wrote is logged or kept. A request's log line
//! has its id, route, status and time; a run's adds the model, the answer's
//! size, how the run ended and the core's verdict.

pub mod replay;
pub mod run;
pub mod source;

use axum::extract::{DefaultBodyLimit, Request, State};
use axum::http::{header, HeaderValue, StatusCode};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use morphscreen_core::Catalog;
use std::collections::HashMap;
use std::io::Read;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Instant;

/// The largest request body: a long conversation fits many times over.
pub const MAX_BODY: usize = 1 << 20;

pub struct Api {
    pub replay: Option<replay::Replay>,
    /// A line on stderr per request and per run (on unless a test turns it off).
    pub log: bool,
    /// Catalogs built so far, by the packs a run asked for.
    catalogs: Mutex<HashMap<Vec<String>, Arc<Catalog>>>,
}

impl Api {
    pub fn new(replay: Option<replay::Replay>) -> Api {
        Api { replay, log: true, catalogs: Mutex::new(HashMap::new()) }
    }

    /// The core plus the named packs, built once and shared by every run.
    pub fn catalog(&self, packs: &[String]) -> Result<Arc<Catalog>, String> {
        let mut key: Vec<String> = Vec::new();
        for p in packs {
            if !key.contains(p) {
                key.push(p.clone());
            }
        }
        if let Some(c) = self.catalogs.lock().unwrap().get(&key) {
            return Ok(c.clone());
        }
        let names: Vec<&str> = key.iter().map(String::as_str).collect();
        let cat = Arc::new(Catalog::build(&names, &[])?);
        let mut built = self.catalogs.lock().unwrap();
        // There are only so many sets of packs; this only bounds a caller cycling through them.
        if built.len() >= 64 {
            built.clear();
        }
        built.insert(key, cat.clone());
        Ok(cat)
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

/// The routes, with `extra` (the media service) beside them, every request
/// logged and its body bounded.
pub fn app(api: Arc<Api>, extra: Option<Router>) -> Router {
    let mut r = Router::new()
        .route("/v1/ui", post(run::ui))
        .route("/v1/health", get(|| async { ([(header::CACHE_CONTROL, "no-store")], "ok") }))
        .with_state(api.clone());
    if let Some(m) = extra {
        r = r.merge(m);
    }
    r.fallback(|| async { Failure::new(StatusCode::NOT_FOUND, "not_found", "no such route") })
        .layer(DefaultBodyLimit::max(MAX_BODY))
        .layer(middleware::from_fn_with_state(api, log))
}

/// The id a request is known by in the logs, sent back as X-Request-Id.
#[derive(Clone)]
pub struct RequestId(pub String);

async fn log(State(api): State<Arc<Api>>, mut req: Request, next: Next) -> Response {
    let id = new_id("req");
    let t0 = Instant::now();
    let (method, path) = (req.method().clone(), req.uri().path().to_string());
    req.extensions_mut().insert(RequestId(id.clone()));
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

/// A request the API turned down, as OpenAI-style JSON:
/// `{"error": {"message": "...", "type": "invalid_request_error", "code": "..."}}`.
#[derive(Debug)]
pub struct Failure {
    pub status: StatusCode,
    pub code: &'static str,
    pub message: String,
}

impl Failure {
    pub fn new(status: StatusCode, code: &'static str, message: impl Into<String>) -> Failure {
        Failure { status, code, message: message.into() }
    }

    pub fn bad(code: &'static str, message: impl Into<String>) -> Failure {
        Failure::new(StatusCode::BAD_REQUEST, code, message)
    }
}

impl IntoResponse for Failure {
    fn into_response(self) -> Response {
        let kind = if self.status.is_server_error() { "server_error" } else { "invalid_request_error" };
        let body = serde_json::json!({ "error": { "message": self.message, "type": kind, "code": self.code } });
        (self.status, [(header::CACHE_CONTROL, "no-store")], Json(body)).into_response()
    }
}

/// What a caller wrote, quoted back in an error at a bounded length.
pub fn quote(s: &str) -> String {
    let mut q: String = s.chars().take(80).collect();
    if q.len() < s.len() {
        q.push_str("...");
    }
    format!("\"{q}\"")
}
