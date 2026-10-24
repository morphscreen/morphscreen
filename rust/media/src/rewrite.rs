//! An answer's photo requests, filled: each `![alt](find)` becomes our proxy's
//! URL with the photo's credit as its title, or stays as it is when nothing
//! good enough was found. A photo the model linked from another site
//! (Unsplash, say) is asked for the same way, by its alt text: the reader
//! would never load it, and a wrong or dead link is worse than none.

use crate::search::Photo;
use crate::Media;
use futures::stream::{self, StreamExt};
use morphscreen_core::images::ImagePolicy;
use morphscreen_core::inline::image_at;
use std::collections::HashMap;

/// The credit, the way Commons asks for it: author, license, where it's from,
/// with links to the photo's page and the license.
pub fn credit(p: &Photo) -> String {
    let who: String = p.creator.chars().filter(|c| !matches!(c, '[' | ']' | '\n' | '\r')).collect();
    let who = if who.chars().count() > 60 { format!("{}…", who.chars().take(59).collect::<String>().trim_end()) } else { who };
    let who = if p.page.is_empty() { who } else { format!("[{who}]({})", link(&p.page)) };
    let license = if p.license_url.is_empty() || p.license == "public domain" { p.license.clone() } else { format!("[{}]({})", p.license, link(&p.license_url)) };
    format!("{who}, {license}, via {}", p.source)
}

/// A URL that can't end a Markdown link or title early.
fn link(u: &str) -> String {
    u.replace(' ', "%20").replace('(', "%28").replace(')', "%29").replace('"', "%22")
}

fn title(s: &str) -> String {
    s.replace('\\', "\\\\").replace('"', "\\\"")
}

/// Where each photo request sits: (start, end, alt), skipping code. A request
/// is `find`, or a described photo from a host the reader may not load from.
fn requests(text: &str, loads: &ImagePolicy) -> Vec<(usize, usize, String)> {
    let mut out = Vec::new();
    let mut fenced = false;
    let mut at = 0;
    for line in text.split_inclusive('\n') {
        let t = line.trim_start();
        if t.starts_with("```") || t.starts_with("~~~") {
            fenced = !fenced;
        } else if !fenced {
            let mut i = 0;
            while let Some(p) = line[i..].find("![") {
                let s = i + p;
                // Not inside `inline code`.
                if line[..s].matches('`').count() % 2 == 1 {
                    i = s + 2;
                    continue;
                }
                match image_at(line, s) {
                    Some((src, alt, _, end)) => {
                        if src == "find" || (!alt.trim().is_empty() && !loads.allows(&src)) {
                            out.push((at + s, at + end, alt));
                        }
                        i = end;
                    }
                    None => i = s + 2,
                }
            }
        }
        at += line.len();
    }
    out
}

/// What was asked for and what came of it, for logs and the benchmark.
#[derive(Debug, Default)]
pub struct Report {
    pub asked: usize,
    pub found: usize,
    pub errors: Vec<String>,
}

/// What each request's search came to, by its alt text; one missing is
/// still being looked for, and stays a request.
pub type Found = HashMap<String, Result<Option<Photo>, String>>;

impl Media {
    /// The answer with its photo requests filled, four searches at a time;
    /// `hosts` are the app's own image hosts, whose photos stay as they are.
    pub async fn rewrite(&self, text: &str, hosts: &[&str]) -> (String, Report) {
        let mut alts: Vec<String> = self.requests(text, hosts).into_iter().map(|r| r.2).collect();
        alts.sort();
        alts.dedup();
        let found: Found = stream::iter(alts).map(|a| async move { let r = self.find(&a).await; (a, r) }).buffer_unordered(4).collect().await;
        self.fill(text, hosts, &found)
    }

    /// Where each photo request in `text` sits, and what it asks for:
    /// (start, end, alt).
    pub fn requests(&self, text: &str, hosts: &[&str]) -> Vec<(usize, usize, String)> {
        requests(text, &ImagePolicy::new(Some(&self.origin), hosts))
    }

    /// `text` with each request whose photo is in `found` filled.
    pub fn fill(&self, text: &str, hosts: &[&str], found: &Found) -> (String, Report) {
        let reqs = self.requests(text, hosts);
        let mut report = Report { asked: reqs.len(), ..Default::default() };
        let mut out = String::with_capacity(text.len() + reqs.len() * 300);
        let mut last = 0;
        for (s, e, alt) in reqs {
            out.push_str(&text[last..s]);
            match found.get(&alt) {
                Some(Ok(Some(p))) => {
                    report.found += 1;
                    out.push_str(&format!("![{alt}]({} \"{}\")", self.image_url(p), title(&credit(p))));
                }
                Some(Err(err)) => {
                    report.errors.push(err.clone());
                    out.push_str(&asked(&text[s..e], &alt));
                }
                _ => out.push_str(&asked(&text[s..e], &alt)),
            }
            last = e;
        }
        out.push_str(&text[last..]);
        (out, report)
    }
}

