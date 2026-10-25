//! Which photo, if any, an image request gets. The alt text is the request
//! ("Belém Tower on the Tagus"). Some requests get none on purpose: people
//! (the wrong face, or a private person's, does harm) and the answer's own
//! made-up things (a portfolio's "FinTech dashboard", a listing's "Kitchen"
//! would be someone else's). A wrong photo is worse than the description in
//! a tile, so a candidate has to match the request well enough or nothing
//! is shown.

use crate::search::{self, AppPhotos, Net, Photo};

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

/// Words that say a photo is of people.
const PEOPLE: &[&str] = &["person", "people", "man", "woman", "men", "women", "portrait", "portraits", "selfie", "face", "faces", "boy", "girl", "child", "children", "family", "friends", "tourist", "tourists", "human", "smile", "smiling", "couple", "bride", "groom", "posing", "me", "myself", "headshot"];

/// Kinds of file that aren't what a photo request means, unless asked for.
const OFF_KIND: &[&str] = &["map", "flag", "coat of arms", "logo", "diagram", "plan", "drawing", "engraving", "stamp", "coin", "poster", "icon", "chart", "seal", "svg", "illustration", "lithograph", "postcard"];

/// A product that shares a thing's name: "Mars" the chocolate bar, not the planet.
const PRODUCT: &[&str] = &["chocolate", "candy", "confectionery", "snack", "wrapper", "packaging", "brand", "trademark", "advertisement", "bar"];

/// Pictures that set two things side by side or compare them ("Ten years
/// apart: Earth seen from space", "Neptune and Earth at the same scale").
const COMPARED: &[&str] = &["comparison", "compared", "versus", "vs", "side by side", "same scale", "apart", "before and after", "collage", "montage", "two views"];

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

/// Whether to ask Wikidata if it names a person: one to four words, each
/// capitalised ("Zendaya", "Emily Chen", "Belém Tower"; not "Living room").
pub fn could_be_a_name(q: &str) -> bool {
    let ws: Vec<&str> = q.split_whitespace().collect();
    (1..=4).contains(&ws.len()) && ws.iter().all(|w| w.chars().next().is_some_and(char::is_uppercase) && w.chars().all(|c| c.is_alphabetic() || c == '-' || c == '\'' || c == '.'))
}

