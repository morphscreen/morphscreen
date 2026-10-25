//! Pictures filled in a live answer (roadmap Q6, Q14). The app's own
//! pictures (the `images` option) are asked for by id, `![alt](img:3)`, and
//! filled at once. With the app's own photo key (`photos`), the model may ask
//! for a photo by describing it, `![Belém Tower](find)`, and it's searched on
//! that key (rust/media). As an answer streams, its text goes on to the app as
//! it comes, except from a photo request's `![` to the end of its line: each
//! request's search starts the moment its `)` arrives, and when the line ends
//! it goes on with the photos found by then, the provider's own address and
//! the credit in place of `find`. A search that takes longer than the wait
//! leaves its request as written (the SDKs show its description) and runs on,
//! so the next answer that asks gets it from what was kept. Code, in a fence
//! or inline, is never touched.

use crate::options::Options;
use crate::source::{Piece, Source};
use futures::future::BoxFuture;
use morphscreen_core::images::ImagePolicy;
use morphscreen_core::inline::image_at;
use morphscreen_media::rewrite::{address_at, asks, fill_with, Ask, Found, Images};
use morphscreen_media::search::{AppPhotos, Photo};
use morphscreen_media::Media;
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;
use tokio::task::JoinHandle;
use tokio::time::Instant;

/// How long a line waits for its photos (MORPHSCREEN_PHOTO_WAIT, in seconds).
pub const WAIT: Duration = Duration::from_secs(3);

type Search = Arc<dyn Fn(String) -> BoxFuture<'static, Result<Option<Photo>, String>> + Send + Sync>;

/// Where an answer's pieces come from: the model's [`Source`], or a test's list.
pub trait Pieces {
    fn next(&mut self) -> impl std::future::Future<Output = Piece> + Send;
}

impl Pieces for Source {
    fn next(&mut self) -> impl std::future::Future<Output = Piece> + Send {
        Source::next(self)
    }
}

pub struct Photos {
    /// The photo search, when the app gave its own photo key.
    media: Option<Arc<Media>>,
    hosts: Vec<String>,
    images: Arc<Images>,
    app: Option<AppPhotos>,
    wait: Duration,
    search: Search,
    /// Text that can go on now.
    ready: String,
    /// The current line as far as it has gone on, for what a request needs
    /// to know about the text before it (inline code, a fence).
    line: String,
    /// Text that waits: from a request's `![` on.
    held: String,
    fenced: bool,
    searching: HashMap<String, JoinHandle<Result<Option<Photo>, String>>>,
    found: Found,
    /// The source's end, kept until what's held has gone on.
    after: Option<Piece>,
    /// Reasoning read while a line waited, passed on next.
    reasoning: String,
    pub asked: usize,
    pub filled: usize,
}

impl Photos {
    /// Filling for a call with these options: the app's own pictures, and
    /// with its own photo key the photos its model asks for, searched there.
    pub fn new(media: Option<Arc<Media>>, opts: &Options, wait: Duration) -> Photos {
        let media = media.filter(|_| opts.photos.is_some());
        let (m, app) = (media.clone(), opts.photos.clone());
        let search: Search = Arc::new(move |alt: String| {
            let (m, app) = (m.clone(), app.clone());
            Box::pin(async move {
                match (m, app) {
                    (Some(m), Some(app)) => m.find(&alt, &app).await,
                    _ => Ok(None),
                }
            })
        });
        let mut p = Photos::with_search(media, &opts.hosts(), wait, search);
        p.images = opts.images.clone();
        p.app = opts.photos.clone();
        p
    }

    fn with_search(media: Option<Arc<Media>>, hosts: &[String], wait: Duration, search: Search) -> Photos {
        Photos {
            media,
            hosts: hosts.to_vec(),
            images: Arc::new(Images::new()),
            app: None,
            wait,
            search,
            ready: String::new(),
            line: String::new(),
            held: String::new(),
            fenced: false,
            searching: HashMap::new(),
            found: Found::new(),
            after: None,
            reasoning: String::new(),
            asked: 0,
            filled: 0,
        }
    }

