//! An answer's photo requests, filled: each `![alt](find)` becomes our proxy's
//! URL with the photo's credit as its title, or stays as it is when nothing
//! good enough was found.

use crate::search::Photo;
use crate::Media;
use futures::stream::{self, StreamExt};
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

/// Where each `find` request sits: (start, end, alt), skipping code.
fn requests(text: &str) -> Vec<(usize, usize, String)> {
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
                        if src == "find" {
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

impl Media {
    /// The answer with its photo requests filled, four searches at a time.
    pub async fn rewrite(&self, text: &str) -> (String, Report) {
        let reqs = requests(text);
        let mut alts: Vec<String> = reqs.iter().map(|r| r.2.clone()).collect();
        alts.sort();
        alts.dedup();
        let results: HashMap<String, Result<Option<Photo>, String>> = stream::iter(alts).map(|a| async move { let r = self.find(&a).await; (a, r) }).buffer_unordered(4).collect().await;
        let mut report = Report { asked: reqs.len(), ..Default::default() };
        let mut out = String::with_capacity(text.len() + reqs.len() * 300);
        let mut last = 0;
        for (s, e, alt) in reqs {
            out.push_str(&text[last..s]);
            match results.get(&alt) {
                Some(Ok(Some(p))) => {
                    report.found += 1;
                    out.push_str(&format!("![{alt}]({} \"{}\")", self.image_url(p), title(&credit(p))));
                }
                Some(Err(err)) => {
                    report.errors.push(err.clone());
                    out.push_str(&text[s..e]);
                }
                _ => out.push_str(&text[s..e]),
            }
            last = e;
        }
        out.push_str(&text[last..]);
        (out, report)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_requests_outside_code() {
        let t = "![Belém Tower](find)\n`![x](find)` and ![y](https://a/b.jpg)\n```\n![z](find)\n```\n- ![Pastel de nata](find) on a plate\n";
        let r: Vec<String> = requests(t).into_iter().map(|r| r.2).collect();
        assert_eq!(r, ["Belém Tower", "Pastel de nata"]);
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