/// How well a photo answers the request (higher is better; under PASS is no).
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
    let (subject, rest) = subject(q);
    if subject.is_empty() && rest.is_empty() {
        return 0.0;
    }
    let title = format!(" {} ", words(&p.title).join(" "));
    let all = format!("{title}{} ", words(&p.text).join(" "));
    // A word matches whole, or as a stem ("cookies" finds "cookie").
    let hit = |hay: &str, w: &str| {
        let stem: String = w.chars().take(w.chars().count().saturating_sub(1)).collect();
        hay.contains(&format!(" {w} ")) || (w.chars().count() > 4 && hay.contains(&format!(" {stem}")))
    };
    // The subject counts double, the rest of a long description little: "a
    // red panda's face showing distinctive markings" is a red panda first.
    let got = subject.iter().filter(|w| hit(&all, w)).count() as f64 * 2.0 + rest.iter().filter(|w| hit(&all, w)).count() as f64;
    let recall = (got / (subject.len() as f64 * 2.0 + rest.len().min(2) as f64)).min(1.0);
    let tw: Vec<String> = words(&p.title).into_iter().filter(|w| content(w) && !w.chars().all(|c| c.is_ascii_digit())).collect();
    let ql = format!(" {} ", words(q).join(" "));
    let precision = if tw.is_empty() { 0.0 } else { tw.iter().filter(|w| hit(&ql, w)).count() as f64 / tw.len() as f64 };
    let mut s = recall + 0.4 * precision;
    // What it shows is in its title: part of the subject, or failing one some word of
    // the request. A match only in the description or categories is often
    // something else (a pelican "near the red pandas").
    let named = if subject.is_empty() { rest.iter().any(|w| hit(&title, w)) } else { subject.iter().any(|w| hit(&title, w)) };
    if !named {
        s -= 0.6;
    }
    let aspect = p.width as f64 / p.height.max(1) as f64;
    if !(0.6..=2.2).contains(&aspect) {
        s -= 0.4;
    }
    if OFF_KIND.iter().any(|k| (title.contains(&format!(" {k} ")) || all.contains(&format!(" {k}s ")) || all.contains(&format!(" {k}s of ")) || all.contains(&format!(" in {k} "))) && !ql.contains(&format!(" {k} "))) {
        s -= 0.6;
    }
    // People in the picture when the request isn't for them: a tourist posing
    // in front of the temple. Openverse's tags (some from image recognition)
    // and Commons' categories say so.
    if PEOPLE.iter().any(|k| all.contains(&format!(" {k} "))) && !PEOPLE.iter().any(|k| ql.contains(&format!(" {k} "))) {
        s -= 0.8;
    }
    // A product of the same name, or two things compared, unless asked for.
    for list in [PRODUCT, COMPARED] {
        if list.iter().any(|k| all.contains(&format!(" {k} ")) && !ql.contains(&format!(" {k} "))) {
            s -= 0.6;
        }
    }
    // What it was seen from isn't what it shows: "Earth seen from Mars" for Mars.
    if let Some((shows, _)) = title.split_once(" from ") {
        let shown = if subject.is_empty() { rest.iter().any(|w| hit(&format!("{shows} "), w)) } else { subject.iter().any(|w| hit(&format!("{shows} "), w)) };
        if named && !shown {
            s -= 0.6;
        }
    }
    // A phone upload is the weaker of two that match alike ("Planet Venus ...
    // taken by my mobile", the camera's watermark burned in).
    if all.contains(" uploaded with mobile ") {
        s -= 0.1;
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

/// Participles that end a subject ("sitting" in "Red panda sitting on a
/// branch"); a listed word, since living, building, painting and spring end
/// in -ing too.
const DOING: &[&str] = &["sitting", "standing", "climbing", "sleeping", "showing", "overlooking", "winding", "looking", "running", "walking", "flying", "eating", "swimming", "hanging", "lying", "resting", "playing", "reflecting", "reflected", "featuring", "including", "holding", "wearing", "leading", "facing", "covered", "surrounded", "seen", "taken", "served", "topped", "filled", "made", "arranged", "curled", "wrapped", "perched", "lit", "set"];

/// Words that say what kind of picture, not what's in it ("Map showing...",
/// "Close-up of...").
const KINDS: &[&str] = &["map", "diagram", "illustration", "chart", "photo", "photograph", "picture", "image", "view", "close", "closeup", "detail", "aerial", "panorama", "panoramic"];

/// The request's subject (its first three words, up to the first preposition or
/// participle, after any kind-of-picture words: "red panda" in "Close-up of a
/// red panda's face"), and the rest of its words.
pub fn subject(q: &str) -> (Vec<String>, Vec<String>) {
    let ws: Vec<String> = words(q);
    let mut k = 0;
    while k < ws.len() && (KINDS.contains(&ws[k].as_str()) || STOP.contains(&ws[k].as_str()) || DOING.contains(&ws[k].as_str())) {
        k += 1;
    }
    let content = |w: &String| w.len() >= 3 && !STOP.contains(&w.as_str()) && w != "s";
    let mut subject = Vec::new();
    let mut i = k;
    while i < ws.len() && subject.len() < 3 && !STOP.contains(&ws[i].as_str()) && !DOING.contains(&ws[i].as_str()) && ws[i] != "s" {
        if content(&ws[i]) {
            subject.push(ws[i].clone());
        }
        i += 1;
    }
    let rest = ws.iter().enumerate().filter(|(j, w)| (*j < k || *j >= i) && content(w) && !KINDS.contains(&w.as_str())).map(|(_, w)| w.clone()).collect();
    (subject, rest)
}

/// The score a photo needs: most of the request, in its title.
const PASS: f64 = 0.7;

/// The best photo among the candidates, if one is good enough.
pub fn best(q: &str, mut found: Vec<Photo>) -> Option<(f64, Photo)> {
    // CC BY needs an author to credit.
    found.retain(|p| !(p.creator.to_lowercase().starts_with("unknown") && p.license.starts_with("CC BY")));
    let mut scored: Vec<(f64, Photo)> = found.into_iter().map(|p| (score(q, &p), p)).collect();
    scored.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
    if std::env::var("HMEDIA_DEBUG").is_ok() {
        for (s, p) in scored.iter().take(8) {
            eprintln!("  {s:.2}  {} | {} | {}x{}", p.source, p.title.chars().take(70).collect::<String>(), p.width, p.height);
        }
    }
    scored.into_iter().find(|(s, _)| *s >= PASS)
}

/// Searches Commons with the whole request, then with its subject (its first
/// words) when that found nothing convincing, and asks Openverse (Flickr's
/// open photos, good for dishes and everyday things), or the app's own
/// provider when it gave a key, only when Commons has nothing convincing:
/// they allow few searches. `commons` false skips Commons, when it's known
/// to have nothing. A search that couldn't run (a source busy or down) is an
/// error, never "nothing good enough", so it isn't kept as one.
pub async fn find(net: &Net, alt: &str, app: Option<&AppPhotos>, commons: bool) -> Result<Option<Photo>, String> {
    let q = query(alt);
    if refuse(&q).is_some() {
        return Ok(None);
    }
    // Something that reads like a name gets a photo only when it's a known
    // thing: a fictional designer must never get a stranger's face.
    if could_be_a_name(&q) {
        let ok = match search::kind_of(net, &q).await? {
            search::Kind::Thing => true,
            search::Kind::Person => false,
            search::Kind::Unknown => {
                let first = q.split_whitespace().next().unwrap_or("");
                !search::is_given_name(net, first).await?
            }
        };
        if !ok {
            return Ok(None);
        }
    }
    let drawings = words(&q).iter().any(|w| w == "diagram" || w == "illustration");
    let ws: Vec<&str> = q.split_whitespace().collect();
    let mut errs = Vec::new();
    let mut all = Vec::new();
    if commons {
        match search::commons(net, &q, drawings).await {
            Ok(v) => all.extend(v),
            Err(e) => errs.push(e),
        }
        let good = best(&q, all.clone()).is_some_and(|(s, _)| s >= 0.8);
        if !good && ws.len() > 3 {
            match search::commons(net, &ws[..2].join(" "), drawings).await {
                Ok(v) => all.extend(v),
                Err(e) => errs.push(e),
            }
        }
        all.sort_by(|x, y| x.url.cmp(&y.url));
        all.dedup_by(|x, y| x.url == y.url);
        if let Some((s, p)) = best(&q, all.clone()) {
            if s >= 0.8 {
                return Ok(Some(p));
            }
        }
    }
    let more = match app {
        Some(a @ AppPhotos::Pexels { .. }) => search::pexels(net, a, &q).await,
        Some(a @ AppPhotos::Unsplash { .. }) => search::unsplash(net, a, &q).await,
        _ => search::openverse(net, &q, app).await,
    };
    match more {
        Ok(v) => all.extend(v),
        Err(e) => errs.push(e),
    }
    match best(&q, all) {
        Some((_, p)) => Ok(Some(p)),
        None if !errs.is_empty() => Err(errs.join("; ")),
        None => Ok(None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn photo(text: &str, w: u32, h: u32) -> Photo {
        Photo { url: "u".into(), width: w, height: h, title: text.into(), text: String::new(), creator: "A".into(), license: "CC BY 2.0".into(), license_url: "l".into(), page: "p".into(), source: "Flickr".into(), rank: 0, hotlink: false, ping: String::new() }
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
        assert_eq!(subject("Close-up of a red panda's face showing its markings").0, ["red", "panda"]);
        assert_eq!(subject("Map showing red panda range in the Himalayas").0, ["red", "panda", "range"]);
        assert_eq!(subject("Belém Tower on the Tagus").0, ["belem", "tower"]);
        assert_eq!(subject("Sunny living room with large windows").0, ["sunny", "living", "room"]);
        assert!(could_be_a_name("Emily Chen") && could_be_a_name("Belém Tower") && could_be_a_name("Zendaya") && !could_be_a_name("Living room"));
    }

    #[test]
    fn a_photo_has_to_match() {
        assert!(score("Belém Tower", &photo("Torre de Belém Lisboa Belém Tower", 1280, 900)) >= PASS);
        assert!(score("Chicken parmesan", &photo("Mmm... Chicken Parmesan dinner", 1024, 678)) >= PASS);
        assert!(score("Chicken parmesan", &photo("Sunset over the bay", 1024, 678)) < PASS);
        assert!(score("Red panda sitting on a tree branch", &photo("Pelican sitting on a tree branch", 1280, 900)) < PASS);
        let mut posing = photo("Kiyomizu-dera", 1024, 768);
        posing.text = "temple kyoto person man smiling".into();
        assert!(score("Kiyomizu-dera temple", &posing) < PASS, "a tourist in front of it");
        // Too small, too thin, or a map when a photo was asked for.
        assert_eq!(score("Belém Tower", &photo("Belém Tower", 320, 200)), 0.0);
        assert!(score("Belém Tower", &photo("Belém Tower map", 1280, 900)) < score("Belém Tower", &photo("Belém Tower", 1280, 900)));
    }

    /// From real answers about the planets (#247), with the files Commons gave.
    #[test]
    fn a_product_a_comparison_or_the_view_from_it_isnt_the_thing() {
        let file = |title: &str, text: &str| Photo { text: text.into(), ..photo(title, 1600, 1200) };
        let mars = file("Mars - August 30 2021 - Flickr - Kevin M. Gill", "Atmosphere of Mars ; Featured pictures on Wikipedia, English");
        let bar = file("2023 Baton Mars (2)", "Mars bar Mars Bar ; Self-published work");
        assert!(score("Mars", &mars) > score("Mars", &bar), "the planet, not the chocolate bar");
        assert!(score("Mars bar", &bar) >= PASS, "asked for, it's fine");
        let from_mars = file("PIA05547-Spirit Rover-Earth seen from Mars", "Earth as seen from Mars, shortly before daybreak");
        let hubble = file("Mars Hubble", "NASA's Hubble Space Telescope took the picture of Mars");
        assert!(score("The planet Mars seen from space", &from_mars) < score("The planet Mars seen from space", &hubble), "Earth seen from Mars isn't Mars");
        let apart = file("Ten years apart- Earth seen from space (16347777724)", "Two similar views of Earth, taken a decade apart");
        assert!(score("The Earth seen from space", &apart) < PASS, "two photos side by side");
        let same_scale = file("Neptune and Earth (4078509592)", "Neptune and the Earth are shown at the same scale");
        assert!(score("Neptune", &same_scale) < score("Neptune", &file("Neptune Full", "This enhanced-color picture of Neptune was produced from the last whole planet images taken by Voyager 2")));
        let phone = file("Planet Venus", "This is planet Venus.... I have taken this pic by my mobile... Venus (planet) ; Self-published work ; Uploaded with Mobile/Android");
        let desk = file("Planet Venus", "This is planet Venus.... Venus (planet) ; Self-published work");
        assert!(score("The planet Venus", &phone) < score("The planet Venus", &desk), "a phone upload loses a tie");
    }
}