    /// The source's next piece, its text with photos filled.
    pub async fn next(&mut self, source: &mut impl Pieces) -> Piece {
        loop {
            if !self.ready.is_empty() {
                return Piece::Text(std::mem::take(&mut self.ready));
            }
            if !self.reasoning.is_empty() {
                return Piece::Reasoning(std::mem::take(&mut self.reasoning));
            }
            if self.held.contains('\n') {
                self.fill_line(source).await;
                continue;
            }
            match self.after.take() {
                // The last line has no newline to wait for.
                Some(end @ Piece::End { .. }) if !self.held.is_empty() => {
                    self.after = Some(end);
                    self.held.push('\n');
                    self.fill_line(source).await;
                    self.ready.pop();
                }
                Some(piece) => return piece,
                None => {
                    let piece = source.next().await;
                    self.read(piece);
                }
            }
        }
    }

    /// A piece from the source: text joins what's held, the end waits for it.
    fn read(&mut self, piece: Piece) {
        match piece {
            Piece::Text(t) => self.push(&t),
            Piece::Reasoning(t) => self.reasoning.push_str(&t),
            end @ Piece::End { .. } => self.after = Some(end),
            failed @ Piece::Failed { .. } => {
                // Broken off: what's held goes as it is.
                let held = std::mem::take(&mut self.held);
                self.ready.push_str(&held);
                self.after = Some(failed);
            }
        }
    }

    fn push(&mut self, t: &str) {
        self.held.push_str(t);
        self.split();
        self.start_searches();
    }

    fn loads(&self) -> ImagePolicy {
        ImagePolicy::new(None, &self.hosts.iter().map(String::as_str).collect::<Vec<_>>())
    }

    /// The requests in `text`: the app's pictures by id, and photo requests when searching.
    fn asks(&self, text: &str) -> Vec<(usize, usize, Ask)> {
        asks(text, &self.loads(), self.media.is_some())
    }

    /// The photo requests' alt texts in `text`.
    fn finds(&self, text: &str) -> Vec<String> {
        self.asks(text).into_iter().filter_map(|(_, _, a)| if let Ask::Find(alt) = a { Some(alt) } else { None }).collect()
    }

    /// Lets everything before the first possible request go on.
    fn split(&mut self) {
        loop {
            let nl = self.held.find('\n');
            let end = nl.map_or(self.held.len(), |p| p + 1);
            let line = format!("{}{}", self.line, &self.held[..end]);
            let t = line.trim_start();
            let fence = t.starts_with("```") || t.starts_with("~~~");
            // A line that may yet open or close a fence waits until it can be told.
            if nl.is_none() && !t.is_empty() && ("```".starts_with(t.trim_end()) || "~~~".starts_with(t.trim_end())) {
                return;
            }
            let go = if self.fenced || fence {
                end
            } else {
                match self.request_at(&line, nl.is_some()) {
                    Some(at) => at.saturating_sub(self.line.len()),
                    // A `!` at the end may be the start of one.
                    None if nl.is_none() && line.ends_with('!') => end - 1,
                    None => end,
                }
            };
            let part: String = self.held.drain(..go).collect();
            self.ready.push_str(&part);
            if go < end {
                self.line.push_str(&part);
                return;
            }
            if nl.is_none() {
                self.line.push_str(&part);
                return;
            }
            if fence {
                self.fenced = !self.fenced;
            }
            self.line.clear();
        }
    }

    /// Where in `line` the first photo request starts, or what may still
    /// become one while the line isn't over; with the app's own pictures, an
    /// attribute that may be one of them (`image="img:3"`) too.
    fn request_at(&self, line: &str, complete: bool) -> Option<usize> {
        let image = self.image_at(line, complete);
        let address = if self.images.is_empty() { None } else { address_at(line, complete) };
        image.into_iter().chain(address).min()
    }

    fn image_at(&self, line: &str, complete: bool) -> Option<usize> {
        let mut i = 0;
        while let Some(p) = line[i..].find("![") {
            let s = i + p;
            if line[..s].matches('`').count() % 2 == 1 {
                i = s + 2;
                continue;
            }
            match image_at(line, s) {
                Some((_, _, _, e)) => {
                    if !self.asks(&line[s..e]).is_empty() {
                        return Some(s);
                    }
                    i = e;
                }
                None if !complete => return Some(s),
                None => i = s + 2,
            }
        }
        None
    }

    /// A search for each complete request held, once each.
    fn start_searches(&mut self) {
        let text = format!("{}{}", self.line, self.held);
        for alt in self.finds(&text) {
            if self.found.contains_key(&alt) || self.searching.contains_key(&alt) {
                continue;
            }
            let search = self.search.clone();
            let a = alt.clone();
            self.searching.insert(alt, tokio::spawn(async move { search(a).await }));
        }
    }

