//! Photos filled in live answers (roadmap Q6): through the API, a recorded
//! answer's `![...](find)` requests come back as our proxy's photos with
//! their credit, streamed or whole, in text and in HTML; a request nothing
//! good enough answers stays as written. The media service's cache holds the
//! searches' results, so nothing here goes to Commons.

mod common;

use common::{events, serve};
use morphscreen_api::replay::{Pace, Recording, Replay};
use morphscreen_api::Api;
use morphscreen_media::{hash, now, pick, Media};
use serde_json::{json, Value};
use std::sync::Arc;

const ORIGIN: &str = "https://api.example.com";
const ANSWER: &str = "## Lisbon\n\nStart by the river.\n\n![Belém Tower on the Tagus](find)\n\nThen lunch in Alfama.\n![A dish nobody photographed](find)\n";

/// The media service, its cache already holding what each search found.
fn media() -> Arc<Media> {
    let cache = std::env::temp_dir().join(format!("ms-photos-api-{}", std::process::id()));
    let found = cache.join("found");
    std::fs::create_dir_all(&found).unwrap();
    let photo = json!({
        "url": "https://upload.wikimedia.org/wikipedia/commons/b/b8/Belem_Tower.jpg", "width": 1200, "height": 800,
        "title": "Belém Tower", "text": "", "creator": "Ann Example", "license": "CC BY-SA 4.0",
        "license_url": "https://creativecommons.org/licenses/by-sa/4.0/", "page": "https://commons.wikimedia.org/wiki/File:Belem_Tower.jpg",
        "source": "Wikimedia Commons", "rank": 0
    });
    for (alt, photo) in [("Belém Tower on the Tagus", photo), ("A dish nobody photographed", Value::Null)] {
        let key = pick::query(alt).to_lowercase();
        std::fs::write(found.join(format!("{}.json", hash(&key))), json!({ "photo": photo, "at": now() }).to_string()).unwrap();
    }
    Arc::new(Media::new(&[9u8; 32], ORIGIN, cache))
}

async fn server() -> String {
    let mut replay = Replay::new(Pace::None);
    replay.add("own/lisbon", Recording { text: ANSWER.into(), ms: 0, tokens: 0, prompt_tokens: 0, truncated: false, packs: Vec::new() });
    let mut api = Api::new(Some(replay));
    api.media_origin = Some(ORIGIN.into());
    api.media = Some(media());
    serve(api).await
}

async fn chat(at: &str, extra: Value) -> String {
    let mut body = json!({ "model": "replay/own/lisbon", "messages": [{ "role": "user", "content": "A day in Lisbon" }] });
    for (k, v) in extra.as_object().unwrap() {
        body[k] = v.clone();
    }
    reqwest::Client::new().post(format!("{at}/v1/chat/completions")).body(body.to_string()).send().await.unwrap().text().await.unwrap()
}

