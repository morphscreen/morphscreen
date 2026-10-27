//! Visits to the website, counted without cookies (roadmap N6): totals a day
//! by page, where the visit came from and country, for the admin's funnel.
//!
//!   POST /v1/visit   {path, source}   204, whether it was counted or not
//!
//! A visitor is told apart for the day by a hash of their address and their
//! browser's user agent under a secret made each day and never stored. The
//! hashes live in memory until the day ends and go with the secret, so
//! nothing kept can follow a visitor from one day to the next, and the
//! address itself is never kept. A visitor's pages count once each a day, so
//! reloading counts nothing; a restart forgets the day's visitors, so after
//! one a visitor may be counted twice that day.

use crate::{Api, Client, Failure};
use axum::body::Bytes;
use axum::extract::State;
use axum::http::{header, HeaderMap, StatusCode};
use axum::Extension;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
use std::net::IpAddr;
use std::sync::{Arc, Mutex};

/// Visitors held in a day; past this the day's new ones aren't counted.
const MOST: usize = 200_000;

/// Browsers that aren't people.
const BOTS: &[&str] = &["bot", "crawl", "spider", "slurp", "headless", "lighthouse", "preview", "facebookexternalhit", "python", "curl", "wget"];

#[derive(Default)]
pub struct Visits {
    today: Mutex<Day>,
}

#[derive(Default)]
struct Day {
    day: i64,
    secret: Vec<u8>,
    /// Each visitor's hash, and the pages they've seen today.
    seen: HashMap<[u8; 16], HashSet<String>>,
}

/// What a page seen adds to the day's totals.
#[derive(Debug, PartialEq)]
pub enum Seen {
    /// Already counted today.
    Again,
    /// A page new to this visitor today, and whether the visitor is new too.
    Page { new_visitor: bool },
}

impl Visits {
    /// Notes `path` seen by the visitor at `ip` with `agent` on `day` (days since 1970, UTC).
    pub fn see(&self, day: i64, ip: IpAddr, agent: &str, path: &str) -> Seen {
        let mut t = self.today.lock().unwrap();
        if t.day != day || t.secret.is_empty() {
            *t = Day { day, secret: crate::signup::random(32), seen: HashMap::new() };
        }
        let mut h = Sha256::new();
        h.update(&t.secret);
        h.update(ip.to_string().as_bytes());
        h.update([0]);
        h.update(agent.as_bytes());
        let id: [u8; 16] = h.finalize()[..16].try_into().unwrap();
        let full = t.seen.len() >= MOST;
        match t.seen.get_mut(&id) {
            Some(pages) => {
                if pages.len() < 64 && pages.insert(path.to_string()) {
                    Seen::Page { new_visitor: false }
                } else {
                    Seen::Again
                }
            }
            None if full => Seen::Again,
            None => {
                t.seen.insert(id, HashSet::from([path.to_string()]));
                Seen::Page { new_visitor: true }
            }
        }
    }
}

/// A page's path as the site writes it: "/", "/pricing", "/compare/openui".
fn path(v: Option<&Value>) -> Option<String> {
    let p = v?.as_str()?;
    let ok = p.starts_with('/') && p.len() <= 100 && p.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"/-_.".contains(&b));
    ok.then(|| p.to_string())
}

/// Where the visit came from, as a short name: a UTM source or a host.
fn source(v: Option<&Value>) -> String {
    let s: String = v.and_then(Value::as_str).unwrap_or("").trim().to_ascii_lowercase().chars().filter(|c| c.is_ascii_alphanumeric() || "-_.".contains(*c)).take(64).collect();
    if s.is_empty() {
        "direct".into()
    } else {
        s
    }
}

fn bot(agent: &str) -> bool {
    let a = agent.to_ascii_lowercase();
    a.is_empty() || BOTS.iter().any(|b| a.contains(b))
}

/// Days since 1970 (UTC).
fn today() -> i64 {
    (std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs() / 86_400) as i64
}

pub async fn visit(State(api): State<Arc<Api>>, Extension(Client(ip)): Extension<Client>, headers: HeaderMap, body: Bytes) -> Result<StatusCode, Failure> {
    let done = Ok(StatusCode::NO_CONTENT);
    let Some(meter) = api.meter.as_ref() else { return done };
    let agent = headers.get(header::USER_AGENT).and_then(|v| v.to_str().ok()).unwrap_or("");
    let Ok(o) = serde_json::from_slice::<Value>(&body) else { return done };
    let Some(page) = path(o.get("path")) else { return done };
    if bot(agent) {
        return done;
    }
    let day = today();
    let Seen::Page { new_visitor } = api.visits.see(day, ip, agent, &page) else { return done };
    let country = api.countries.as_ref().and_then(|c| c.country(ip)).unwrap_or_else(|| "--".into());
    let from = source(o.get("source"));
    let c = meter.pool.get().await.map_err(|e| crate::signup::unavailable(e.to_string()))?;
    c.execute(
        "INSERT INTO visits (day, path, source, country, pages, visitors) VALUES (DATE '1970-01-01' + $1::int, $2, $3, $4, 1, $5)
         ON CONFLICT (day, path, source, country) DO UPDATE SET pages = visits.pages + 1, visitors = visits.visitors + EXCLUDED.visitors",
        &[&(day as i32), &page, &from, &country, &(new_visitor as i32)],
    )
    .await
    .map_err(|e| crate::signup::unavailable(crate::db::said(e)))?;
    done
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_visitor_counts_once_a_day_and_each_page_once() {
        let v = Visits::default();
        let ip: IpAddr = "203.0.113.9".parse().unwrap();
        assert_eq!(v.see(1, ip, "Firefox", "/"), Seen::Page { new_visitor: true });
        assert_eq!(v.see(1, ip, "Firefox", "/"), Seen::Again, "a reload");
        assert_eq!(v.see(1, ip, "Firefox", "/pricing"), Seen::Page { new_visitor: false });
        assert_eq!(v.see(1, ip, "Chrome", "/"), Seen::Page { new_visitor: true }, "another browser on the network");
        assert_eq!(v.see(2, ip, "Firefox", "/"), Seen::Page { new_visitor: true }, "the next day, a new secret");
    }

    #[test]
    fn what_a_visit_says_is_held_to_its_shape() {
        assert_eq!(path(Some(&"/compare/openui".into())).as_deref(), Some("/compare/openui"));
        for bad in ["pricing", "/Pricing", "/a?b=c", "/<script>"] {
            assert_eq!(path(Some(&bad.into())), None, "{bad}");
        }
        assert_eq!(source(Some(&"News.YCombinator.com".into())), "news.ycombinator.com");
        assert_eq!(source(Some(&"".into())), "direct");
        assert_eq!(source(None), "direct");
        assert!(bot("Mozilla/5.0 (compatible; Googlebot/2.1)") && bot("") && !bot("Mozilla/5.0 (Macintosh) Firefox/140.0"));
    }
}