    /// The first held line, with its photos filled as far as the wait
    /// allows. The source is read on meanwhile, so the searches for photos
    /// further down start now, not when this line has gone.
    async fn fill_line(&mut self, source: &mut impl Pieces) {
        self.start_searches();
        let nl = self.held.find('\n').expect("a held line");
        let line = format!("{}{}", self.line, &self.held[..=nl]);
        let alts = self.finds(&line);
        let deadline = Instant::now() + self.wait;
        loop {
            let done = alts.iter().all(|a| self.searching.get(a).is_none_or(|s| s.is_finished()));
            // A source that broke off has let the line go already.
            if done || Instant::now() >= deadline || !self.held.contains('\n') {
                break;
            }
            let step = Duration::from_millis(25).min(deadline - Instant::now());
            if self.after.is_some() {
                tokio::time::sleep(step).await;
            } else if let Ok(piece) = tokio::time::timeout(step, source.next()).await {
                self.read(piece);
            }
        }
        for alt in &alts {
            // One still running is left to finish: it fills the cache for next time.
            if self.searching.get(alt).is_some_and(|s| s.is_finished()) {
                let r = self.searching.remove(alt).unwrap().await;
                self.found.insert(alt.clone(), r.unwrap_or_else(|e| Err(format!("photo search: {e}"))));
            }
        }
        // Read on meanwhile, the source may have broken off and let the held text go.
        let Some(nl) = self.held.find('\n') else { return };
        let part: String = self.held.drain(..=nl).collect();
        let line = format!("{}{}", self.line, part);
        let (filled, report) = fill_with(&line, &self.loads(), self.media.is_some(), &self.found, &self.images);
        self.asked += report.asked;
        self.filled += report.found;
        // Unsplash counts each use at its download link, as its terms ask.
        if let (Some(m), Some(app)) = (&self.media, &self.app) {
            for url in report.pings {
                let (m, app) = (m.clone(), app.clone());
                tokio::spawn(async move { morphscreen_media::search::ping(&m.net, &app, &url).await });
            }
        }
        self.ready.push_str(&filled[self.line.len()..]);
        self.line.clear();
        self.split();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;

    impl Pieces for VecDeque<Piece> {
        fn next(&mut self) -> impl std::future::Future<Output = Piece> + Send {
            let p = self.pop_front().unwrap_or(Piece::End { truncated: false });
            async move { p }
        }
    }

    fn photo(name: &str) -> Photo {
        serde_json::from_value(serde_json::json!({
            "url": format!("https://upload.wikimedia.org/{name}.jpg"), "width": 800, "height": 600, "title": name, "text": "", "rank": 0,
            "page": format!("https://commons.wikimedia.org/wiki/File:{name}.jpg"), "creator": "Ann",
            "license": "CC BY 4.0", "license_url": "https://creativecommons.org/licenses/by/4.0/", "source": "Wikimedia Commons"
        }))
        .unwrap()
    }

    /// Photos whose searches answer after `delay`: a photo for any request but "Nothing".
    fn photos(delay: Duration, wait: Duration) -> Photos {
        let media = Some(Arc::new(Media::new(std::env::temp_dir().join("ms-photos-test"))));
        let search: Search = Arc::new(move |alt: String| {
            Box::pin(async move {
                tokio::time::sleep(delay).await;
                Ok((alt != "Nothing").then(|| photo(&alt.replace(' ', "_"))))
            })
        });
        Photos::with_search(media, &["cdn.shop.test".to_string()], wait, search)
    }

    /// What the app gets for `chunks`: each piece of text as it went on.
    async fn run(mut p: Photos, chunks: &[&str]) -> (Vec<String>, Photos) {
        let mut source: VecDeque<Piece> = chunks.iter().map(|c| Piece::Text(c.to_string())).collect();
        let mut out = Vec::new();
        loop {
            match p.next(&mut source).await {
                Piece::Text(t) => out.push(t),
                Piece::End { .. } => return (out, p),
                _ => {}
            }
        }
    }

    #[tokio::test]
    async fn text_goes_on_as_it_comes_and_a_photo_line_waits_for_its_photo() {
        let (out, p) = run(photos(Duration::from_millis(5), WAIT), &["# Lisbon\n\nThe ", "old town.\n![Belém", " Tower](find) at dusk\n", "Then lunch.\n"]).await;
        assert_eq!(out[0], "# Lisbon\n\nThe ", "text without a request isn't held");
        assert_eq!(out[1], "old town.\n");
        // The rest, read while the photo line waited, goes on right behind it.
        let rest = out[2..].concat();
        assert!(rest.starts_with("![Belém Tower](https://upload.wikimedia.org/Belém_Tower.jpg \"") && rest.ends_with(" at dusk\nThen lunch.\n"), "{rest:?}");
        assert!(rest.contains("\"[Ann](https://commons.wikimedia.org/wiki/File:Belém_Tower.jpg), [CC BY 4.0]"), "the credit as its title: {rest:?}");
        assert_eq!((p.asked, p.filled), (1, 1));
    }

    #[tokio::test]
    async fn a_search_past_the_wait_leaves_the_request_and_fills_the_next() {
        let (out, p) = run(photos(Duration::from_millis(300), Duration::from_millis(20)), &["![Tram 28](find)\n", "![Tram 28](find)\n"]).await;
        let all = out.concat();
        assert!(all.starts_with("![Tram 28](find)\n"), "the first waits 20 ms, not 300: {all:?}");
        // The search ran on: the second line's wait finds it done, or still waiting.
        assert_eq!(p.asked, 2);
        assert!(p.searching.len() + p.found.len() == 1, "one search for both");
    }

    #[tokio::test(start_paused = true)]
    async fn a_later_photo_is_searched_for_while_an_earlier_line_waits() {
        // Each search takes 300 ms: one after the other would be 600.
        let t0 = Instant::now();
        let (out, p) = run(photos(Duration::from_millis(300), Duration::from_millis(400)), &["![Belém Tower](find)\n", "Between.\n", "![Alfama](find)\n"]).await;
        assert!(t0.elapsed() < Duration::from_millis(350), "{:?}", t0.elapsed());
        assert_eq!((p.asked, p.filled), (2, 2), "{out:?}");
    }

    #[tokio::test]
    async fn code_an_allowed_host_and_nothing_found_stay_as_written() {
        let text = "```md\n![Tower](find)\n```\nUse `![x](find)` to ask.\n![Shop](https://cdn.shop.test/a.jpg)\n![Nothing](find)\n";
        let (out, p) = run(photos(Duration::from_millis(1), WAIT), &[text]).await;
        assert_eq!(out.concat(), text);
        assert_eq!((p.asked, p.filled), (1, 0), "only the request outside code, and nothing good enough for it");
    }

    #[tokio::test]
    async fn any_chunking_gives_the_same_answer() {
        let text = "Intro with an ! mark.\n\n![Belém Tower](find) and ![Alfama](find)\n| ![Tram](find) | yes |\n```\n![x](find)\n```\nThe end";
        let (whole, _) = run(photos(Duration::from_millis(1), WAIT), &[text]).await;
        let whole = whole.concat();
        assert!(!whole.contains("](find) and") && whole.ends_with("```\n![x](find)\n```\nThe end"), "{whole}");
        for n in [1, 2, 3, 7] {
            let chars: Vec<char> = text.chars().collect();
            let chunks: Vec<String> = chars.chunks(n).map(|c| c.iter().collect()).collect();
            let refs: Vec<&str> = chunks.iter().map(String::as_str).collect();
            let (out, _) = run(photos(Duration::from_millis(1), WAIT), &refs).await;
            assert_eq!(out.concat(), whole, "in chunks of {n}");
        }
    }

    /// The app's pictures as attributes: never sent half-written, whatever the chunking.
    #[tokio::test]
    async fn an_attributes_picture_is_filled_in_any_chunking() {
        let images: Images = [("1".to_string(), morphscreen_media::rewrite::AppImage { url: "https://cdn.shop.test/1.jpg".into(), credit: String::new() })].into_iter().collect();
        let shop = || {
            let mut p = photos(Duration::from_millis(1), WAIT);
            p.images = Arc::new(images.clone());
            p
        };
        let text = "<Product name=\"Pegasus\" image=\"img:1\" badge=\"new\">\nLight and \"quick\".\n</Product>\n<Avatar name=\"Ann\" src=\"img:9\" />";
        let want = text.replace("img:1", "https://cdn.shop.test/1.jpg");
        for n in [1, 2, 3, 5, 100] {
            let chars: Vec<char> = text.chars().collect();
            let chunks: Vec<String> = chars.chunks(n).map(|c| c.iter().collect()).collect();
            let refs: Vec<&str> = chunks.iter().map(String::as_str).collect();
            let (out, _) = run(shop(), &refs).await;
            assert_eq!(out.concat(), want, "in chunks of {n}");
            assert!(!out.iter().any(|piece| piece.contains("\"img:1") || piece.ends_with("\"im")), "the id itself never goes out: {out:?}");
        }
    }
}
