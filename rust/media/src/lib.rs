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

pub mod files;
pub mod pace;
pub mod pick;
pub mod rewrite;
pub mod search;
pub mod serve;
pub mod sign;

use base64::engine::general_purpose::URL_SAFE_NO_PAD as B64;
use base64::Engine;
use search::{AppPhotos, Net, Photo};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::io::Read;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

pub struct Media {
    pub http: reqwest::Client,
    /// Each source's gate, and our own keys for them.
    pub net: Net,
    pub signer: sign::Signer,
    /// Where readers reach us, like "https://api.example.com".
    pub origin: String,
    pub cache: PathBuf,
    /// Files being fetched, so one is fetched once however many ask.
    pub inflight: Mutex<HashMap<PathBuf, Arc<tokio::sync::Mutex<()>>>>,
}

#[derive(Serialize, Deserialize)]
struct Found {
    photo: Option<Photo>,
    at: u64,
}

pub fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

async fn keep(path: &std::path::Path, photo: &Option<Photo>) {
    let _ = tokio::fs::create_dir_all(path.parent().unwrap()).await;
    let tmp = path.with_extension("tmp");
    if tokio::fs::write(&tmp, serde_json::to_vec(&Found { photo: photo.clone(), at: now() }).unwrap()).await.is_ok() {
        let _ = tokio::fs::rename(&tmp, path).await;
    }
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
        let net = Net::from_env();
        Media { http: net.http.clone(), net, signer: sign::Signer::new(key), origin: origin.trim_end_matches('/').to_string(), cache, inflight: Mutex::new(HashMap::new()) }
    }

    /// The photo for a request (the image's alt text), cached on disk.
    pub async fn find(self: &Arc<Self>, alt: &str) -> Result<Option<Photo>, String> {
        self.find_for(alt, None).await
    }

    /// The photo for a request, searched on the app's own key after Commons
    /// when it gave one. What our own sources found serves every app; what
    /// its key found is kept for that key alone, its terms being the app's.
    pub async fn find_for(self: &Arc<Self>, alt: &str, app: Option<&AppPhotos>) -> Result<Option<Photo>, String> {
        let key = pick::query(alt).to_lowercase();
        let ours = self.cache.join("found").join(format!("{}.json", hash(&key)));
        let kept = self.kept(&ours).await;
        let Some(app) = app else {
            if let Some(photo) = kept {
                return Ok(photo);
            }
            let photo = pick::find(&self.net, alt, None, true).await?;
            keep(&ours, &photo).await;
            self.prefetch(&photo);
            return Ok(photo);
        };
        // Ours found one: the app's key needn't be asked.
        if let Some(Some(photo)) = kept {
            return Ok(Some(photo));
        }
        let theirs = self.cache.join("found").join(format!("{}.json", hash(&format!("{key}|{}", app.id()))));
        if let Some(photo) = self.kept(&theirs).await {
            return Ok(photo);
        }
        // Commons already had nothing good enough, when ours says so.
        let photo = pick::find(&self.net, alt, Some(app), kept.is_none()).await?;
        match &photo {
            Some(p) if !app.owns(p) => keep(&ours, &photo).await,
            _ => keep(&theirs, &photo).await,
        }
        self.prefetch(&photo);
        Ok(photo)
    }

    /// The photo's file at each width, fetched in the background.
    fn prefetch(self: &Arc<Self>, photo: &Option<Photo>) {
        if let Some(p) = photo.as_ref().filter(|p| !p.hotlink) {
            let (me, url) = (self.clone(), p.url.clone());
            tokio::spawn(async move { files::prefetch(&me, &url).await });
        }
    }

    /// A kept search's photo (or its "nothing good enough"), while it keeps.
    async fn kept(&self, path: &std::path::Path) -> Option<Option<Photo>> {
        let f = serde_json::from_slice::<Found>(&tokio::fs::read(path).await.ok()?).ok()?;
        let keep = if f.photo.is_some() { KEEP_FOUND } else { KEEP_NONE };
        (now().saturating_sub(f.at) < keep).then_some(f.photo)
    }

    /// Where a reader loads the photo: our proxy, signed; a hotlinked one
    /// (Unsplash's) from its own address.
    pub fn image_url(&self, p: &Photo) -> String {
        if p.hotlink {
            return p.url.clone();
        }
        format!("{}/v1/media/images/{}", self.origin, self.signer.token(&p.url))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn photo(source: &str) -> Photo {
        Photo { url: format!("https://upload.wikimedia.org/{source}.jpg"), width: 1280, height: 800, title: source.into(), text: String::new(), creator: "Ann".into(), license: "CC BY 4.0".into(), license_url: String::new(), page: String::new(), source: source.into(), rank: 0, hotlink: false, ping: String::new() }
    }

    /// What's kept answers without a search: ours for every app, an app
    /// key's own for that key alone.
    #[tokio::test]
    async fn ours_serve_every_app_and_a_keys_own_only_that_key() {
        let cache = std::env::temp_dir().join(format!("msmedia-apps-{}", std::process::id()));
        let media = Arc::new(Media::new(&[3u8; 32], "https://api.example.com", cache.clone()));
        let pexels = AppPhotos::Pexels { key: "secret-key".into() };
        let other = AppPhotos::Pexels { key: "another".into() };
        let key = |alt: &str| pick::query(alt).to_lowercase();
        keep(&cache.join("found").join(format!("{}.json", hash(&key("Belém Tower")))), &Some(photo("Wikimedia Commons"))).await;
        keep(&cache.join("found").join(format!("{}.json", hash(&format!("{}|{}", key("Iced coffee"), pexels.id())))), &Some(photo("Pexels"))).await;
        for app in [None, Some(&pexels)] {
            assert_eq!(media.find_for("Belém Tower", app).await.unwrap().unwrap().source, "Wikimedia Commons");
        }
        assert_eq!(media.find_for("Iced coffee", Some(&pexels)).await.unwrap().unwrap().source, "Pexels");
        assert!(!std::fs::read_dir(cache.join("found")).unwrap().any(|e| e.unwrap().file_name().to_string_lossy().contains("secret")), "no key in a file name");
        // Another key, or none, would search: that key's photo is kept where only it looks.
        let ours = cache.join("found").join(format!("{}.json", hash(&key("Iced coffee"))));
        let others = cache.join("found").join(format!("{}.json", hash(&format!("{}|{}", key("Iced coffee"), other.id()))));
        assert!(media.kept(&ours).await.is_none() && media.kept(&others).await.is_none());
        let _ = std::fs::remove_dir_all(&cache);
    }
}
