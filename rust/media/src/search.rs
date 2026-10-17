//! Where photos come from: Wikimedia Commons (places, landmarks, species,
//! artworks, things with names) and Openverse (Flickr and other open
//! collections: dishes, everyday scenes). Only licenses that allow use in a
//! commercial app with credit: public domain, CC0, CC BY and CC BY-SA.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::time::Duration;

pub const USER_AGENT: &str = "morphscreen-media/0.1 (https://morphscreen.com)";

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
pub async fn commons(http: &reqwest::Client, query: &str, drawings: bool) -> Result<Vec<Photo>, String> {
    let q = format!("{query} filetype:{}", if drawings { "bitmap|drawing" } else { "bitmap" });
    let r = http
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
        ])
        .send()
        .await
        .map_err(|e| format!("commons: {e}"))?;
    if !r.status().is_success() {
        return Err(format!("commons: HTTP {}", r.status()));
    }
    let v: Value = r.json().await.map_err(|e| format!("commons: {e}"))?;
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
        });
    }
    out.sort_by_key(|p| p.rank);
    Ok(out)
}

/// A registered client's token (OPENVERSE_CLIENT_ID and _SECRET): many more
/// searches a day than anonymous use. Tokens last about 12 hours; one is
/// fetched again a few minutes before it runs out.
async fn openverse_token(http: &reqwest::Client) -> Option<String> {
    use std::sync::Mutex;
    use std::time::{Duration, Instant};
    static TOKEN: Mutex<Option<(String, Instant)>> = Mutex::new(None);
    let (id, secret) = (std::env::var("OPENVERSE_CLIENT_ID").ok()?, std::env::var("OPENVERSE_CLIENT_SECRET").ok()?);
    if let Some((t, until)) = TOKEN.lock().ok()?.clone() {
        if Instant::now() < until {
            return Some(t);
        }
    }
    let v: Value = http
        .post("https://api.openverse.org/v1/auth_tokens/token/")
        .form(&[("grant_type", "client_credentials"), ("client_id", id.as_str()), ("client_secret", secret.as_str())])
        .send()
        .await
        .ok()?
        .json()
        .await
        .ok()?;
    let token = v["access_token"].as_str()?.to_string();
    let life = v["expires_in"].as_u64().unwrap_or(3600).saturating_sub(300).max(60);
    *TOKEN.lock().ok()? = Some((token.clone(), Instant::now() + Duration::from_secs(life)));
    Some(token)
}

/// Openverse search, filtered to licenses that allow commercial use and changes
/// (we resize).
pub async fn openverse(http: &reqwest::Client, query: &str) -> Result<Vec<Photo>, String> {
    let mut req = http.get("https://api.openverse.org/v1/images/").query(&[("q", query), ("license_type", "commercial,modification"), ("page_size", "12"), ("mature", "false")]);
    if let Some(t) = openverse_token(http).await {
        req = req.bearer_auth(t);
    }
    let r = req.send().await.map_err(|e| format!("openverse: {e}"))?;
    if !r.status().is_success() {
        return Err(format!("openverse: HTTP {}", r.status()));
    }
    let v: Value = r.json().await.map_err(|e| format!("openverse: {e}"))?;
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
        });
    }
    Ok(out)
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

async fn wikidata(http: &reqwest::Client, q: &[(&str, &str)]) -> Result<Value, String> {
    http.get("https://www.wikidata.org/w/api.php").query(q).send().await.map_err(|e| format!("wikidata: {e}"))?.json().await.map_err(|e| format!("wikidata: {e}"))
}

/// What the best matches for `name` are, by label or alias.
pub async fn kind_of(http: &reqwest::Client, name: &str) -> Result<Kind, String> {
    let r = wikidata(http, &[("action", "wbsearchentities"), ("search", name), ("language", "en"), ("limit", "5"), ("format", "json")]).await?;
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
    let e = wikidata(http, &[("action", "wbgetentities"), ("ids", ids.join("|").as_str()), ("props", "claims"), ("format", "json")]).await?;
    // The best known of those decides (Wikidata ranks it first): "Mona Lisa"
    // is the painting, though a singer has the name too.
    let id = &ids[0];
    let human = e["entities"][id]["claims"]["P31"].as_array().into_iter().flatten().any(|c| c["mainsnak"]["datavalue"]["value"]["id"].as_str() == Some("Q5"));
    Ok(if human { Kind::Person } else { Kind::Thing })
}

/// Whether a word is a given name ("Elena", "Aisha"), by Wikidata's items for given names.
pub async fn is_given_name(http: &reqwest::Client, word: &str) -> Result<bool, String> {
    let r = wikidata(http, &[("action", "wbsearchentities"), ("search", word), ("language", "en"), ("limit", "7"), ("format", "json")]).await?;
    let want = word.to_lowercase();
    Ok(r["search"].as_array().into_iter().flatten().any(|x| {
        let d = x["description"].as_str().unwrap_or("").to_lowercase();
        x["label"].as_str().is_some_and(|l| l.to_lowercase() == want) && (d.contains("given name") || d.contains("first name"))
    }))
}

#[cfg(test)]
mod tests {
    use super::tidy_creator;

    #[test]
    fn a_credit_names_the_author() {
        assert_eq!(tidy_creator("Martin Olsson (mnemo on wikipedia and commons, martin@minimum.se)"), "Martin Olsson");
        assert_eq!(tidy_creator("Filipe Rocha,user:sacavem (pt) http://pt.wikipedia.org/wiki/User:Sacavem"), "Filipe Rocha");
        assert_eq!(tidy_creator("Dale Cruse - 10M views from San Francisco, CA, USA"), "Dale Cruse");
        assert_eq!(tidy_creator("Alvesgaspar"), "Alvesgaspar");
        assert_eq!(tidy_creator("(talk)"), "Unknown author");
    }
}
