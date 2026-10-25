//! Where photos come from: Wikimedia Commons (places, landmarks, species,
//! artworks, things with names) and Openverse (Flickr and other open
//! collections: dishes, everyday scenes). Only licenses that allow use in a
//! commercial app with credit: public domain, CC0, CC BY and CC BY-SA. An app
//! may bring its own key for Openverse, Pexels or Unsplash (roadmap Q14);
//! its searches then go there, on its own quota, in place of our Openverse.
//! Every call goes through its source's gate (pace.rs).

use crate::pace::{Gate, Rules};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// Who we are, and how to reach us, for the sources' operators.
pub const USER_AGENT: &str = "morphscreen-media/0.1 (https://morphscreen.com; support@morphscreen.com)";

/// A photo we may show, and what its credit needs.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Photo {
    /// The image file at a display size, upstream.
    pub url: String,
    pub width: u32,
    pub height: u32,
    /// Its title there.
    pub title: String,
    /// Its description, categories or tags, for matching against the request.
    pub text: String,
    pub creator: String,
    /// "CC BY-SA 4.0", "CC0 1.0", "Public domain".
    pub license: String,
    pub license_url: String,
    /// Its page there, where the full attribution lives.
    pub page: String,
    /// "Wikimedia Commons", "Flickr"...
    pub source: String,
    /// Its rank in its source's results (0 is first).
    pub rank: usize,
    /// Shown from its source's own address, not our proxy (Unsplash's terms).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub hotlink: bool,
    /// Called each time the photo goes into an answer (Unsplash's download count).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub ping: String,
}

/// An app's own photo key, used for its searches in place of our Openverse.
#[derive(Clone, Debug, PartialEq)]
pub enum AppPhotos {
    Openverse { id: String, secret: String },
    Pexels { key: String },
    /// `app` is the app's name on Unsplash, for the credit's links.
    Unsplash { key: String, app: String },
}

impl AppPhotos {
    /// The provider's name.
    pub fn name(&self) -> &'static str {
        match self {
            AppPhotos::Openverse { .. } => "openverse",
            AppPhotos::Pexels { .. } => "pexels",
            AppPhotos::Unsplash { .. } => "unsplash",
        }
    }

    /// Names the key in cache paths and gates without holding it.
    pub fn id(&self) -> String {
        let key = match self {
            AppPhotos::Openverse { id, .. } => id,
            AppPhotos::Pexels { key } | AppPhotos::Unsplash { key, .. } => key,
        };
        format!("{}-{}", self.name(), &crate::hash(key)[..16])
    }

    /// Whether a photo is one only this key may show: one its provider
    /// found under its own terms (an Openverse client's are open licenses,
    /// like ours).
    pub fn owns(&self, p: &Photo) -> bool {
        match self {
            AppPhotos::Openverse { .. } => false,
            AppPhotos::Pexels { .. } => p.source == "Pexels",
            AppPhotos::Unsplash { .. } => p.hotlink,
        }
    }

    /// The host its photos load from, when readers load them from it.
    pub fn host(&self) -> Option<&'static str> {
        matches!(self, AppPhotos::Unsplash { .. }).then_some("images.unsplash.com")
    }
}

/// What searches go out through: one client, each source's gate.
pub struct Net {
    pub http: reqwest::Client,
    /// Commons and Wikidata, one gate: Wikimedia counts a client across its wikis.
    pub wikimedia: Arc<Gate>,
    /// A Wikimedia OAuth 2 access token (MORPHSCREEN_WIKIMEDIA_TOKEN): three calls at a time, not one.
    pub wikimedia_token: Option<String>,
    pub openverse: Arc<Gate>,
    /// Our registered Openverse client (OPENVERSE_CLIENT_ID and _SECRET).
    pub openverse_client: Option<(String, String)>,
    /// Photo files: upload.wikimedia.org's, and every other host's.
    pub wikimedia_files: Arc<Gate>,
    pub files: Arc<Gate>,
    /// Each app key's own gate, its provider's headers pacing it.
    apps: Mutex<HashMap<String, Arc<Gate>>>,
    tokens: Mutex<HashMap<String, (String, std::time::Instant)>>,
}

