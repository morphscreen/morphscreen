//! Files fetched from the sources' hosts: once each, through each host's
//! gate (upload.wikimedia.org two at a time), and kept on disk. A photo is
//! fetched when it's picked, at the widths the renderers ask for, so the
//! readers who open the answer next only ever hit our cache.

use crate::Media;
use axum::http::StatusCode;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Hosts photos may be fetched from: the ones our sources serve files from.
pub const IMAGE_HOSTS: &[&str] = &["upload.wikimedia.org", "thumb.wikimedia.org", "live.staticflickr.com", "api.openverse.org", "images.pexels.com"];
pub const MAX_BYTES: usize = 12 << 20;

/// The widths the renderers ask our proxy for (the core's srcset, the
/// native SDKs' layouts), the photo as resolved first.
pub const WIDTHS: &[Option<u32>] = &[None, Some(960), Some(500)];

/// The same photo at a smaller width, where the host makes one: Commons'
/// standard thumbnail widths, Flickr's size suffixes, Pexels' `w`. Anything
/// else is the photo as resolved.
pub fn sized(url: &str, w: Option<u32>) -> String {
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
    if url.starts_with("https://images.pexels.com/") && url.ends_with("&w=1280") && matches!(w, 330 | 500 | 960) {
        return format!("{}&w={w}", url.trim_end_matches("&w=1280"));
    }
    url.to_string()
}

pub fn host(url: &str) -> &str {
    url.strip_prefix("https://").or_else(|| url.strip_prefix("http://")).and_then(|r| r.split('/').next()).unwrap_or("")
}

/// Where a photo's file is kept.
pub fn image_path(cache: &Path, url: &str) -> PathBuf {
    cache.join("images").join(crate::hash(url))
}

/// What a file is, by its first bytes: only images go out.
pub fn sniff(b: &[u8]) -> Option<&'static str> {
    match b {
        [0xFF, 0xD8, 0xFF, ..] => Some("image/jpeg"),
        [0x89, b'P', b'N', b'G', ..] => Some("image/png"),
        [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P', ..] => Some("image/webp"),
        [b'G', b'I', b'F', b'8', ..] => Some("image/gif"),
        _ => None,
    }
}

async fn fresh(path: &Path, keep: u64) -> Option<Vec<u8>> {
    let meta = tokio::fs::metadata(path).await.ok()?;
    let age = meta.modified().ok()?.elapsed().ok()?;
    if age.as_secs() >= keep {
        return None;
    }
    let b = tokio::fs::read(path).await.ok()?;
    // A photo read again stays in the cache (prune keeps the recently used).
    if keep == u64::MAX {
        if let Ok(f) = std::fs::File::options().write(true).open(path) {
            let _ = f.set_modified(std::time::SystemTime::now());
        }
    }
    Some(b)
}

/// The file from disk, or fetched (and kept) when it's missing or older than
/// `keep` seconds. Two readers asking for one file at once fetch it once.
pub async fn cached(media: &Media, path: PathBuf, url: &str, keep: u64) -> Result<Vec<u8>, StatusCode> {
    if let Some(b) = fresh(&path, keep).await {
        return Ok(b);
    }
    let lock = media.inflight.lock().unwrap().entry(path.clone()).or_insert_with(|| Arc::new(tokio::sync::Mutex::new(()))).clone();
    let r = {
        let _one = lock.lock().await;
        match fresh(&path, keep).await {
            Some(b) => Ok(b),
            None => fetch(media, &path, url).await,
        }
    };
    let mut m = media.inflight.lock().unwrap();
    if Arc::strong_count(&lock) <= 2 {
        m.remove(&path);
    }
    r
}

async fn fetch(media: &Media, path: &Path, url: &str) -> Result<Vec<u8>, StatusCode> {
    let gate = if host(url) == "upload.wikimedia.org" { &media.net.wikimedia_files } else { &media.net.files };
    let mut permit = gate.enter().await.map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
    let mut r = media.net.http.get(url).send().await.map_err(|_| StatusCode::BAD_GATEWAY)?;
    permit.answered(r.status(), r.headers());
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
    permit.downloaded(body.len() as u64);
    drop(permit);
    if sniff(&body).is_none() {
        return Err(StatusCode::BAD_GATEWAY);
    }
    let _ = tokio::fs::create_dir_all(path.parent().unwrap()).await;
    let tmp = path.with_extension("tmp");
    if tokio::fs::write(&tmp, &body).await.is_ok() {
        let _ = tokio::fs::rename(&tmp, path).await;
    }
    Ok(body)
}

/// A photo's file at each width readers ask for, fetched now, one width
/// after another.
pub async fn prefetch(media: &Media, url: &str) {
    if !IMAGE_HOSTS.contains(&host(url)) {
        return;
    }
    let mut seen = Vec::new();
    for w in WIDTHS {
        let u = sized(url, *w);
        if seen.contains(&u) {
            continue;
        }
        let _ = cached(media, image_path(&media.cache, &u), &u, u64::MAX).await;
        seen.push(u);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn smaller_widths_where_the_host_makes_them() {
        let commons = "https://upload.wikimedia.org/wikipedia/commons/thumb/a/ab/X.jpg/1280px-X.jpg";
        assert_eq!(sized(commons, Some(500)), "https://upload.wikimedia.org/wikipedia/commons/thumb/a/ab/X.jpg/500px-X.jpg");
        assert_eq!(sized(commons, Some(700)), commons, "only Commons' standard widths");
        let pexels = "https://images.pexels.com/photos/1/pexels-photo-1.jpeg?auto=compress&cs=tinysrgb&w=1280";
        assert_eq!(sized(pexels, Some(960)), "https://images.pexels.com/photos/1/pexels-photo-1.jpeg?auto=compress&cs=tinysrgb&w=960");
        assert_eq!(sized("https://live.staticflickr.com/1/2_b.jpg", Some(960)), "https://live.staticflickr.com/1/2_c.jpg");
    }
}