/// A request left unfilled: still `find`, never another site's photo, so a
/// reader sees what it stood for and nothing loads from that site.
fn asked(written: &str, alt: &str) -> String {
    if written.contains("](find") {
        written.to_string()
    } else {
        format!("![{alt}](find)")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ours() -> ImagePolicy {
        ImagePolicy::new(Some("https://api.example.com"), &["cdn.shop.test"])
    }

    #[test]
    fn finds_requests_outside_code() {
        let t = "![Belém Tower](find)\n`![x](find)` and ![y](https://a/b.jpg)\n```\n![z](find)\n```\n- ![Pastel de nata](find) on a plate\n";
        let r: Vec<String> = requests(t, &ours()).into_iter().map(|r| r.2).collect();
        assert_eq!(r, ["Belém Tower", "y", "Pastel de nata"]);
    }

    #[test]
    fn a_photo_linked_from_another_site_is_asked_for_by_what_it_shows() {
        // From a real answer: the model hotlinked Unsplash for a Gallery.
        let t = "![Shibuya Crossing at dusk](https://images.unsplash.com/photo-1540959733332-eab4deabeeaf?w=600)\n![Ours](https://api.example.com/v1/media/images/abc)\n![The shop's](https://cdn.shop.test/a.jpg)\n![](https://tracker.test/p.gif)\n";
        let r: Vec<String> = requests(t, &ours()).into_iter().map(|r| r.2).collect();
        assert_eq!(r, ["Shibuya Crossing at dusk"], "ours, the app's own and an undescribed one stay as they are");
    }

    #[tokio::test]
    async fn one_found_becomes_ours_and_one_not_found_is_left_asking() {
        let cache = std::env::temp_dir().join(format!("msmedia-rewrite-{}", std::process::id()));
        let media = Media::new(&[9u8; 32], "https://api.example.com", cache.clone());
        let photo = Photo { url: "https://upload.wikimedia.org/shibuya.jpg".into(), width: 1280, height: 853, title: String::new(), text: String::new(), creator: "Jane Doe".into(), license: "CC BY 2.0".into(), license_url: "https://creativecommons.org/licenses/by/2.0".into(), page: "https://commons.wikimedia.org/wiki/File:Shibuya.jpg".into(), source: "Wikimedia Commons".into(), rank: 0 };
        // Searches answered from the cache, so nothing goes out.
        for (alt, p) in [("Shibuya Crossing at dusk", Some(photo)), ("A dashboard mock-up", None)] {
            let path = cache.join("found").join(format!("{}.json", crate::hash(&crate::pick::query(alt).to_lowercase())));
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, serde_json::to_vec(&crate::Found { photo: p, at: crate::now() }).unwrap()).unwrap();
        }
        let t = "![Shibuya Crossing at dusk](https://images.unsplash.com/photo-1?w=600)\n![A dashboard mock-up](https://images.unsplash.com/photo-2)\n";
        let (out, report) = media.rewrite(t, &[]).await;
        assert!(out.starts_with("![Shibuya Crossing at dusk](https://api.example.com/v1/media/images/"), "{out}");
        assert!(out.contains("via Wikimedia Commons\")\n![A dashboard mock-up](find)\n") && !out.contains("unsplash"), "{out}");
        assert_eq!((report.asked, report.found), (2, 1));
        std::fs::remove_dir_all(&cache).unwrap();
    }

    #[test]
    fn the_credit_survives_the_parser() {
        let p = Photo {
            url: "https://upload.wikimedia.org/x.jpg".into(),
            width: 1280,
            height: 900,
            title: String::new(),
            text: String::new(),
            creator: "Jane \"JD\" [Doe]".into(),
            license: "CC BY-SA 4.0".into(),
            license_url: "https://creativecommons.org/licenses/by-sa/4.0".into(),
            page: "https://commons.wikimedia.org/wiki/File:Torre_(Lisboa).jpg".into(),
            source: "Wikimedia Commons".into(),
            rank: 0,
        };
        let md = format!("![Belém Tower](https://x/v1/media/images/t \"{}\")", title(&credit(&p)));
        let (src, alt, credit, end) = image_at(&md, 0).unwrap();
        assert_eq!((src.as_str(), alt.as_str(), end), ("https://x/v1/media/images/t", "Belém Tower", md.len()));
        let mut plain = String::new();
        morphscreen_core::inline::plain(&credit, &mut plain);
        assert_eq!(plain, "Jane \"JD\" Doe, CC BY-SA 4.0, via Wikimedia Commons");
    }
}