impl Net {
    pub fn from_env() -> Net {
        let var = |k: &str| std::env::var(k).ok().filter(|v| !v.trim().is_empty());
        Net::new(var("MORPHSCREEN_WIKIMEDIA_TOKEN"), var("OPENVERSE_CLIENT_ID").zip(var("OPENVERSE_CLIENT_SECRET")))
    }

    pub fn new(wikimedia_token: Option<String>, openverse_client: Option<(String, String)>) -> Net {
        Net {
            http: client(),
            wikimedia: Gate::new("wikimedia", Rules::wikimedia(wikimedia_token.is_some())),
            wikimedia_token,
            openverse: Gate::new("openverse", Rules::openverse(openverse_client.is_some())),
            openverse_client,
            wikimedia_files: Gate::new("upload.wikimedia.org", Rules::wikimedia_files()),
            files: Gate::new("files", Rules::other()),
            apps: Mutex::new(HashMap::new()),
            tokens: Mutex::new(HashMap::new()),
        }
    }

    /// The gate for an app's key; a registered Openverse client keeps
    /// Openverse's registered limits.
    pub fn app_gate(&self, app: &AppPhotos) -> Arc<Gate> {
        let rules = if matches!(app, AppPhotos::Openverse { .. }) { Rules::openverse(true) } else { Rules::other() };
        self.apps.lock().unwrap().entry(app.id()).or_insert_with(|| Gate::new(app.name(), rules)).clone()
    }
}

/// A JSON answer through `gate`; the gate is held until the body is read, so
/// a slow call counts as slow.
async fn json(gate: &Arc<Gate>, req: reqwest::RequestBuilder, what: &str) -> Result<Value, String> {
    let mut permit = gate.enter().await?;
    let r = req.send().await.map_err(|e| format!("{what}: {e}"))?;
    permit.answered(r.status(), r.headers());
    if !r.status().is_success() {
        return Err(format!("{what}: HTTP {}", r.status()));
    }
    r.json().await.map_err(|e| format!("{what}: {e}"))
}

pub fn client() -> reqwest::Client {
    reqwest::Client::builder()
        .user_agent(USER_AGENT)
        .timeout(Duration::from_secs(8))
        .connect_timeout(Duration::from_secs(4))
        .build()
        .expect("http client")
}

