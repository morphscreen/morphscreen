//! The server on a real socket, used the way an app's backend would: every
//! recorded answer of ours in bench/raw streamed through POST /v1/ui and read
//! back with the core's AG-UI client, plus the requests it must turn down.

use futures::StreamExt;
use morphscreen_api::replay::{Pace, Replay};
use morphscreen_api::{app, listen, Api};
use morphscreen_core::agui::Client;
use std::path::PathBuf;
use std::sync::Arc;

fn raw() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../bench/raw")
}

async fn start(replay: Option<Replay>) -> String {
    let l = listen("127.0.0.1:0").await.unwrap();
    let at = format!("http://{}", axum::serve::Listener::local_addr(&l).unwrap());
    let mut api = Api::new(replay);
    api.log = false;
    let router = app(Arc::new(api), None);
    tokio::spawn(async move { axum::serve(l, router).await.unwrap() });
    at
}

fn input(model: &str, packs: &[String]) -> String {
    serde_json::json!({
        "threadId": "t1", "runId": "r1", "state": {}, "tools": [], "context": [],
        "messages": [{ "id": "u1", "role": "user", "content": "Show it" }],
        "forwardedProps": { "model": model, "packs": packs },
    })
    .to_string()
}

#[tokio::test(flavor = "multi_thread")]
async fn every_recording_comes_back_as_it_was_written() {
    let dirs: Vec<PathBuf> = std::fs::read_dir(raw()).unwrap().map(|e| e.unwrap().path()).filter(|p| p.is_dir()).collect();
    let replay = Replay::load(&dirs, Pace::None).unwrap();
    let names: Vec<(String, Vec<String>, String)> = replay.iter().map(|(n, r)| (n.to_string(), r.packs.clone(), r.text.to_string())).collect();
    assert!(names.len() > 1500, "only {} recordings found", names.len());
    eprintln!("{} recordings", names.len());
    let at = start(Some(replay)).await;
    let http = reqwest::Client::new();
    // Sixteen runs at a time, as a busy backend would send them.
    let failures: Vec<String> = futures::stream::iter(names.iter())
        .map(|(name, packs, text)| {
            let (http, at) = (http.clone(), at.clone());
            async move {
                let res = http.post(format!("{at}/v1/ui")).body(input(&format!("replay/{name}"), packs)).send().await.map_err(|e| format!("{name}: {e}"))?;
                if res.status() != 200 || res.headers()["content-type"] != "text/event-stream" {
                    return Err(format!("{name}: status {}", res.status()));
                }
                let mut c = Client::new();
                let mut body = res.bytes_stream();
                while let Some(b) = body.next().await {
                    c.feed(&b.map_err(|e| format!("{name}: {e}"))?);
                }
                c.close();
                let updates = c.take();
                let got = c.messages().iter().find(|m| m.get("role").and_then(|r| r.as_str()) == Some("assistant")).and_then(|m| m.get("content")).and_then(|t| t.as_str()).unwrap_or("").to_string();
                if !updates.contains("\"t\":\"finished\",\"outcome\":\"success\"") || updates.contains("\"t\":\"rejected\"") || updates.contains("\"t\":\"truncated\"") {
                    return Err(format!("{name}: the run didn't finish cleanly: {}", updates.lines().last().unwrap_or("")));
                }
                if got != *text {
                    return Err(format!("{name}: the text came back different ({} bytes, {} sent)", got.len(), text.len()));
                }
                Ok(())
            }
        })
        .buffer_unordered(16)
        .filter_map(|r| async move { r.err() })
        .collect()
        .await;
    assert!(failures.is_empty(), "{} of {} runs failed:\n{}", failures.len(), names.len(), failures.join("\n"));
}

