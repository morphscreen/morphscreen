//! The options every endpoint takes, in one shape wherever they ride: the
//! `morphscreen` object of a chat completion, an AG-UI run's
//! `forwardedProps`, the body of a render.
//!
//!   packs        ["data", "commerce"]          the core's packs to add: every one ("all") unless
//!                                               named, [] for the core alone
//!   components   [{"name": "crm", ...}, ...]   the app's own packs (pack JSON, spec/packs/*.json's shape)
//!   image_hosts  ["cdn.example.com"]            where the HTML's pictures may load from, besides images' and photos' hosts
//!   images       [{"id": "3", "url": ..., "alt": ..., "credit": ...}]
//!                                               the app's own pictures, which the model shows as ![alt](img:3)
//!   photos       the app's own photo key: the model may ask for photos, found there
//!                {"pexels": "..."}, {"unsplash": {"key": ..., "app": ...}},
//!                {"openverse": {"client_id": ..., "client_secret": ...}}; none (or false): no photos asked for
//!   output       what comes back; each endpoint has its own choices
//!   repair       false turns off repair and the fresh try for a blank answer (on by default)

use crate::Failure;
use morphscreen_media::rewrite::{AppImage, Images};
use morphscreen_media::search::AppPhotos;
use serde_json::{Map, Value};
use std::sync::Arc;

/// How many packs, and how much of the app's own, one request may name.
const MAX_PACKS: usize = 16;
const MAX_COMPONENTS: usize = 256 << 10;
/// How many of the app's own pictures one request may give.
const MAX_IMAGES: usize = 200;

pub struct Options {
    pub packs: Vec<String>,
    /// The app's own packs, each as JSON text.
    pub components: Vec<String>,
    pub image_hosts: Vec<String>,
    /// The app's own pictures, by id, with the alt text the model is told.
    pub images: Arc<Images>,
    pub image_alts: Vec<(String, String)>,
    /// The app's own photo key: with one, the model may ask for photos.
    pub photos: Option<AppPhotos>,
    pub output: &'static str,
    pub repair: bool,
}

impl Options {
    /// Every host this request's pictures may load from besides our media
    /// origin: the app's list, its own pictures' and its photo provider's
    /// when readers load from it (Unsplash).
    pub fn hosts(&self) -> Vec<String> {
        let mut h = self.image_hosts.clone();
        for img in self.images.values() {
            let host = host(&img.url).to_string();
            if !h.contains(&host) {
                h.push(host);
            }
        }
        for host in self.photos.as_ref().map_or(&[][..], AppPhotos::hosts) {
            if !h.iter().any(|x| x == host) {
                h.push(host.to_string());
            }
        }
        h
    }
}

/// A URL's host: "cdn.shop.example" in https://cdn.shop.example/a.jpg.
fn host(url: &str) -> &str {
    url.strip_prefix("https://").or_else(|| url.strip_prefix("http://")).and_then(|r| r.split(['/', '?', '#']).next()).unwrap_or("")
}

fn text(v: Option<&Value>, at: &str, most: usize, needed: bool) -> Result<String, Failure> {
    match v {
        None | Some(Value::Null) if !needed => Ok(String::new()),
        Some(Value::String(t)) if !t.trim().is_empty() && t.chars().count() <= most && !t.contains(['\n', '\r']) => Ok(t.trim().to_string()),
        _ => Err(Failure::bad("invalid_options", format!("{at} is a line of text, at most {most} characters"))),
    }
}

fn images(v: Option<&Value>, at: &str) -> Result<(Images, Vec<(String, String)>), Failure> {
    let list = match v {
        None | Some(Value::Null) => return Ok((Images::new(), Vec::new())),
        Some(Value::Array(a)) if a.len() <= MAX_IMAGES => a,
        _ => return Err(Failure::bad("invalid_options", format!("{at} is a list of at most {MAX_IMAGES} pictures"))),
    };
    let mut out = Images::new();
    let mut alts = Vec::new();
    for (i, img) in list.iter().enumerate() {
        let here = format!("{at}[{i}]");
        let Some(o) = img.as_object() else { return Err(Failure::bad("invalid_options", format!("{here} is an object with id and url"))) };
        let id = match o.get("id") {
            Some(Value::String(s)) => s.clone(),
            Some(Value::Number(n)) => n.to_string(),
            _ => String::new(),
        };
        if id.is_empty() || id.len() > 40 || !id.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.')) {
            return Err(Failure::bad("invalid_options", format!("{here}.id is 1 to 40 letters, digits, '-', '_' or '.'")));
        }
        let url = text(o.get("url"), &format!("{here}.url"), 2000, true)?;
        if !(url.starts_with("https://") || url.starts_with("http://")) || host(&url).is_empty() {
            return Err(Failure::bad("invalid_options", format!("{here}.url is an http(s) address")));
        }
        let alt = text(o.get("alt"), &format!("{here}.alt"), 300, false)?;
        let credit = text(o.get("credit"), &format!("{here}.credit"), 300, false)?;
        if out.insert(id.clone(), AppImage { url, credit }).is_some() {
            return Err(Failure::bad("invalid_options", format!("{here}.id {id} is given twice")));
        }
        alts.push((id, alt));
    }
    Ok((out, alts))
}

