//! Which photo, if any, an image request gets. The alt text is the request
//! ("Belém Tower on the Tagus"). Some requests get none on purpose: people
//! (the wrong face, or a private person's, does harm) and the answer's own
//! made-up things (a portfolio's "FinTech dashboard", a listing's "Kitchen"
//! would be someone else's). A wrong photo is worse than the description in
//! a tile, so a candidate has to match the request well enough or nothing
//! is shown.

use crate::search::{self, Photo};

/// Words that carry no meaning for matching.
const STOP: &[&str] = &[
    "a", "an", "the", "of", "in", "on", "at", "and", "or", "with", "for", "to", "from", "by", "its", "their", "his", "her", "is", "are", "view", "photo", "image", "picture", "shot", "close", "up", "closeup",
];

/// Things a stock or encyclopedia photo can't stand for: they belong to the
/// answer's own world (an app, a person, a listing's rooms) or are graphics.
const NOT_PHOTOS: &[&str] = &[
    "dashboard", "screenshot", "screen", "app", "ui", "ux", "mockup", "wireframe", "interface", "logo", "website", "web", "landing", "onboarding", "checkout", "design system", "placeholder", "avatar",
    "icon", "banner", "thumbnail", "poster", "headshot", "portrait", "profile", "team", "ceo", "founder", "employee", "customer", "user", "client", "member", "staff", "my", "our", "your", "project",
    "release", "prototype", "template", "flow", "platform", "saas", "portal",
];

/// Kinds of file that aren't what a photo request means, unless asked for.
const OFF_KIND: &[&str] = &["map", "flag", "coat of arms", "logo", "diagram", "plan", "drawing", "engraving", "stamp", "coin", "poster", "icon", "chart", "seal", "svg", "illustration", "lithograph", "postcard"];

fn fold(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            'á' | 'à' | 'â' | 'ä' | 'ã' | 'å' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'í' | 'ì' | 'î' | 'ï' => 'i',
            'ó' | 'ò' | 'ô' | 'ö' | 'õ' => 'o',
            'ú' | 'ù' | 'û' | 'ü' => 'u',
            'ç' => 'c',
            'ñ' => 'n',
            c => c,
        })
        .collect::<String>()
        .to_lowercase()
}

fn words(s: &str) -> Vec<String> {
    fold(s).split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(str::to_string).collect()
}

/// The request as a search: without "Step 3:", "Photo of" and the like.
pub fn query(alt: &str) -> String {
    let mut q = alt.trim().to_string();
    // "Step 3: Fold in the chips" → "Fold in the chips".
    if let Some((head, rest)) = q.split_once(':') {
        if head.split_whitespace().count() <= 3 && head.chars().any(|c| c.is_ascii_digit()) {
            q = rest.trim().to_string();
        }
    }
    for p in ["a photo of ", "photo of ", "an image of ", "image of ", "a picture of ", "picture of ", "close-up of ", "closeup of "] {
        if q.to_lowercase().starts_with(p) {
            q = q[p.len()..].to_string();
        }
    }
    q.trim_matches(|c: char| c.is_whitespace() || c == '.' || c == '"').to_string()
}

/// Why a request gets no photo without searching, if it doesn't.
pub fn refuse(q: &str) -> Option<&'static str> {
    let w = words(q);
    if w.is_empty() || q.chars().count() < 3 {
        return Some("empty");
    }
    let joined = format!(" {} ", w.join(" "));
    if NOT_PHOTOS.iter().any(|n| joined.contains(&format!(" {n} "))) {
        return Some("the answer's own thing");
    }
    // "Release 2", "Customer 9", "Room B": a numbered stand-in (not "Pixel 9").
    const STAND_INS: &[&str] = &["item", "product", "image", "photo", "picture", "step", "option", "plan", "room", "unit", "slide", "figure", "example", "sample", "player", "order", "task", "ticket", "invoice", "version", "listing", "property", "house", "home", "card", "post", "article", "video"];
    if w.len() == 2 && STAND_INS.contains(&w[0].as_str()) && q.split_whitespace().last().is_some_and(|l| l.len() <= 2) {
        return Some("a numbered stand-in");
    }
    // "Zendaya as Chani": a cast list.
    if joined.contains(" as ") && q.split(" as ").next().is_some_and(|n| n.split_whitespace().all(|x| x.chars().next().is_some_and(char::is_uppercase))) {
        return Some("a person");
    }
    None
}

