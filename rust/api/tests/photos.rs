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