fn photos(v: Option<&Value>, at: &str) -> Result<Option<AppPhotos>, Failure> {
    let bad = || Failure::bad("invalid_options", format!("{at} is one provider's key: {{\"pexels\": key}}, {{\"unsplash\": {{\"key\", \"app\"}}}} or {{\"openverse\": {{\"client_id\", \"client_secret\"}}}}"));
    let key = |v: &Value| v.as_str().map(str::trim).filter(|k| !k.is_empty() && k.len() <= 200 && k.chars().all(|c| c.is_ascii_graphic())).map(String::from);
    let o = match v {
        // false, as before photos needed the app's key: the same as none.
        None | Some(Value::Null) | Some(Value::Bool(false)) => return Ok(None),
        Some(Value::Object(o)) if o.len() == 1 => o,
        _ => return Err(bad()),
    };
    let (name, v) = o.iter().next().unwrap();
    let app = match name.as_str() {
        "pexels" => AppPhotos::Pexels { key: key(v).ok_or_else(bad)? },
        "unsplash" => AppPhotos::Unsplash { key: key(&v["key"]).ok_or_else(bad)?, app: key(&v["app"]).ok_or_else(bad)? },
        "openverse" => AppPhotos::Openverse { id: key(&v["client_id"]).ok_or_else(bad)?, secret: key(&v["client_secret"]).ok_or_else(bad)? },
        _ => return Err(bad()),
    };
    Ok(Some(app))
}

fn names(v: Option<&Value>, at: &str, what: &str) -> Result<Vec<String>, Failure> {
    match v {
        None | Some(Value::Null) => Ok(Vec::new()),
        Some(Value::Array(a)) if a.len() <= MAX_PACKS => a
            .iter()
            .map(|p| p.as_str().filter(|s| !s.is_empty() && s.len() <= 200).map(String::from))
            .collect::<Option<Vec<_>>>()
            .ok_or_else(|| Failure::bad("invalid_options", format!("{at} is a list of {what}"))),
        _ => Err(Failure::bad("invalid_options", format!("{at} is a list of at most {MAX_PACKS} {what}"))),
    }
}

impl Options {
    /// Reads the options from `o` (named `at` in errors). `outputs` are the
    /// endpoint's choices, the first the default.
    pub fn read(o: Option<&Map<String, Value>>, at: &str, outputs: &[&'static str]) -> Result<Options, Failure> {
        let get = |k: &str| o.and_then(|o| o.get(k));
        let key = |k: &str| if at.is_empty() { k.to_string() } else { format!("{at}.{k}") };
        let packs = match get("packs") {
            None | Some(Value::Null) => vec![String::from(morphscreen_core::catalog::ALL)],
            p => names(p, &key("packs"), "pack names")?,
        };
        let image_hosts = names(get("image_hosts"), &key("image_hosts"), "hosts")?;
        let components = match get("components") {
            None | Some(Value::Null) => Vec::new(),
            Some(Value::Array(a)) if a.len() <= MAX_PACKS && a.iter().all(Value::is_object) => a.iter().map(|p| p.to_string()).collect(),
            _ => return Err(Failure::bad("invalid_options", format!("{} is a list of at most {MAX_PACKS} packs, each a JSON object", key("components")))),
        };
        if components.iter().map(String::len).sum::<usize>() > MAX_COMPONENTS {
            return Err(Failure::bad("invalid_options", format!("{} is over {} KB", key("components"), MAX_COMPONENTS >> 10)));
        }
        let output = match get("output") {
            None | Some(Value::Null) => outputs[0],
            Some(Value::String(s)) => *outputs.iter().find(|o| **o == s.as_str()).ok_or_else(|| Failure::bad("invalid_options", format!("{} is one of {}", key("output"), outputs.join(", "))))?,
            _ => return Err(Failure::bad("invalid_options", format!("{} is one of {}", key("output"), outputs.join(", ")))),
        };
        let repair = match get("repair") {
            None | Some(Value::Null) => true,
            Some(Value::Bool(b)) => *b,
            _ => return Err(Failure::bad("invalid_options", format!("{} is true or false", key("repair")))),
        };
        let (images, image_alts) = images(get("images"), &key("images"))?;
        let photos = photos(get("photos"), &key("photos"))?;
        Ok(Options { packs, components, image_hosts, images: Arc::new(images), image_alts, photos, output, repair })
    }
}
