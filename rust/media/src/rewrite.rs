//! An answer's image requests, filled. The app's own pictures, given with
//! the request, are asked for by id, `![alt](img:3)` or a component's
//! `image="img:3"`, and get their URL (and in an image, their credit) at once. With the app's own photo key, each `![alt](find)` becomes
//! the photo its provider had (its address there, the credit as its title),
//! or stays as it is when nothing good enough was found; a photo the model
//! linked from a host the reader may not load from is asked for the same way,
//! by its alt text, since a wrong or dead link is worse than none (roadmap Q14).

use crate::search::Photo;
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

/// One of the app's own pictures.
#[derive(Clone, Debug, PartialEq)]
pub struct AppImage {
    pub url: String,
    /// Shown under it, as written (Markdown links allowed).
    pub credit: String,
}

/// The app's pictures by id.
pub type Images = HashMap<String, AppImage>;

/// What an image request asks for.
#[derive(Clone, Debug, PartialEq)]
pub enum Ask {
    /// A photo searched for by its alt text.
    Find(String),
    /// One of the app's pictures: its id, and the alt text written.
    Image(String, String),
    /// One of the app's pictures as a component's attribute, `image="img:3"`:
    /// its id, the address going between the quotes.
    Address(String),
}

/// Where each image request sits: (start, end, what it asks), skipping code.
/// `img:` ids always are, in an image or as an attribute's whole value; with
/// `search`, `find` and a described photo from a host the reader may not
/// load from are too.
pub fn asks(text: &str, loads: &ImagePolicy, search: bool) -> Vec<(usize, usize, Ask)> {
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
                        if let Some(id) = src.strip_prefix("img:") {
                            out.push((at + s, at + end, Ask::Image(id.trim().to_string(), alt)));
                        } else if search && (src == "find" || (!alt.trim().is_empty() && !loads.allows(&src))) {
                            out.push((at + s, at + end, Ask::Find(alt)));
                        }
                        i = end;
                    }
                    None => i = s + 2,
                }
            }
            let mut i = 0;
            while let Some(p) = line[i..].find("\"img:") {
                let s = i + p + 1;
                i = s;
                let Some(len) = line[s..].find('"') else { break };
                if line[..s].matches('`').count() % 2 == 0 {
                    out.push((at + s, at + s + len, Ask::Address(line[s + 4..s + len].trim().to_string())));
                }
                i = s + len + 1;
            }
        }
        at += line.len();
    }
    out.sort_by_key(|r| r.0);
    out
}

/// Where in `line` an attribute that may be one of the app's pictures,
/// `"img:3"`, starts its value; with the line not over, also a `"` at its end
/// that may yet start one.
pub fn address_at(line: &str, complete: bool) -> Option<usize> {
    let mut i = 0;
    while let Some(p) = line[i..].find("\"img:") {
        let s = i + p;
        if line[..s].matches('`').count() % 2 == 0 {
            return Some(s + 1);
        }
        i = s + 5;
    }
    if complete {
        return None;
    }
    let tail = line.rfind('"')?;
    ("\"img:".starts_with(&line[tail..]) && line[..tail].matches('`').count() % 2 == 0).then_some(tail + 1)
}

/// `text` with its requests filled: the app's pictures by id, the searched
/// photos found so far. An unknown id becomes `find`, which the renderers
/// show as its description.
pub fn fill_with(text: &str, loads: &ImagePolicy, search: bool, found: &Found, images: &Images) -> (String, Report) {
    let reqs = asks(text, loads, search);
    let mut report = Report::default();
    let mut out = String::with_capacity(text.len() + reqs.len() * 300);
    let mut last = 0;
    for (s, e, ask) in reqs {
        out.push_str(&text[last..s]);
        match ask {
            Ask::Image(id, alt) => match images.get(&id) {
                Some(img) if img.credit.is_empty() => out.push_str(&format!("![{alt}]({})", link(&img.url))),
                Some(img) => out.push_str(&format!("![{alt}]({} \"{}\")", link(&img.url), title(&img.credit))),
                None => out.push_str(&format!("![{alt}](find)")),
            },
            // An id it doesn't have stays as written: the renderers show no picture.
            Ask::Address(id) => match images.get(&id) {
                Some(img) => out.push_str(&link(&img.url)),
                None => out.push_str(&text[s..e]),
            },
            Ask::Find(alt) => {
                report.asked += 1;
                match found.get(&alt) {
                    Some(Ok(Some(p))) => {
                        report.found += 1;
                        if !p.ping.is_empty() {
                            report.pings.push(p.ping.clone());
                        }
                        out.push_str(&format!("![{alt}]({} \"{}\")", link(&p.url), title(&credit(p))));
                    }
                    Some(Err(err)) => {
                        report.errors.push(err.clone());
                        out.push_str(&asked(&text[s..e], &alt));
                    }
                    _ => out.push_str(&asked(&text[s..e], &alt)),
                }
            }
        }
        last = e;
    }
    out.push_str(&text[last..]);
    (out, report)
}

/// What was asked for and what came of it, for logs and the benchmark.
#[derive(Debug, Default)]
pub struct Report {
    pub asked: usize,
    pub found: usize,
    pub errors: Vec<String>,
    /// Download links to call, one per photo shown (Unsplash's).
    pub pings: Vec<String>,
}