/// Text inside HTML (Commons gives authors and descriptions as HTML).
pub fn strip_html(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut tag = false;
    for c in s.chars() {
        match c {
            '<' => tag = true,
            '>' if tag => tag = false,
            c if !tag => out.push(c),
            _ => {}
        }
    }
    let out = out.replace("&amp;", "&").replace("&quot;", "\"").replace("&#039;", "'").replace("&nbsp;", " ").replace("&lt;", "<").replace("&gt;", ">");
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// An author as a credit line names them: without the email addresses,
/// links, "User:" handles and asides authors add ("Martin Olsson (mnemo on
/// wikipedia and commons, martin@...)" is "Martin Olsson"). Their page,
/// linked from the credit, keeps the full attribution.
pub fn tidy_creator(s: &str) -> String {
    let mut out = String::new();
    let mut depth = 0;
    for c in s.chars() {
        match c {
            '(' | '[' => depth += 1,
            ')' | ']' if depth > 0 => depth -= 1,
            c if depth == 0 => out.push(c),
            _ => {}
        }
    }
    // A "User:" handle and whatever follows it.
    if let Some(i) = out.to_lowercase().find("user:") {
        out.truncate(i);
    }
    let words: Vec<&str> = out
        .split_whitespace()
        .filter(|w| !w.contains('@') && !w.contains("://") && !w.to_lowercase().starts_with("user:") && !w.starts_with("www."))
        .collect();
    let mut t = words.join(" ");
    // "Dale Cruse - 10M views from San Francisco": the name before the dash.
    for sep in [" - ", " – ", " | "] {
        if let Some((a, _)) = t.split_once(sep) {
            t = a.to_string();
        }
    }
    let t = t.trim_matches(|c: char| c.is_whitespace() || c == ',' || c == ';' || c == '-').to_string();
    if t.is_empty() { "Unknown author".into() } else { t }
}

/// Whether a Commons license is one we can show with credit.
fn commons_license_ok(short: &str) -> bool {
    let s = short.to_ascii_lowercase();
    let cc = (s.starts_with("cc by") || s.starts_with("cc-by")) && !s.contains("nc") && !s.contains("nd");
    cc || s.starts_with("cc0") || s.contains("public domain") || s == "pd" || s.starts_with("pd-") || s.starts_with("pd ")
}

/// Commons search, photos only (`filetype:bitmap`), or drawings too when the
/// request is for a diagram.
pub async fn commons(net: &Net, query: &str, drawings: bool) -> Result<Vec<Photo>, String> {
    let q = format!("{query} filetype:{}", if drawings { "bitmap|drawing" } else { "bitmap" });
    let mut req = net
        .http
        .get("https://commons.wikimedia.org/w/api.php")
        .query(&[
            ("action", "query"),
            ("format", "json"),
            ("formatversion", "2"),
            ("generator", "search"),
            ("gsrsearch", q.as_str()),
            ("gsrnamespace", "6"),
            ("gsrlimit", "12"),
            ("prop", "imageinfo"),
            ("iiprop", "url|size|mime|extmetadata"),
            ("iiurlwidth", "1280"),
            ("iiextmetadatafilter", "Artist|LicenseShortName|LicenseUrl|ObjectName|ImageDescription|Restrictions|Categories"),
        ]);
    if let Some(t) = &net.wikimedia_token {
        req = req.bearer_auth(t);
    }
    let v = json(&net.wikimedia, req, "commons").await?;
    let mut out = Vec::new();
    for p in v["query"]["pages"].as_array().into_iter().flatten() {
        let Some(ii) = p["imageinfo"].get(0) else { continue };
        let m = &ii["extmetadata"];
        let g = |k: &str| m[k]["value"].as_str().unwrap_or("").to_string();
        let license = strip_html(&g("LicenseShortName"));
        // Personality rights, trademarks and the like: not ours to show in someone's app.
        if !commons_license_ok(&license) || !g("Restrictions").trim().is_empty() {
            continue;
        }
        let mime = ii["mime"].as_str().unwrap_or("");
        if !matches!(mime, "image/jpeg" | "image/png" | "image/webp" | "image/svg+xml") {
            continue;
        }
        let title = p["title"].as_str().unwrap_or("").trim_start_matches("File:").to_string();
        let stem = title.rsplit_once('.').map(|(a, _)| a.to_string()).unwrap_or(title.clone());
        let text = format!("{} {} {}", strip_html(&g("ObjectName")), strip_html(&g("ImageDescription")).chars().take(400).collect::<String>(), g("Categories").replace('|', " ; "));
        let (w, h) = (ii["thumbwidth"].as_u64().unwrap_or(0) as u32, ii["thumbheight"].as_u64().unwrap_or(0) as u32);
        let full_w = ii["width"].as_u64().unwrap_or(0) as u32;
        let Some(url) = ii["thumburl"].as_str().or_else(|| ii["url"].as_str()) else { continue };
        // Without the tracking parameters Commons adds.
        let url = url.split('?').next().unwrap_or(url);
        let creator = tidy_creator(&strip_html(&g("Artist")));
        let license_url = g("LicenseUrl");
        out.push(Photo {
            url: url.to_string(),
            title: stem,
            width: if w > 0 { w } else { full_w },
            height: h,
            text,
            creator: if creator.is_empty() { "Unknown author".into() } else { creator },
            license: if license.to_ascii_lowercase().contains("public domain") || license.to_ascii_lowercase().starts_with("pd") { "public domain".into() } else { license },
            license_url,
            page: ii["descriptionurl"].as_str().unwrap_or("").to_string(),
            source: "Wikimedia Commons".into(),
            rank: p["index"].as_u64().unwrap_or(99).saturating_sub(1) as usize,
            hotlink: false,
            ping: String::new(),
        });
    }
    out.sort_by_key(|p| p.rank);
    Ok(out)
}

/// A registered client's token: many more searches a day than anonymous
/// use. Tokens last about 12 hours; one is fetched again a few minutes
/// before it runs out.
async fn openverse_token(net: &Net, gate: &Arc<Gate>, id: &str, secret: &str) -> Result<String, String> {
    use std::time::Instant;
    if let Some((t, until)) = net.tokens.lock().unwrap().get(id).cloned() {
        if Instant::now() < until {
            return Ok(t);
        }
    }
    let req = net.http.post("https://api.openverse.org/v1/auth_tokens/token/").form(&[("grant_type", "client_credentials"), ("client_id", id), ("client_secret", secret)]);
    let v = json(gate, req, "openverse token").await?;
    let token = v["access_token"].as_str().ok_or("openverse token: none in the answer")?.to_string();
    let life = v["expires_in"].as_u64().unwrap_or(3600).saturating_sub(300).max(60);
    net.tokens.lock().unwrap().insert(id.to_string(), (token.clone(), Instant::now() + Duration::from_secs(life)));
    Ok(token)
}

/// Openverse search, filtered to licenses that allow commercial use and changes
/// (we resize): with the app's own client when it gave one, else ours.
pub async fn openverse(net: &Net, query: &str, app: Option<&AppPhotos>) -> Result<Vec<Photo>, String> {
    let req = net.http.get("https://api.openverse.org/v1/images/").query(&[("q", query), ("license_type", "commercial,modification"), ("page_size", "12"), ("mature", "false")]);
    let (gate, client) = match app {
        Some(a @ AppPhotos::Openverse { id, secret }) => (net.app_gate(a), Some((id.clone(), secret.clone()))),
        _ => (net.openverse.clone(), net.openverse_client.clone()),
    };
    let req = match client {
        Some((id, secret)) => match openverse_token(net, &gate, &id, &secret).await {
            Ok(t) => req.bearer_auth(t),
            // Our own client failing: search anonymously rather than not at all.
            Err(_) if app.is_none() => req,
            Err(e) => return Err(e),
        },
        None => req,
    };
    let v = json(&gate, req, "openverse").await?;
    let mut out = Vec::new();
    for (k, x) in v["results"].as_array().into_iter().flatten().enumerate() {
        let s = |key: &str| x[key].as_str().unwrap_or("").to_string();
        let lic = s("license").to_ascii_lowercase();
        if !matches!(lic.as_str(), "by" | "by-sa" | "cc0" | "pdm") {
            continue;
        }
        let license = match lic.as_str() {
            "cc0" => "CC0 1.0".to_string(),
            "pdm" => "public domain".to_string(),
            l => format!("CC {} {}", l.to_ascii_uppercase(), s("license_version")),
        };
        let tags: Vec<String> = x["tags"].as_array().into_iter().flatten().filter_map(|t| t["name"].as_str().map(str::to_string)).collect();
        let provider = s("source");
        out.push(Photo {
            url: s("url"),
            width: x["width"].as_u64().unwrap_or(0) as u32,
            height: x["height"].as_u64().unwrap_or(0) as u32,
            title: s("title"),
            text: tags.join(" ; "),
            creator: if s("creator").is_empty() { "Unknown author".into() } else { tidy_creator(&s("creator")) },
            license,
            license_url: s("license_url"),
            page: s("foreign_landing_url"),
            source: match provider.as_str() {
                "flickr" => "Flickr".into(),
                "wikimedia" => "Wikimedia Commons".into(),
                p => p.to_string(),
            },
            rank: k,
            hotlink: false,
            ping: String::new(),
        });
    }
    Ok(out)
}

/// Pexels search on the app's key (200 an hour and 20,000 a month by
/// default). Its photos are free to use; we credit the photographer and
/// Pexels anyway, and serve them through our proxy like the others.
pub async fn pexels(net: &Net, app: &AppPhotos, query: &str) -> Result<Vec<Photo>, String> {
    let AppPhotos::Pexels { key } = app else { return Ok(Vec::new()) };
    let req = net.http.get("https://api.pexels.com/v1/search").query(&[("query", query), ("per_page", "12")]).header("authorization", key);
    let v = json(&net.app_gate(app), req, "pexels").await?;
    Ok(read_pexels(&v))
}

pub fn read_pexels(v: &Value) -> Vec<Photo> {
    let mut out = Vec::new();
    for (k, x) in v["photos"].as_array().into_iter().flatten().enumerate() {
        let s = |key: &str| x[key].as_str().unwrap_or("").to_string();
        let (w, h) = (x["width"].as_u64().unwrap_or(0), x["height"].as_u64().unwrap_or(0));
        let Some(original) = x["src"]["original"].as_str() else { continue };
        if w == 0 || h == 0 {
            continue;
        }
        let creator = s("photographer");
        out.push(Photo {
            // Pexels sizes a photo by its query: 1280 wide, smaller ones from it (serve::sized).
            url: format!("{original}?auto=compress&cs=tinysrgb&w=1280"),
            width: 1280,
            height: (h * 1280 / w) as u32,
            title: s("alt"),
            text: s("alt"),
            creator: if creator.is_empty() { "Unknown author".into() } else { tidy_creator(&creator) },
            license: "Pexels License".into(),
            license_url: "https://www.pexels.com/license/".into(),
            page: s("url"),
            source: "Pexels".into(),
            rank: k,
            hotlink: false,
            ping: String::new(),
        });
    }
    out
}

/// Unsplash search on the app's key (50 an hour, 1,000 once Unsplash approves
/// the app). Its terms ask that photos load from Unsplash's own address, that
/// each use be counted at its download link, and that the credit link the
/// photographer and Unsplash, tagged with the app's name.
pub async fn unsplash(net: &Net, app: &AppPhotos, query: &str) -> Result<Vec<Photo>, String> {
    let AppPhotos::Unsplash { key, app: name } = app else { return Ok(Vec::new()) };
    let req = net
        .http
        .get("https://api.unsplash.com/search/photos")
        .query(&[("query", query), ("per_page", "12"), ("content_filter", "high")])
        .header("authorization", format!("Client-ID {key}"))
        .header("accept-version", "v1");
    let v = json(&net.app_gate(app), req, "unsplash").await?;
    Ok(read_unsplash(&v, name))
}

pub fn read_unsplash(v: &Value, app: &str) -> Vec<Photo> {
    let name: String = app.chars().filter(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-')).collect();
    let utm = format!("utm_source={name}&utm_medium=referral");
    let mut out = Vec::new();
    for (k, x) in v["results"].as_array().into_iter().flatten().enumerate() {
        let s = |v: &Value| v.as_str().unwrap_or("").to_string();
        let Some(regular) = x["urls"]["regular"].as_str() else { continue };
        let (w, h) = (x["width"].as_u64().unwrap_or(0), x["height"].as_u64().unwrap_or(0));
        if w == 0 || h == 0 {
            continue;
        }
        let who = s(&x["user"]["name"]);
        let profile = s(&x["user"]["links"]["html"]);
        let (alt, about) = (s(&x["alt_description"]), s(&x["description"]));
        out.push(Photo {
            // The regular size is 1080 wide; its ixid stays, as Unsplash asks.
            url: regular.to_string(),
            width: 1080,
            height: (h * 1080 / w) as u32,
            title: if alt.is_empty() { about.clone() } else { alt.clone() },
            text: format!("{alt} {about}"),
            creator: if who.is_empty() { "Unknown author".into() } else { tidy_creator(&who) },
            license: "Unsplash License".into(),
            license_url: "https://unsplash.com/license".into(),
            page: if profile.is_empty() { String::new() } else { format!("{profile}?{utm}") },
            source: format!("[Unsplash](https://unsplash.com/?{utm})"),
            rank: k,
            hotlink: true,
            ping: s(&x["links"]["download_location"]),
        });
    }
    out
}

/// Tells Unsplash a photo went into an answer, as its terms ask.
pub async fn ping(net: &Net, app: &AppPhotos, url: &str) {
    let AppPhotos::Unsplash { key, .. } = app else { return };
    if !url.starts_with("https://api.unsplash.com/") {
        return;
    }
    let _ = json(&net.app_gate(app), net.http.get(url).header("authorization", format!("Client-ID {key}")), "unsplash download").await;
}

/// What Wikidata says a name is.
#[derive(Debug, PartialEq)]
pub enum Kind {
    /// An instance of human (Q5).
    Person,
    /// Something else whose label or alias is exactly the name.
    Thing,
    /// Nothing called exactly that.
    Unknown,
}

async fn wikidata(net: &Net, q: &[(&str, &str)]) -> Result<Value, String> {
    let mut req = net.http.get("https://www.wikidata.org/w/api.php").query(q);
    if let Some(t) = &net.wikimedia_token {
        req = req.bearer_auth(t);
    }
    json(&net.wikimedia, req, "wikidata").await
}

/// What the best matches for `name` are, by label or alias.
pub async fn kind_of(net: &Net, name: &str) -> Result<Kind, String> {
    let r = wikidata(net, &[("action", "wbsearchentities"), ("search", name), ("language", "en"), ("limit", "5"), ("format", "json")]).await?;
    let want = name.to_lowercase();
    let exact: Vec<&Value> = r["search"].as_array().into_iter().flatten().filter(|x| x["match"]["text"].as_str().is_some_and(|t| t.to_lowercase() == want)).collect();
    let Some(top) = exact.first() else { return Ok(Kind::Unknown) };
    // Wikidata writes common nouns in lower case: "lily" the flower, though
    // Lily is a given name too.
    if exact.iter().any(|x| x["label"].as_str().is_some_and(|l| l.chars().any(char::is_alphabetic) && l == l.to_lowercase())) {
        return Ok(Kind::Thing);
    }
    // The name itself ("Zendaya, female given name"): a person's.
    let d = top["description"].as_str().unwrap_or("").to_lowercase();
    if d.contains("given name") || d.contains("family name") || d.contains("surname") {
        return Ok(Kind::Person);
    }
    let ids: Vec<String> = exact.iter().filter_map(|x| x["id"].as_str().map(str::to_string)).collect();
    let e = wikidata(net, &[("action", "wbgetentities"), ("ids", ids.join("|").as_str()), ("props", "claims"), ("format", "json")]).await?;
    // The best known of those decides (Wikidata ranks it first): "Mona Lisa"
    // is the painting, though a singer has the name too.
    let id = &ids[0];
    let human = e["entities"][id]["claims"]["P31"].as_array().into_iter().flatten().any(|c| c["mainsnak"]["datavalue"]["value"]["id"].as_str() == Some("Q5"));
    Ok(if human { Kind::Person } else { Kind::Thing })
}

/// Whether a word is a given name ("Elena", "Aisha"), by Wikidata's items for given names.
pub async fn is_given_name(net: &Net, word: &str) -> Result<bool, String> {
    let r = wikidata(net, &[("action", "wbsearchentities"), ("search", word), ("language", "en"), ("limit", "7"), ("format", "json")]).await?;
    let want = word.to_lowercase();
    Ok(r["search"].as_array().into_iter().flatten().any(|x| {
        let d = x["description"].as_str().unwrap_or("").to_lowercase();
        x["label"].as_str().is_some_and(|l| l.to_lowercase() == want) && (d.contains("given name") || d.contains("first name"))
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A search answer shaped as Pexels' API docs show one.
    #[test]
    fn a_pexels_photo_is_ours_to_serve_with_its_credit() {
        let v = serde_json::json!({ "page": 1, "per_page": 1, "total_results": 1, "photos": [{
            "id": 2014422, "width": 3024, "height": 2016, "url": "https://www.pexels.com/photo/brown-rocks-during-golden-hour-2014422/",
            "photographer": "Joey Farina", "photographer_url": "https://www.pexels.com/@joey", "alt": "Brown Rocks During Golden Hour",
            "src": { "original": "https://images.pexels.com/photos/2014422/pexels-photo-2014422.jpeg", "large2x": "https://images.pexels.com/photos/2014422/pexels-photo-2014422.jpeg?auto=compress&cs=tinysrgb&dpr=2&h=650&w=940" }
        }]});
        let p = &read_pexels(&v)[0];
        assert_eq!((p.url.as_str(), p.width, p.height, p.hotlink), ("https://images.pexels.com/photos/2014422/pexels-photo-2014422.jpeg?auto=compress&cs=tinysrgb&w=1280", 1280, 853, false));
        assert!(crate::files::IMAGE_HOSTS.contains(&crate::files::host(&p.url)), "served through our proxy");
        assert_eq!(crate::rewrite::credit(p), "[Joey Farina](https://www.pexels.com/photo/brown-rocks-during-golden-hour-2014422/), [Pexels License](https://www.pexels.com/license/), via Pexels");
    }

    /// A search answer shaped as Unsplash's API docs show one.
    #[test]
    fn an_unsplash_photo_loads_from_unsplash_with_its_credit_and_ping() {
        let v = serde_json::json!({ "total": 1, "total_pages": 1, "results": [{
            "id": "eOLpJytrbsQ", "width": 4000, "height": 3000, "description": "A man drinking a coffee.", "alt_description": "white ceramic mug on table",
            "user": { "name": "Jeff Sheldon", "links": { "html": "https://unsplash.com/@ugmonk" } },
            "urls": { "raw": "https://images.unsplash.com/photo-1416339306562-f3d12fefd36f", "regular": "https://images.unsplash.com/photo-1416339306562-f3d12fefd36f?ixid=M3w1&ixlib=rb-4.0.3&q=80&w=1080" },
            "links": { "html": "https://unsplash.com/photos/eOLpJytrbsQ", "download_location": "https://api.unsplash.com/photos/eOLpJytrbsQ/download?ixid=M3w1" }
        }]});
        let p = &read_unsplash(&v, "shop app!")[0];
        assert!(p.hotlink && p.url.contains("ixid=M3w1"), "from Unsplash's address, its ixid kept");
        assert_eq!((p.width, p.height, p.title.as_str()), (1080, 810, "white ceramic mug on table"));
        assert_eq!(p.ping, "https://api.unsplash.com/photos/eOLpJytrbsQ/download?ixid=M3w1");
        assert_eq!(
            crate::rewrite::credit(p),
            "[Jeff Sheldon](https://unsplash.com/@ugmonk?utm_source=shopapp&utm_medium=referral), [Unsplash License](https://unsplash.com/license), via [Unsplash](https://unsplash.com/?utm_source=shopapp&utm_medium=referral)"
        );
        let app = AppPhotos::Unsplash { key: "k".into(), app: "shopapp".into() };
        assert!(app.owns(p) && app.host() == Some("images.unsplash.com"));
        assert!(!app.id().contains('k') || app.id().starts_with("unsplash-"), "the key never in a path: {}", app.id());
    }

    #[test]
    fn a_credit_names_the_author() {
        assert_eq!(tidy_creator("Martin Olsson (mnemo on wikipedia and commons, martin@minimum.se)"), "Martin Olsson");
        assert_eq!(tidy_creator("Filipe Rocha,user:sacavem (pt) http://pt.wikipedia.org/wiki/User:Sacavem"), "Filipe Rocha");
        assert_eq!(tidy_creator("Dale Cruse - 10M views from San Francisco, CA, USA"), "Dale Cruse");
        assert_eq!(tidy_creator("Alvesgaspar"), "Alvesgaspar");
        assert_eq!(tidy_creator("(talk)"), "Unknown author");
    }
}
