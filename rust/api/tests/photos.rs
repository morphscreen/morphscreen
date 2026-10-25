//! Photos filled in live answers (roadmap Q6, Q14): with the app's own photo
//! key, a recorded answer's `![...](find)` requests come back as the photos
//! its provider had, at the provider's own address with their credit,
//! streamed or whole, in text and in HTML; a request nothing good enough
//! answers stays as written, and without the app's key nothing is searched.
//! What the searches found is kept, so nothing here goes out.

mod common;

use common::{events, serve};
use morphscreen_api::replay::{Pace, Recording, Replay};
use morphscreen_api::Api;
use morphscreen_media::search::AppPhotos;
use morphscreen_media::{now, Media};
use serde_json::{json, Value};
use std::sync::Arc;

const ANSWER: &str = "## Lisbon\n\nStart by the river.\n\n![Belém Tower on the Tagus](find)\n\nThen lunch in Alfama.\n![A dish nobody photographed](find)\n";
const PEXELS: &str = "a-test-key";

/// The photo search, what it found on the app's key already kept.
fn media() -> Arc<Media> {
    let cache = std::env::temp_dir().join(format!("ms-photos-api-{}", std::process::id()));
    let media = Media::new(cache);
    let app = AppPhotos::Pexels { key: PEXELS.into() };
    let photo = json!({
        "url": "https://images.pexels.com/photos/1/belem.jpeg?auto=compress&cs=tinysrgb&w=1280", "width": 1280, "height": 853,
        "title": "Belém Tower", "text": "Belém Tower on the Tagus", "creator": "Ann Example", "license": "Pexels License",
        "license_url": "https://www.pexels.com/license/", "page": "https://www.pexels.com/photo/belem-1/",
        "source": "Pexels", "rank": 0
    });
    for (alt, photo) in [("Belém Tower on the Tagus", photo), ("A dish nobody photographed", Value::Null)] {
        let path = media.kept_at(alt, &app);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, json!({ "photo": photo, "at": now() }).to_string()).unwrap();
    }
    Arc::new(media)
}

async fn server() -> String {
    let mut replay = Replay::new(Pace::None);
    replay.add("own/lisbon", Recording { text: ANSWER.into(), ms: 0, tokens: 0, prompt_tokens: 0, truncated: false, packs: Vec::new() });
    let mut api = Api::new(Some(replay));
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
    assert!(text.contains("![Belém Tower on the Tagus](https://images.pexels.com/photos/1/belem.jpeg?auto=compress&cs=tinysrgb&w=1280 "), "from the provider's own address: {text}");
    assert!(text.contains("\"[Ann Example](https://www.pexels.com/photo/belem-1/), [Pexels License](https://www.pexels.com/license/), via Pexels\")"), "the credit as its title: {text}");
    assert!(text.contains("![A dish nobody photographed](find)"), "nothing good enough: it stays a request: {text}");
    assert!(text.starts_with("## Lisbon\n\nStart by the river.\n\n") && text.ends_with("Then lunch in Alfama.\n![A dish nobody photographed](find)\n"), "{text}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_streamed_answer_comes_with_its_photos() {
    let at = server().await;
    let sse = chat(&at, json!({ "stream": true, "morphscreen": { "photos": { "pexels": PEXELS } } })).await;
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
    let v: Value = serde_json::from_str(&chat(&at, json!({ "morphscreen": { "photos": { "pexels": PEXELS } } })).await).unwrap();
    filled(v["choices"][0]["message"]["content"].as_str().unwrap());
    let v: Value = serde_json::from_str(&chat(&at, json!({ "morphscreen": { "output": "html", "photos": { "pexels": PEXELS } } })).await).unwrap();
    let html = v["choices"][0]["message"]["content"].as_str().unwrap();
    assert!(html.contains("<img src=\"https://images.pexels.com/photos/1/belem.jpeg"), "the provider's host allowed with its key: {html}");
    assert!(html.contains("Ann Example"), "the credit under it: {html}");
}

#[tokio::test(flavor = "multi_thread")]
async fn without_the_apps_photo_key_nothing_is_searched() {
    let at = server().await;
    for opts in [json!({}), json!({ "morphscreen": { "photos": false } })] {
        let v: Value = serde_json::from_str(&chat(&at, opts).await).unwrap();
        assert_eq!(v["choices"][0]["message"]["content"], ANSWER, "what was kept on the app's key isn't another app's");
    }
}

const SHOP: &str = "## Mugs\n\n![The blue one](img:3) and ![The green one](img:g-1)\n![A mug we don't have](img:9)\n<Product name=\"Blue mug\" price=\"$12\" image=\"img:3\" />\n";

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
    assert!(text.contains("<Product name=\"Blue mug\" price=\"$12\" image=\"https://cdn.shop.example/mugs/blue.jpg?sig=a%28b%29\" />"), "a component's picture by id: {text}");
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
