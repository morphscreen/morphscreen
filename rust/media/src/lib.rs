//! Photos for answers, found on the app's own key (roadmap Q6, Q14).
//!
//! An app that gives its own Pexels, Unsplash or Openverse key lets the model
//! ask for a photo by describing it, `![Belém Tower](find)`. As the answer
//! streams, the API searches that provider with the app's key, picks a photo
//! that matches the request well enough, and points the image straight at the
//! provider's own address, with its credit as the title:
//!
//!   ![Belém Tower](https://images.pexels.com/... "[Ann](...), [Pexels License](...), via Pexels")
//!
//! We don't fetch, keep or serve any photo (decided 2026-10-26): the reader's
//! browser loads it from the provider the app chose. What we keep is what each
//! search found, by the app's key, so a request asked again needn't be searched.
//! Requests nothing good enough answers keep `find`, and the SDKs show their
//! description.

pub mod pace;
pub mod pick;
pub mod rewrite;
pub mod search;

use search::{AppPhotos, Net, Photo};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

pub struct Media {
    /// Each source's gate.
    pub net: Net,
    /// What searches found, by the app's key.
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

async fn keep(path: &Path, photo: &Option<Photo>) {
    let _ = tokio::fs::create_dir_all(path.parent().unwrap()).await;
    let tmp = path.with_extension("tmp");
    if tokio::fs::write(&tmp, serde_json::to_vec(&Found { photo: photo.clone(), at: now() }).unwrap()).await.is_ok() {
        let _ = tokio::fs::rename(&tmp, path).await;
    }
}

impl Media {
    /// What searches found kept under MORPHSCREEN_MEDIA_CACHE (~/.cache/morphscreen/media).
    pub fn from_env() -> Self {
        Media::new(std::env::var("MORPHSCREEN_MEDIA_CACHE").map(PathBuf::from).unwrap_or_else(|_| home().join(".cache/morphscreen/media")))
    }

    pub fn new(cache: PathBuf) -> Self {
        Media { net: Net::from_env(), cache }
    }

    /// Where what a request found on this key is kept: the key itself never in a path.
    pub fn kept_at(&self, alt: &str, app: &AppPhotos) -> PathBuf {
        let key = format!("{}|{}", pick::query(alt).to_lowercase(), app.id());
        self.cache.join("found").join(format!("{}.json", hash(&key)))
    }

    /// The photo for a request (the image's alt text), searched on the app's
    /// own key and kept for that key.
    pub async fn find(&self, alt: &str, app: &AppPhotos) -> Result<Option<Photo>, String> {
        let path = self.kept_at(alt, app);
        if let Some(photo) = kept(&path).await {
            return Ok(photo);
        }
        let photo = pick::find(&self.net, alt, app).await?;
        keep(&path, &photo).await;
        Ok(photo)
    }
}

/// A kept search's photo (or its "nothing good enough"), while it keeps.
async fn kept(path: &Path) -> Option<Option<Photo>> {
    let f = serde_json::from_slice::<Found>(&tokio::fs::read(path).await.ok()?).ok()?;
    let keep = if f.photo.is_some() { KEEP_FOUND } else { KEEP_NONE };
    (now().saturating_sub(f.at) < keep).then_some(f.photo)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What a key found is kept for that key alone, and the key is never in a path.
    #[tokio::test]
    async fn a_keys_photo_is_kept_for_that_key() {
        let cache = std::env::temp_dir().join(format!("msmedia-apps-{}", std::process::id()));
        let media = Media::new(cache.clone());
        let pexels = AppPhotos::Pexels { key: "secret-key".into() };
        let other = AppPhotos::Pexels { key: "another".into() };
        let photo = Photo { url: "https://images.pexels.com/photos/1/a.jpeg?auto=compress&cs=tinysrgb&w=1280".into(), width: 1280, height: 853, title: "Iced coffee".into(), text: String::new(), creator: "Ann".into(), license: "Pexels License".into(), license_url: String::new(), page: String::new(), source: "Pexels".into(), rank: 0, ping: String::new() };
        keep(&media.kept_at("Iced coffee", &pexels), &Some(photo)).await;
        assert_eq!(media.find("Iced coffee", &pexels).await.unwrap().unwrap().source, "Pexels");
        assert!(kept(&media.kept_at("Iced coffee", &other)).await.is_none(), "another key's search is its own");
        assert!(!std::fs::read_dir(cache.join("found")).unwrap().any(|e| e.unwrap().file_name().to_string_lossy().contains("secret")));
        let _ = std::fs::remove_dir_all(&cache);
    }
}
