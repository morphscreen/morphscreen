//! The proxy readers load photos and map tiles from:
//!
//!   GET /v1/media/images/{token}      a photo we resolved (the token is signed)
//!   GET /v1/media/tiles/{z}/{x}/{y}.png  a map tile
//!   GET /v1/media/health              "ok"
//!
//! Each file is fetched upstream once and kept on disk. Only signed URLs to
//! known image hosts are fetched, only images are passed on, and each
//! reader's address is rate limited.

use crate::Media;
use axum::body::Body;
use axum::extract::{ConnectInfo, Path, Query, State};
use axum::http::{header, HeaderMap, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::Router;
use std::collections::HashMap;
use std::net::{IpAddr, SocketAddr};
use std::sync::{Arc, Mutex};
use std::time::Instant;

/// Hosts photos may be fetched from: the ones our sources serve files from.
const IMAGE_HOSTS: &[&str] = &["upload.wikimedia.org", "thumb.wikimedia.org", "live.staticflickr.com", "api.openverse.org"];
const MAX_BYTES: usize = 12 << 20;

#[derive(serde::Deserialize)]
pub struct Size {
    w: Option<u32>,
}

/// The same photo at a smaller width, where the host makes one: Commons'
/// standard thumbnail widths, Flickr's size suffixes. Anything else is the
/// photo as resolved.
fn sized(url: &str, w: Option<u32>) -> String {
    let Some(w) = w else { return url.to_string() };
    if url.contains("wikimedia.org/") && url.contains("/1280px-") && matches!(w, 330 | 500 | 960) {
        return url.replacen("/1280px-", &format!("/{w}px-"), 1);
    }
    if url.starts_with("https://live.staticflickr.com/") && url.ends_with("_b.jpg") {
        // _b is 1024 wide; no suffix is 500, _c 800.
        return match w {
            330 | 500 => url.replace("_b.jpg", ".jpg"),
            960 => url.replace("_b.jpg", "_c.jpg"),
            _ => url.to_string(),
        };
    }
    url.to_string()
}

pub struct Config {
    /// The tile server, with {z}, {x} and {y}.
    pub tiles: String,
    /// Behind a reverse proxy (Caddy): the reader's address is the last one it added to X-Forwarded-For.
    pub trust_proxy: bool,
}

impl Config {
    /// MORPHSCREEN_TILES (OpenStreetMap's by default), MORPHSCREEN_TRUST_PROXY=1.
    pub fn from_env() -> Config {
        Config {
            tiles: std::env::var("MORPHSCREEN_TILES").unwrap_or_else(|_| "https://tile.openstreetmap.org/{z}/{x}/{y}.png".into()),
            trust_proxy: std::env::var("MORPHSCREEN_TRUST_PROXY").is_ok_and(|v| v == "1"),
        }
    }
}

/// Keeps the cache in bounds every 6 hours (MORPHSCREEN_MEDIA_CACHE_MAX bytes
/// of photos, 2 GB by default).
pub fn keep_pruned(dir: std::path::PathBuf) {
    let max = std::env::var("MORPHSCREEN_MEDIA_CACHE_MAX").ok().and_then(|v| v.parse().ok()).unwrap_or(2u64 << 30);
    tokio::spawn(async move {
        loop {
            let d = dir.clone();
            if let Ok((n, bytes)) = tokio::task::spawn_blocking(move || prune(&d, max)).await {
                if n > 0 {
                    eprintln!("pruned {n} files, {bytes} bytes");
                }
            }
            tokio::time::sleep(std::time::Duration::from_secs(6 * 3600)).await;
        }
    });
}

struct App {
    media: Arc<Media>,
    cfg: Config,
    limits: Mutex<HashMap<(IpAddr, u8), (f64, Instant)>>,
}

/// The media service's routes, as (method, path), for the API's description.
pub const ROUTES: &[(&str, &str)] = &[("GET", "/v1/media/images/{token}"), ("GET", "/v1/media/tiles/{z}/{x}/{y}"), ("GET", "/v1/media/health")];

pub fn router(media: Arc<Media>, cfg: Config) -> Router {
    let app = Arc::new(App { media, cfg, limits: Mutex::new(HashMap::new()) });
    Router::new()
        .route("/v1/media/images/{token}", get(image))
        .route("/v1/media/tiles/{z}/{x}/{y}", get(tile))
        .route("/v1/media/health", get(|| async { (StatusCode::OK, [(header::CACHE_CONTROL, "no-store")], "ok") }))
        .with_state(app)
}

/// Photos and tiles are public: any page may read them, as a live map's
/// fetch() of its tiles must (an <img> or an SVG <image> doesn't ask).
const ANYONE: (header::HeaderName, &str) = (header::ACCESS_CONTROL_ALLOW_ORIGIN, "*");

fn status(code: StatusCode) -> Response {
    (code, [(header::CACHE_CONTROL, "no-store"), ANYONE]).into_response()
}

impl App {
    fn reader(&self, addr: SocketAddr, h: &HeaderMap) -> IpAddr {
        if self.cfg.trust_proxy {
            if let Some(ip) = h.get("x-forwarded-for").and_then(|v| v.to_str().ok()).and_then(|v| v.rsplit(',').next()).and_then(|v| v.trim().parse().ok()) {
                return ip;
            }
        }
        addr.ip()
    }

    /// A token bucket per reader and kind: `burst` at once, `rate` a second after.
    fn allow(&self, ip: IpAddr, kind: u8, burst: f64, rate: f64) -> bool {
        let mut m = self.limits.lock().unwrap();
        if m.len() > 50_000 {
            let now = Instant::now();
            m.retain(|_, (_, t)| now.duration_since(*t).as_secs() < 600);
        }
        let now = Instant::now();
        let e = m.entry((ip, kind)).or_insert((burst, now));
        e.0 = (e.0 + now.duration_since(e.1).as_secs_f64() * rate).min(burst);
        e.1 = now;
        if e.0 >= 1.0 {
            e.0 -= 1.0;
            true
        } else {
            false
        }
    }
}

/// What a file is, by its first bytes: only images go out.
fn sniff(b: &[u8]) -> Option<&'static str> {
    match b {
        [0xFF, 0xD8, 0xFF, ..] => Some("image/jpeg"),
        [0x89, b'P', b'N', b'G', ..] => Some("image/png"),
        [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P', ..] => Some("image/webp"),
        [b'G', b'I', b'F', b'8', ..] => Some("image/gif"),
        _ => None,
    }
}

fn file(bytes: Vec<u8>, max_age: u32) -> Response {
    let Some(kind) = sniff(&bytes) else { return status(StatusCode::BAD_GATEWAY) };
    let mut r = Response::new(Body::from(bytes));
    let h = r.headers_mut();
    h.insert(header::CONTENT_TYPE, HeaderValue::from_static(kind));
    h.insert(header::CACHE_CONTROL, HeaderValue::from_str(&format!("public, max-age={max_age}, immutable")).unwrap());
    h.insert(header::X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
    h.insert("cross-origin-resource-policy", HeaderValue::from_static("cross-origin"));
    h.insert(ANYONE.0, HeaderValue::from_static(ANYONE.1));
    h.insert(header::REFERRER_POLICY, HeaderValue::from_static("no-referrer"));
    h.insert(header::CONTENT_SECURITY_POLICY, HeaderValue::from_static("default-src 'none'; sandbox"));
    r
}

/// The file from disk, or fetched (and kept) when it's missing or older than `keep` seconds.
async fn cached(app: &App, path: std::path::PathBuf, url: &str, keep: u64) -> Result<Vec<u8>, StatusCode> {
    if let Ok(meta) = tokio::fs::metadata(&path).await {
        let fresh = meta.modified().ok().and_then(|m| m.elapsed().ok()).is_some_and(|age| age.as_secs() < keep);
        if fresh {
            if let Ok(b) = tokio::fs::read(&path).await {
                // A photo read again stays in the cache (prune keeps the recently used).
                if keep == u64::MAX {
                    if let Ok(f) = std::fs::File::options().write(true).open(&path) {
                        let _ = f.set_modified(std::time::SystemTime::now());
                    }
                }
                return Ok(b);
            }
        }
    }
    let mut r = app.media.http.get(url).send().await.map_err(|_| StatusCode::BAD_GATEWAY)?;
    if !r.status().is_success() {
        return Err(if r.status() == reqwest::StatusCode::NOT_FOUND { StatusCode::NOT_FOUND } else { StatusCode::BAD_GATEWAY });
    }
    let mut body = Vec::new();
    while let Some(chunk) = r.chunk().await.map_err(|_| StatusCode::BAD_GATEWAY)? {
        body.extend_from_slice(&chunk);
        if body.len() > MAX_BYTES {
            return Err(StatusCode::BAD_GATEWAY);
        }
    }
    if sniff(&body).is_none() {
        return Err(StatusCode::BAD_GATEWAY);
    }
    let _ = tokio::fs::create_dir_all(path.parent().unwrap()).await;
    let tmp = path.with_extension("tmp");
    if tokio::fs::write(&tmp, &body).await.is_ok() {
        let _ = tokio::fs::rename(&tmp, &path).await;
    }
    Ok(body)
}

async fn image(State(app): State<Arc<App>>, ConnectInfo(addr): ConnectInfo<SocketAddr>, headers: HeaderMap, Path(token): Path<String>, Query(size): Query<Size>) -> Response {
    if !app.allow(app.reader(addr, &headers), 0, 120.0, 4.0) {
        return status(StatusCode::TOO_MANY_REQUESTS);
    }
    let Some(url) = app.media.signer.open(&token) else { return status(StatusCode::NOT_FOUND) };
    let host = url.strip_prefix("https://").and_then(|r| r.split('/').next()).unwrap_or("");
    if !IMAGE_HOSTS.contains(&host) {
        return status(StatusCode::NOT_FOUND);
    }
    let url = sized(&url, size.w);
    let path = app.media.cache.join("images").join(crate::hash(&url));
    match cached(&app, path, &url, u64::MAX).await {
        Ok(b) => file(b, 31_536_000),
        Err(code) => status(code),
    }
}

async fn tile(State(app): State<Arc<App>>, ConnectInfo(addr): ConnectInfo<SocketAddr>, headers: HeaderMap, Path((z, x, y)): Path<(u8, u32, String)>) -> Response {
    if !app.allow(app.reader(addr, &headers), 1, 400.0, 12.0) {
        return status(StatusCode::TOO_MANY_REQUESTS);
    }
    let Some(Ok(y)) = y.strip_suffix(".png").map(str::parse::<u32>) else { return status(StatusCode::NOT_FOUND) };
    if z > 19 || x >= 1u32 << z || y >= 1u32 << z {
        return status(StatusCode::NOT_FOUND);
    }
    let url = app.cfg.tiles.replace("{z}", &z.to_string()).replace("{x}", &x.to_string()).replace("{y}", &y.to_string());
    let path = app.media.cache.join("tiles").join(z.to_string()).join(x.to_string()).join(format!("{y}.png"));
    // Tiles change as the map is edited: a week on disk, a day in browsers.
    match cached(&app, path, &url, 7 * 86400).await {
        Ok(b) => file(b, 86400),
        Err(code) => status(code),
    }
}

/// Keeps the cache in bounds: photo lookups past their keep, tiles over a
/// week old, photos unused for 60 days, then the least recently used photos
/// until they fit in `max_bytes`. Run now and then (msmedia serve does, every
/// six hours).
pub fn prune(cache: &std::path::Path, max_bytes: u64) -> (usize, u64) {
    use std::time::{Duration, SystemTime};
    let now = SystemTime::now();
    let age = |m: &std::fs::Metadata| m.modified().ok().and_then(|t| now.duration_since(t).ok()).unwrap_or(Duration::ZERO);
    let mut removed = (0usize, 0u64);
    let mut gone = |p: &std::path::Path, size: u64| {
        if std::fs::remove_file(p).is_ok() {
            removed.0 += 1;
            removed.1 += size;
        }
    };
    fn walk(dir: &std::path::Path, out: &mut Vec<(std::path::PathBuf, std::fs::Metadata)>) {
        let Ok(rd) = std::fs::read_dir(dir) else { return };
        for e in rd.flatten() {
            let p = e.path();
            match e.metadata() {
                Ok(m) if m.is_dir() => walk(&p, out),
                Ok(m) => out.push((p, m)),
                Err(_) => {}
            }
        }
    }
    let mut files = Vec::new();
    walk(&cache.join("found"), &mut files);
    for (p, m) in files.drain(..) {
        if age(&m) > Duration::from_secs(30 * 86400) {
            gone(&p, m.len());
        }
    }
    walk(&cache.join("tiles"), &mut files);
    for (p, m) in files.drain(..) {
        if age(&m) > Duration::from_secs(7 * 86400) {
            gone(&p, m.len());
        }
    }
    walk(&cache.join("images"), &mut files);
    let mut kept = Vec::new();
    for (p, m) in files.drain(..) {
        if age(&m) > Duration::from_secs(60 * 86400) {
            gone(&p, m.len());
        } else {
            kept.push((p, m));
        }
    }
    // Oldest first, until what's left fits.
    kept.sort_by_key(|(_, m)| m.modified().ok());
    let mut total: u64 = kept.iter().map(|(_, m)| m.len()).sum();
    for (p, m) in kept {
        if total <= max_bytes {
            break;
        }
        total -= m.len();
        gone(&p, m.len());
    }
    removed
}

#[cfg(test)]
mod tests {
    use super::prune;

    /// A page on another origin reads tiles with fetch(): every answer the
    /// routes give, a tile or a refusal, says any origin may read it.
    #[tokio::test]
    async fn any_page_may_fetch_a_tile() {
        use axum::{routing::get, Router};
        const PNG: &[u8] = b"\x89PNG\r\n\x1a\n tile";
        let osm = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let tiles = format!("http://{}/{{z}}/{{x}}/{{y}}.png", osm.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(osm, Router::new().route("/{z}/{x}/{y}", get(|| async { PNG }))).await.unwrap() });
        let cache = std::env::temp_dir().join(format!("msmedia-cors-{}", std::process::id()));
        let media = std::sync::Arc::new(crate::Media::new(&[7u8; 32], "http://127.0.0.1", cache.clone()));
        let app = super::router(media, super::Config { tiles, trust_proxy: false });
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let at = format!("http://{}", l.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(l, app.into_make_service_with_connect_info::<std::net::SocketAddr>()).await.unwrap() });
        let get = |path: &str| reqwest::Client::new().get(format!("{at}{path}")).header("origin", "https://shop.example").send();
        let ok = get("/v1/media/tiles/1/0/1.png").await.unwrap();
        assert_eq!(ok.status().as_u16(), 200);
        assert_eq!(ok.headers()["access-control-allow-origin"], "*");
        for refused in ["/v1/media/tiles/1/5/0.png", "/v1/media/images/not-a-token"] {
            let r = get(refused).await.unwrap();
            assert_eq!((r.status().as_u16(), r.headers().get("access-control-allow-origin").map(|v| v.to_str().unwrap())), (404, Some("*")), "{refused}");
        }
        let _ = std::fs::remove_dir_all(&cache);
    }

    #[test]
    fn prune_keeps_recent_photos_within_the_cap() {
        let dir = std::env::temp_dir().join(format!("msmedia-prune-{}", std::process::id()));
        let img = dir.join("images");
        std::fs::create_dir_all(&img).unwrap();
        let old = std::time::SystemTime::now() - std::time::Duration::from_secs(3600);
        for (name, t) in [("a", Some(old)), ("b", None), ("c", None)] {
            let p = img.join(name);
            std::fs::write(&p, vec![0u8; 100]).unwrap();
            if let Some(t) = t {
                std::fs::File::options().write(true).open(&p).unwrap().set_modified(t).unwrap();
            }
        }
        // 300 bytes, room for 200: the least recently used goes.
        let (n, bytes) = prune(&dir, 200);
        assert_eq!((n, bytes), (1, 100));
        assert!(!img.join("a").exists() && img.join("b").exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
