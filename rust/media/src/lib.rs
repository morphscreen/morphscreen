//! Photos and map tiles for answers, from our own host.
//!
//! The model asks for a photo with `![what it shows](find)`. Before the answer
//! reaches the app, [`Media::rewrite`] finds a licensed photo for each
//! request and points the image at our proxy, with its credit as the title:
//!
//!   ![Belém Tower](https://api.example.com/v1/media/images/<token> "[Alvesgaspar](...), [CC BY-SA 3.0](...), via Wikimedia Commons")
//!
//! The proxy ([`serve`]) fetches the file once, keeps it and serves it, so a
//! reader's browser or phone only ever talks to us. Requests nothing good
//! enough answers keep `find`, and the SDKs show their description.

pub mod pick;
pub mod rewrite;
pub mod search;
pub mod serve;
pub mod sign;

use base64::engine::general_purpose::URL_SAFE_NO_PAD as B64;
use base64::Engine;
use search::Photo;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::io::Read;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

pub struct Media {
    pub http: reqwest::Client,
    pub signer: sign::Signer,
    /// Where readers reach us, like "https://api.example.com".
    pub origin: String,
    pub cache: PathBuf,
}

#[derive(Serialize, Deserialize)]
struct Found {
    photo: Option<Photo>,
    at: u64,
}

pub fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

pub fn hash(s: &str) -> String {
    Sha256::digest(s.as_bytes()).iter().map(|b| format!("{b:02x}")).collect()
}

/// A found photo is kept 30 days; "nothing good enough" a week, so new
/// uploads get a chance.
const KEEP_FOUND: u64 = 30 * 86400;
const KEEP_NONE: u64 = 7 * 86400;

pub fn home() -> PathBuf {
    PathBuf::from(std::env::var("HOME").unwrap_or_else(|_| ".".into()))
}

/// The key that signs media URLs: MORPHSCREEN_MEDIA_KEY (base64url, 32+
/// bytes), or one made once in ~/.config/morphscreen/media.key.
pub fn load_key() -> Vec<u8> {
    if let Ok(k) = std::env::var("MORPHSCREEN_MEDIA_KEY") {
        return B64.decode(k.trim()).expect("MORPHSCREEN_MEDIA_KEY: base64url");
    }
    let path = home().join(".config/morphscreen/media.key");
    if let Ok(k) = std::fs::read_to_string(&path) {
        return B64.decode(k.trim()).expect("media.key: base64url");
    }
    let mut k = [0u8; 32];
    std::fs::File::open("/dev/urandom").and_then(|mut f| f.read_exact(&mut k)).expect("random key");
    std::fs::create_dir_all(path.parent().unwrap()).expect("config dir");
    std::fs::write(&path, B64.encode(k)).expect("write media.key");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600));
    }
    k.to_vec()
}

impl Media {
    /// The key from [`load_key`], files under MORPHSCREEN_MEDIA_CACHE
    /// (~/.cache/morphscreen/media).
    pub fn from_env(origin: &str) -> Self {
        let cache = std::env::var("MORPHSCREEN_MEDIA_CACHE").map(PathBuf::from).unwrap_or_else(|_| home().join(".cache/morphscreen/media"));
        Media::new(&load_key(), origin, cache)
    }

    pub fn new(key: &[u8], origin: &str, cache: PathBuf) -> Self {
        Media { http: search::client(), signer: sign::Signer::new(key), origin: origin.trim_end_matches('/').to_string(), cache }
    }

    /// The photo for a request (the image's alt text), cached on disk.
    pub async fn find(&self, alt: &str) -> Result<Option<Photo>, String> {
        let key = pick::query(alt).to_lowercase();
        let path = self.cache.join("found").join(format!("{}.json", hash(&key)));
        if let Ok(b) = tokio::fs::read(&path).await {
            if let Ok(f) = serde_json::from_slice::<Found>(&b) {
                let keep = if f.photo.is_some() { KEEP_FOUND } else { KEEP_NONE };
                if now().saturating_sub(f.at) < keep {
                    return Ok(f.photo);
                }
            }
        }
        let photo = pick::find(&self.http, alt).await?;
        let _ = tokio::fs::create_dir_all(path.parent().unwrap()).await;
        let tmp = path.with_extension("tmp");
        if tokio::fs::write(&tmp, serde_json::to_vec(&Found { photo: photo.clone(), at: now() }).unwrap()).await.is_ok() {
            let _ = tokio::fs::rename(&tmp, &path).await;
        }
        Ok(photo)
    }

    /// Where a reader loads the photo: our proxy, signed.
    pub fn image_url(&self, p: &Photo) -> String {
        format!("{}/v1/media/images/{}", self.origin, self.signer.token(&p.url))
    }
}