/// What each request's search came to, by its alt text; one missing is
/// still being looked for, and stays a request.
pub type Found = HashMap<String, Result<Option<Photo>, String>>;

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
        ImagePolicy::new(None, &["cdn.shop.test", "images.pexels.com"])
    }

    fn finds(t: &str) -> Vec<String> {
        asks(t, &ours(), true).into_iter().filter_map(|(_, _, a)| if let Ask::Find(alt) = a { Some(alt) } else { None }).collect()
    }

    #[test]
    fn finds_requests_outside_code() {
        let t = "![Belém Tower](find)\n`![x](find)` and ![y](https://a/b.jpg)\n```\n![z](find)\n```\n- ![Pastel de nata](find) on a plate\n";
        assert_eq!(finds(t), ["Belém Tower", "y", "Pastel de nata"]);
        assert!(asks(t, &ours(), false).is_empty(), "without a photo key nothing is searched");
    }

    #[test]
    fn a_photo_linked_from_another_site_is_asked_for_by_what_it_shows() {
        // From a real answer: the model hotlinked Unsplash for a Gallery.
        let t = "![Shibuya Crossing at dusk](https://images.unsplash.com/photo-1540959733332-eab4deabeeaf?w=600)\n![Found](https://images.pexels.com/photos/1/a.jpeg)\n![The shop's](https://cdn.shop.test/a.jpg)\n![](https://tracker.test/p.gif)\n";
        assert_eq!(finds(t), ["Shibuya Crossing at dusk"], "the app's own hosts and an undescribed one stay as they are");
    }

    #[test]
    fn one_found_loads_from_its_provider_and_one_not_found_is_left_asking() {
        let photo = Photo { url: "https://images.pexels.com/photos/1/shibuya.jpeg?auto=compress&cs=tinysrgb&w=1280".into(), width: 1280, height: 853, title: String::new(), text: String::new(), creator: "Jane Doe".into(), license: "Pexels License".into(), license_url: "https://www.pexels.com/license/".into(), page: "https://www.pexels.com/photo/1/".into(), source: "Pexels".into(), rank: 0, ping: String::new() };
        let found: Found = [("Shibuya Crossing at dusk".to_string(), Ok(Some(photo))), ("A dashboard mock-up".to_string(), Ok(None))].into_iter().collect();
        let t = "![Shibuya Crossing at dusk](https://images.unsplash.com/photo-1?w=600)\n![A dashboard mock-up](https://images.unsplash.com/photo-2)\n";
        let (out, report) = fill_with(t, &ours(), true, &found, &Images::new());
        assert!(out.starts_with("![Shibuya Crossing at dusk](https://images.pexels.com/photos/1/shibuya.jpeg?auto=compress&cs=tinysrgb&w=1280 \"[Jane Doe](https://www.pexels.com/photo/1/), [Pexels License](https://www.pexels.com/license/), via Pexels\")"), "{out}");
        assert!(out.ends_with("\n![A dashboard mock-up](find)\n") && !out.contains("unsplash"), "{out}");
        assert_eq!((report.asked, report.found), (2, 1));
    }

    /// From a real answer (2026-10-26): a shop's products took the app's
    /// pictures as their image attribute, which was left as the id.
    #[test]
    fn the_apps_pictures_fill_attributes_too() {
        let images: Images = [("1".to_string(), AppImage { url: "https://cdn.shop.test/shoes/1.jpg".into(), credit: "Photo: Shop".into() })].into_iter().collect();
        let t = "<Product name=\"Pegasus 41\" price=\"$119.99\" image=\"img:1\" rating=\"4.6\">\n<Product name=\"Other\" image=\"img:9\">\n`image=\"img:1\"` stays\n![Pegasus](img:1)\n";
        let (out, _) = fill_with(t, &ours(), false, &Found::new(), &images);
        assert_eq!(
            out,
            "<Product name=\"Pegasus 41\" price=\"$119.99\" image=\"https://cdn.shop.test/shoes/1.jpg\" rating=\"4.6\">\n<Product name=\"Other\" image=\"img:9\">\n`image=\"img:1\"` stays\n![Pegasus](https://cdn.shop.test/shoes/1.jpg \"Photo: Shop\")\n"
        );
        assert_eq!(address_at("<Product image=\"img:1\">", true), Some(16));
        assert_eq!(address_at("<Product name=\"Pega", false), None, "a value under way that isn't one");
        assert_eq!(address_at("<Product image=\"im", false), Some(16), "one that may yet be");
        assert_eq!(address_at("<Product image=\"", false), Some(16));
        assert_eq!(address_at("<Product image=\"", true), None);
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
            ping: String::new(),
        };
        let md = format!("![Belém Tower](https://x/v1/media/images/t \"{}\")", title(&credit(&p)));
        let (src, alt, credit, end) = image_at(&md, 0).unwrap();
        assert_eq!((src.as_str(), alt.as_str(), end), ("https://x/v1/media/images/t", "Belém Tower", md.len()));
        let mut plain = String::new();
        morphscreen_core::inline::plain(&credit, &mut plain);
        assert_eq!(plain, "Jane \"JD\" Doe, CC BY-SA 4.0, via Wikimedia Commons");
    }
}