fn filled(text: &str) {
    assert!(text.contains(&format!("![Belém Tower on the Tagus]({ORIGIN}/v1/media/images/")), "{text}");
    assert!(text.contains("\"[Ann Example](https://commons.wikimedia.org/wiki/File:Belem_Tower.jpg), [CC BY-SA 4.0](https://creativecommons.org/licenses/by-sa/4.0/), via Wikimedia Commons\")"), "the credit as its title: {text}");
    assert!(text.contains("![A dish nobody photographed](find)"), "nothing good enough: it stays a request: {text}");
    assert!(text.starts_with("## Lisbon\n\nStart by the river.\n\n") && text.ends_with("Then lunch in Alfama.\n![A dish nobody photographed](find)\n"), "{text}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_streamed_answer_comes_with_its_photos() {
    let at = server().await;
    let sse = chat(&at, json!({ "stream": true })).await;
    let text: String = events(&sse)
        .into_iter()
        .filter_map(|(_, d)| serde_json::from_str::<Value>(&d).ok())
        .filter_map(|v| v["choices"][0]["delta"]["content"].as_str().map(String::from))
        .collect();
    filled(&text);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_whole_answer_and_its_html_come_with_their_photos() {
    let at = server().await;
    let v: Value = serde_json::from_str(&chat(&at, json!({})).await).unwrap();
    filled(v["choices"][0]["message"]["content"].as_str().unwrap());
    let v: Value = serde_json::from_str(&chat(&at, json!({ "morphscreen": { "output": "html" } })).await).unwrap();
    let html = v["choices"][0]["message"]["content"].as_str().unwrap();
    assert!(html.contains(&format!("<img src=\"{ORIGIN}/v1/media/images/")), "{html}");
    assert!(html.contains("Ann Example"), "the credit under it: {html}");
}

#[tokio::test(flavor = "multi_thread")]
async fn without_the_media_service_an_answer_goes_as_written() {
    let mut replay = Replay::new(Pace::None);
    replay.add("own/lisbon", Recording { text: ANSWER.into(), ms: 0, tokens: 0, prompt_tokens: 0, truncated: false, packs: Vec::new() });
    let at = serve(Api::new(Some(replay))).await;
    let v: Value = serde_json::from_str(&chat(&at, json!({})).await).unwrap();
    assert_eq!(v["choices"][0]["message"]["content"], ANSWER);
}

const SHOP: &str = "## Mugs\n\n![The blue one](img:3) and ![The green one](img:g-1)\n![A mug we don't have](img:9)\n";

async fn shop() -> String {
    let mut replay = Replay::new(Pace::None);
    replay.add("own/shop", Recording { text: SHOP.into(), ms: 0, tokens: 0, prompt_tokens: 0, truncated: false, packs: Vec::new() });
    // No media service: the app's own pictures need none.
    serve(Api::new(Some(replay))).await
}

fn images() -> Value {
    json!([
        { "id": "3", "url": "https://cdn.shop.example/mugs/blue.jpg?sig=a(b)", "alt": "Blue mug", "credit": "Photo: [Shop](https://shop.example)" },
        { "id": "g-1", "url": "https://img.other.example/green.jpg" }
    ])
}

async fn shop_chat(at: &str, extra: Value) -> reqwest::Response {
    let mut body = json!({ "model": "replay/own/shop", "messages": [{ "role": "user", "content": "Mugs" }] });
    for (k, v) in extra.as_object().unwrap() {
        body[k] = v.clone();
    }
    reqwest::Client::new().post(format!("{at}/v1/chat/completions")).body(body.to_string()).send().await.unwrap()
}

fn shown(text: &str) {
    assert!(text.contains("![The blue one](https://cdn.shop.example/mugs/blue.jpg?sig=a%28b%29 \"Photo: [Shop](https://shop.example)\")"), "its URL and credit: {text}");
    assert!(text.contains(" and ![The green one](https://img.other.example/green.jpg)\n"), "no credit given, none written: {text}");
    assert!(text.contains("![A mug we don't have](find)"), "an unknown id shows its description: {text}");
}

#[tokio::test(flavor = "multi_thread")]
async fn the_apps_own_pictures_are_shown_by_id() {
    let at = shop().await;
    let opts = json!({ "morphscreen": { "images": images() } });
    let v: Value = shop_chat(&at, opts.clone()).await.json().await.unwrap();
    shown(v["choices"][0]["message"]["content"].as_str().unwrap());
    let mut streamed = opts.clone();
    streamed["stream"] = json!(true);
    let sse = shop_chat(&at, streamed).await.text().await.unwrap();
    let text: String = events(&sse).into_iter().filter_map(|(_, d)| serde_json::from_str::<Value>(&d).ok()).filter_map(|v| v["choices"][0]["delta"]["content"].as_str().map(String::from)).collect();
    shown(&text);
    // In HTML the pictures' hosts are allowed with them.
    let v: Value = shop_chat(&at, json!({ "morphscreen": { "images": images(), "output": "html" } })).await.json().await.unwrap();
    let html = v["choices"][0]["message"]["content"].as_str().unwrap();
    assert!(html.contains("<img src=\"https://cdn.shop.example/mugs/blue.jpg?sig=a%28b%29\"") && html.contains("<img src=\"https://img.other.example/green.jpg\""), "{html}");
}

#[tokio::test(flavor = "multi_thread")]
async fn photos_false_leaves_photo_requests_as_written() {
    let mut replay = Replay::new(Pace::None);
    replay.add("own/lisbon", Recording { text: ANSWER.into(), ms: 0, tokens: 0, prompt_tokens: 0, truncated: false, packs: Vec::new() });
    let mut api = Api::new(Some(replay));
    api.media_origin = Some(ORIGIN.into());
    api.media = Some(media());
    let at = serve(api).await;
    let v: Value = serde_json::from_str(&chat(&at, json!({ "morphscreen": { "photos": false } })).await).unwrap();
    assert_eq!(v["choices"][0]["message"]["content"], ANSWER, "the cache has its photo, but no search was asked for");
}

#[tokio::test(flavor = "multi_thread")]
async fn bad_images_and_photo_keys_are_refused_with_where() {
    let at = shop().await;
    for (opts, want) in [
        (json!({ "images": [{ "id": "a b", "url": "https://x.example/a.jpg" }] }), "morphscreen.images[0].id"),
        (json!({ "images": [{ "id": "1", "url": "javascript:alert(1)" }] }), "morphscreen.images[0].url"),
        (json!({ "images": [{ "id": "1", "url": "https://x.example/a.jpg" }, { "id": "1", "url": "https://x.example/b.jpg" }] }), "given twice"),
        (json!({ "photos": { "flickr": "key" } }), "morphscreen.photos"),
        (json!({ "photos": { "unsplash": { "key": "k" } } }), "morphscreen.photos"),
        (json!({ "photos": { "pexels": "k", "unsplash": { "key": "k", "app": "a" } } }), "morphscreen.photos"),
    ] {
        let r = shop_chat(&at, json!({ "morphscreen": opts })).await;
        assert_eq!(r.status().as_u16(), 400);
        let v: Value = r.json().await.unwrap();
        assert!(v["error"]["message"].as_str().unwrap().contains(want), "{v}");
    }
}