#[tokio::test]
async fn requests_it_cant_run_get_json_errors() {
    let replay = Replay::load(&[raw().join("smoke")], Pace::None).unwrap();
    assert!(!replay.is_empty());
    let at = start(Some(replay)).await;
    let http = reqwest::Client::new();
    let cases: Vec<(&str, String, u16, &str)> = vec![
        ("not JSON", "{nope".into(), 400, "invalid_json"),
        ("not an object", "[1]".into(), 400, "invalid_input"),
        ("no model", r#"{"forwardedProps":{}}"#.into(), 400, "model_required"),
        ("a model we don't have", r#"{"forwardedProps":{"model":"openai/gpt-x"}}"#.into(), 404, "model_not_found"),
        ("a recording we don't have", r#"{"forwardedProps":{"model":"replay/smoke/nothing"}}"#.into(), 404, "model_not_found"),
        ("a pack we don't have", r#"{"forwardedProps":{"model":"replay/smoke/x","packs":["nope"]}}"#.into(), 400, "unknown_pack"),
        ("packs not a list", r#"{"forwardedProps":{"model":"replay/smoke/x","packs":"data"}}"#.into(), 400, "invalid_packs"),
        ("messages not a list", r#"{"messages":"hi","forwardedProps":{"model":"replay/smoke/x"}}"#.into(), 400, "invalid_input"),
        ("a run id too long", format!(r#"{{"runId":"{}","forwardedProps":{{"model":"replay/smoke/x"}}}}"#, "r".repeat(201)), 400, "invalid_input"),
    ];
    for (what, body, status, code) in cases {
        let res = http.post(format!("{at}/v1/ui")).body(body).send().await.unwrap();
        assert_eq!(res.status().as_u16(), status, "{what}");
        assert!(res.headers().contains_key("x-request-id"), "{what}");
        let v: serde_json::Value = serde_json::from_slice(&res.bytes().await.unwrap()).unwrap();
        assert_eq!(v["error"]["code"], code, "{what}");
        assert_eq!(v["error"]["type"], "invalid_request_error", "{what}");
    }
    let big = http.post(format!("{at}/v1/ui")).body(vec![b' '; morphscreen_api::MAX_BODY + 1]).send().await.unwrap();
    assert_eq!(big.status().as_u16(), 413, "a body over the limit");
    let nowhere = http.get(format!("{at}/v1/nowhere")).send().await.unwrap();
    assert_eq!(nowhere.status().as_u16(), 404);
    let health = http.get(format!("{at}/v1/health")).send().await.unwrap();
    assert_eq!(health.text().await.unwrap(), "ok");
}

#[tokio::test]
async fn without_recordings_no_replay_model_exists() {
    let at = start(None).await;
    let res = reqwest::Client::new().post(format!("{at}/v1/ui")).body(r#"{"forwardedProps":{"model":"replay/smoke/x"}}"#).send().await.unwrap();
    assert_eq!(res.status().as_u16(), 404);
}

/// What the server adds to a run, with the model taking no time at all:
/// every recording, one at a time and fifty at once (G8's load). Prints the
/// time from sending the request to the last byte.
///   cargo test --release -p morphscreen-api --test runs -- --ignored --nocapture overhead
#[tokio::test(flavor = "multi_thread")]
#[ignore]
async fn overhead() {
    let dirs: Vec<PathBuf> = std::fs::read_dir(raw()).unwrap().map(|e| e.unwrap().path()).filter(|p| p.is_dir()).collect();
    let replay = Replay::load(&dirs, Pace::None).unwrap();
    let runs: Vec<(String, Vec<String>)> = replay.iter().map(|(n, r)| (n.to_string(), r.packs.clone())).collect();
    let at = start(Some(replay)).await;
    let http = reqwest::Client::new();
    for at_once in [1, 50] {
        let mut ms: Vec<f64> = futures::stream::iter(runs.iter())
            .map(|(name, packs)| {
                let (http, at) = (http.clone(), at.clone());
                async move {
                    let t0 = std::time::Instant::now();
                    let res = http.post(format!("{at}/v1/ui")).body(input(&format!("replay/{name}"), packs)).send().await.unwrap();
                    let _ = res.bytes().await.unwrap();
                    t0.elapsed().as_secs_f64() * 1000.0
                }
            })
            .buffer_unordered(at_once)
            .collect()
            .await;
        ms.sort_by(|a, b| a.partial_cmp(b).unwrap());
        let q = |p: f64| ms[((ms.len() as f64 * p) as usize).min(ms.len() - 1)];
        println!("{} runs, {at_once} at a time: p50 {:.2} ms, p95 {:.2} ms, max {:.2} ms", ms.len(), q(0.5), q(0.95), ms[ms.len() - 1]);
    }
}