/// Whether to ask Wikidata if it names a person: two to four words, each
/// capitalised ("Emily Chen", "Belém Tower"; not "Living room").
pub fn could_be_a_name(q: &str) -> bool {
    let ws: Vec<&str> = q.split_whitespace().collect();
    (2..=4).contains(&ws.len()) && ws.iter().all(|w| w.chars().next().is_some_and(char::is_uppercase) && w.chars().all(|c| c.is_alphabetic() || c == '-' || c == '\'' || c == '.'))
}

/// How well a photo answers the request (higher is better; under 0.5 is no).
///
/// Mostly: how much of the request its title and description cover, names
/// counting double ("Belém" matters more than "on the Tagus"). Then how much
/// of its title is the request: "Chicken Parmesan" beats "Chicken parmesan
/// mise en place". Paintings, maps and old photographs lose unless asked for;
/// small or oddly shaped files don't count.
pub fn score(q: &str, p: &Photo) -> f64 {
    if p.width < 640 || p.height < 400 {
        return 0.0;
    }
    let content = |w: &String| w.len() >= 3 && !STOP.contains(&w.as_str());
    // A name: capitalised, and not just the first word of a sentence.
    let qw: Vec<(String, f64)> = q
        .split_whitespace()
        .enumerate()
        .flat_map(|(k, raw)| {
            let name = k > 0 && raw.chars().next().is_some_and(char::is_uppercase);
            words(raw).into_iter().map(move |w| (w, if name { 2.0 } else { 1.0 }))
        })
        .filter(|(w, _)| content(w))
        .collect();
    if qw.is_empty() {
        return 0.0;
    }
    let title = format!(" {} ", words(&p.title).join(" "));
    let all = format!("{title}{} ", words(&p.text).join(" "));
    // A word matches whole, or as a stem ("cookies" finds "cookie").
    let hit = |hay: &str, w: &str| {
        let stem: String = w.chars().take(w.chars().count().saturating_sub(1)).collect();
        hay.contains(&format!(" {w} ")) || (w.chars().count() > 4 && hay.contains(&format!(" {stem}")))
    };
    let total: f64 = qw.iter().map(|(_, k)| k).sum();
    let recall = qw.iter().filter(|(w, _)| hit(&all, w)).map(|(_, k)| k).sum::<f64>() / total;
    let tw: Vec<String> = words(&p.title).into_iter().filter(|w| content(w) && !w.chars().all(|c| c.is_ascii_digit())).collect();
    let ql = format!(" {} ", words(q).join(" "));
    let precision = if tw.is_empty() { 0.0 } else { tw.iter().filter(|w| hit(&ql, w)).count() as f64 / tw.len() as f64 };
    let mut s = recall + 0.4 * precision;
    let aspect = p.width as f64 / p.height.max(1) as f64;
    if !(0.6..=2.2).contains(&aspect) {
        s -= 0.4;
    }
    if OFF_KIND.iter().any(|k| (title.contains(&format!(" {k} ")) || all.contains(&format!(" {k}s ")) || all.contains(&format!(" {k}s of ")) || all.contains(&format!(" in {k} "))) && !ql.contains(&format!(" {k} "))) {
        s -= 0.6;
    }
    // A diagram translated for another language ("Photosynthesis ko").
    const LANGS: &[&str] = &["ar", "bg", "ca", "cs", "da", "de", "el", "es", "et", "eu", "fa", "fi", "fr", "gl", "he", "hi", "hu", "id", "it", "ja", "ko", "lt", "lv", "nl", "no", "pl", "pt", "ro", "ru", "sk", "sl", "sr", "sv", "ta", "th", "tr", "uk", "vi", "zh"];
    if words(&p.title).last().is_some_and(|l| LANGS.contains(&l.as_str())) {
        s -= 0.6;
    }
    // Old photographs of a place read as wrong in a plan for today.
    if title.split_whitespace().any(|t| t.len() == 4 && t.parse::<u32>().is_ok_and(|y| (1800..1960).contains(&y))) && !ql.split_whitespace().any(|t| t.len() == 4 && t.starts_with('1')) {
        s -= 0.3;
    }
    if p.width >= 1200 {
        s += 0.03;
    }
    s - p.rank as f64 * 0.01
}

/// The best photo among the candidates, if one is good enough.
pub fn best(q: &str, mut found: Vec<Photo>) -> Option<(f64, Photo)> {
    found.retain(|p| !(p.creator == "Unknown author" && p.license.starts_with("CC BY")));
    let mut scored: Vec<(f64, Photo)> = found.into_iter().map(|p| (score(q, &p), p)).collect();
    scored.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
    if std::env::var("HMEDIA_DEBUG").is_ok() {
        for (s, p) in scored.iter().take(8) {
            eprintln!("  {s:.2}  {} | {} | {}x{}", p.source, p.title.chars().take(70).collect::<String>(), p.width, p.height);
        }
    }
    scored.into_iter().find(|(s, _)| *s >= 0.5)
}

/// Searches Commons with the whole request and with its subject (its first
/// words), scores everything found together, and asks Openverse (Flickr's
/// open photos, good for dishes and everyday things) only when Commons has
/// nothing convincing: it allows few searches.
pub async fn find(http: &reqwest::Client, alt: &str) -> Result<Option<Photo>, String> {
    let q = query(alt);
    if refuse(&q).is_some() {
        return Ok(None);
    }
    if could_be_a_name(&q) && search::is_person(http, &q).await.unwrap_or(true) {
        return Ok(None);
    }
    let drawings = words(&q).iter().any(|w| w == "diagram" || w == "illustration");
    let ws: Vec<&str> = q.split_whitespace().collect();
    let mut errs = Vec::new();
    let mut all = Vec::new();
    let subject = (ws.len() > 3).then(|| ws[..2].join(" "));
    let (a, b) = futures::join!(search::commons(http, &q, drawings), async {
        match &subject {
            Some(s) => Some(search::commons(http, s, drawings).await),
            None => None,
        }
    });
    for r in [Some(a), b].into_iter().flatten() {
        match r {
            Ok(v) => all.extend(v),
            Err(e) => errs.push(e),
        }
    }
    all.sort_by(|x, y| x.url.cmp(&y.url));
    all.dedup_by(|x, y| x.url == y.url);
    let commons = best(&q, all.clone());
    if let Some((s, p)) = &commons {
        if *s >= 0.8 {
            return Ok(Some(p.clone()));
        }
    }
    match search::openverse(http, &q).await {
        Ok(v) => all.extend(v),
        Err(e) => errs.push(e),
    }
    match best(&q, all) {
        Some((_, p)) => Ok(Some(p)),
        None if !errs.is_empty() && errs.len() >= 2 => Err(errs.join("; ")),
        None => Ok(None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn photo(text: &str, w: u32, h: u32) -> Photo {
        Photo { url: "u".into(), width: w, height: h, title: text.into(), text: String::new(), creator: "A".into(), license: "CC BY 2.0".into(), license_url: "l".into(), page: "p".into(), source: "Flickr".into(), rank: 0 }
    }

    #[test]
    fn requests_that_get_no_photo() {
        for alt in ["Customer 9", "Release B", "Project 1 – FinTech Dashboard", "Dashboard redesign for fintech platform", "Zendaya as Chani", "Our team", "Mobile app for habit tracking", "Logo"] {
            assert!(refuse(&query(alt)).is_some(), "{alt}");
        }
        for alt in ["Belém Tower on the Tagus", "Pastel de nata", "Chicken parmesan", "Step 2: Add eggs and vanilla", "Red panda"] {
            assert!(refuse(&query(alt)).is_none(), "{alt}");
        }
        assert_eq!(query("Step 2: Add eggs and vanilla"), "Add eggs and vanilla");
        assert!(could_be_a_name("Emily Chen") && could_be_a_name("Belém Tower") && !could_be_a_name("Living room"));
    }

    #[test]
    fn a_photo_has_to_match() {
        assert!(score("Belém Tower", &photo("Torre de Belém Lisboa Belém Tower", 1280, 900)) >= 0.5);
        assert!(score("Chicken parmesan", &photo("Mmm... Chicken Parmesan dinner", 1024, 678)) >= 0.5);
        assert!(score("Chicken parmesan", &photo("Sunset over the bay", 1024, 678)) < 0.5);
        // Too small, too thin, or a map when a photo was asked for.
        assert_eq!(score("Belém Tower", &photo("Belém Tower", 320, 200)), 0.0);
        assert!(score("Belém Tower", &photo("Belém Tower map", 1280, 900)) < score("Belém Tower", &photo("Belém Tower", 1280, 900)));
    }
}
