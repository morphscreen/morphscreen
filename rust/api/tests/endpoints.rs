//! Each endpoint's outputs (roadmap G1) against the core run here on the same
//! text: a chat completion whole and streamed, its HTML, the op stream, an
//! AG-UI run's verdict, and a kept answer drawn again by /v1/render.

mod common;

use common::{events, every_folder, pieces, raw, start};
use futures::StreamExt;
use morphscreen_api::replay::{Pace, Recording, Replay};
use morphscreen_core::{html, Catalog, Parser};
use serde_json::{json, Value};

struct Answer {
    name: String,
    packs: Vec<String>,
    text: String,
    truncated: bool,
    usage: (u64, u64),
}

fn answers(replay: &Replay) -> Vec<Answer> {
    replay.iter().map(|(n, r)| Answer { name: n.to_string(), packs: r.packs.clone(), text: r.text.to_string(), truncated: r.truncated, usage: (r.prompt_tokens, r.tokens) }).collect()
}

/// The core here, on the whole text.
fn core(text: &str, packs: &[String], truncated: bool, images: &[&str]) -> Parser {
    let names: Vec<&str> = packs.iter().map(String::as_str).collect();
    let mut p = Parser::new(Catalog::build(&names, &[]).unwrap());
    p.allow_images(images);
    p.push(text);
    p.finish(truncated);
    p
}

async fn post(http: &reqwest::Client, url: String, body: Value) -> (u16, String) {
    let res = http.post(url).body(body.to_string()).send().await.unwrap();
    (res.status().as_u16(), res.text().await.unwrap())
}

/// Runs `check` on every answer, sixteen at a time; the failures, if any.
async fn each<'a, F, Fut>(all: &'a [Answer], check: F) -> Vec<String>
where
    F: Fn(&'a Answer) -> Fut,
    Fut: std::future::Future<Output = Result<(), String>> + 'a,
{
    futures::stream::iter(all.iter().map(&check)).buffer_unordered(16).filter_map(|r| async move { r.err() }).collect().await
}

fn chat(a: &Answer, extra: Value) -> Value {
    let mut b = json!({ "model": format!("replay/{}", a.name), "messages": [{ "role": "user", "content": "Show it" }], "morphscreen": { "packs": a.packs } });
    for (k, v) in extra.as_object().unwrap() {
        b[k] = v.clone();
    }
    b
}

#[tokio::test(flavor = "multi_thread")]
async fn a_chat_completion_brings_each_answer_back_whole() {
    let replay = Replay::load(&every_folder(), Pace::None).unwrap();
    let all = answers(&replay);
    let at = start(Some(replay)).await;
    let http = reqwest::Client::new();
    let failures = each(&all, |a| {
        let (http, at) = (http.clone(), at.clone());
        async move {
            let (status, body) = post(&http, format!("{at}/v1/chat/completions"), chat(a, json!({}))).await;
            let r: Value = serde_json::from_str(&body).map_err(|e| format!("{}: {status} {e}", a.name))?;
            let want = core(&a.text, &a.packs, a.truncated, &[]).verdict(a.truncated, 0, false);
            let checks = [
                (status == 200, "status 200"),
                (r["object"] == "chat.completion", "object chat.completion"),
                (r["choices"][0]["message"]["content"] == a.text.as_str(), "content as written"),
                (r["choices"][0]["finish_reason"] == if a.truncated { "length" } else { "stop" }, "finish_reason"),
                (r["morphscreen"]["valid"] == want.complete, "the core's verdict"),
                (r["usage"]["total_tokens"] == a.usage.0 + a.usage.1, "usage"),
            ];
            match checks.iter().find(|(ok, _)| !ok) {
                Some((_, what)) => Err(format!("{}: {what}", a.name)),
                None => Ok(()),
            }
        }
    })
    .await;
    assert!(failures.is_empty(), "{} of {}:\n{}", failures.len(), all.len(), failures.join("\n"));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_streamed_chat_completion_is_openais_chunks() {
    let replay = Replay::load(&every_folder(), Pace::None).unwrap();
    let all = answers(&replay);
    let at = start(Some(replay)).await;
    let http = reqwest::Client::new();
    let failures = each(&all, |a| {
        let (http, at) = (http.clone(), at.clone());
        async move {
            let (status, body) = post(&http, format!("{at}/v1/chat/completions"), chat(a, json!({ "stream": true, "stream_options": { "include_usage": true } }))).await;
            let ev = events(&body);
            if status != 200 || ev.last().map(|e| e.1.as_str()) != Some("[DONE]") {
                return Err(format!("{}: status {status}, or no [DONE] at the end", a.name));
            }
            let chunks: Vec<Value> = ev[..ev.len() - 1].iter().map(|e| serde_json::from_str(&e.1).unwrap()).collect();
            let text: String = chunks.iter().filter_map(|c| c["choices"][0]["delta"]["content"].as_str()).collect();
            let last = chunks.iter().rev().find(|c| !c["choices"][0]["finish_reason"].is_null()).ok_or(format!("{}: no finish_reason", a.name))?;
            let want = core(&a.text, &a.packs, a.truncated, &[]).verdict(a.truncated, 0, false);
            let checks = [
                (chunks.iter().all(|c| c["object"] == "chat.completion.chunk" && c["id"] == chunks[0]["id"]), "one id, every chunk a chat.completion.chunk"),
                (chunks[0]["choices"][0]["delta"]["role"] == "assistant", "the first delta names the role"),
                (text == a.text, "the deltas make the answer"),
                (last["choices"][0]["finish_reason"] == if a.truncated { "length" } else { "stop" }, "finish_reason"),
                (last["morphscreen"]["valid"] == want.complete, "the core's verdict on the last chunk"),
                (chunks.last().unwrap()["usage"]["completion_tokens"] == a.usage.1 && chunks.last().unwrap()["choices"] == json!([]), "a usage chunk last"),
            ];
            match checks.iter().find(|(ok, _)| !ok) {
                Some((_, what)) => Err(format!("{}: {what}", a.name)),
                None => Ok(()),
            }
        }
    })
    .await;
    assert!(failures.is_empty(), "{} of {}:\n{}", failures.len(), all.len(), failures.join("\n"));
}

#[tokio::test(flavor = "multi_thread")]
async fn html_output_is_the_cores_html() {
    let replay = Replay::load(&[raw().join("nemotron-v03"), raw().join("nemotron-device"), raw().join("packs-media-v09")], Pace::None).unwrap();
    let all = answers(&replay);
    let at = start(Some(replay)).await;
    let http = reqwest::Client::new();
    let failures = each(&all, |a| {
        let (http, at) = (http.clone(), at.clone());
        async move {
            let (status, body) = post(&http, format!("{at}/v1/chat/completions"), chat(a, json!({ "morphscreen": { "packs": a.packs, "output": "html" } }))).await;
            let r: Value = serde_json::from_str(&body).unwrap();
            let want = html::render(&core(&a.text, &a.packs, a.truncated, &[]));
            if status != 200 || r["choices"][0]["message"]["content"] != want.as_str() {
                return Err(format!("{}: not the core's HTML", a.name));
            }
            Ok(())
        }
    })
    .await;
    assert!(failures.is_empty(), "{} of {}:\n{}", failures.len(), all.len(), failures.join("\n"));
}

#[tokio::test]
async fn pictures_load_only_from_the_apps_hosts() {
    let text = "![Ours](https://api.example.com/v1/media/images/abc) ![The app's](https://cdn.shop.test/a.jpg) ![A stranger's](https://tracker.test/p.gif)\n";
    let mut replay = Replay::new(Pace::None);
    replay.add("own/pictures", Recording { text: text.into(), ms: 0, tokens: 0, prompt_tokens: 0, truncated: false, packs: Vec::new() });
    let at = start(Some(replay)).await;
    let http = reqwest::Client::new();
    let body = json!({ "model": "replay/own/pictures", "messages": [{ "role": "user", "content": "x" }], "morphscreen": { "output": "html", "image_hosts": ["cdn.shop.test"] } });
    let (_, out) = post(&http, format!("{at}/v1/chat/completions"), body).await;
    let chat_html = serde_json::from_str::<Value>(&out).unwrap()["choices"][0]["message"]["content"].as_str().unwrap().to_string();
    let (_, out) = post(&http, format!("{at}/v1/render"), json!({ "text": text, "image_hosts": ["cdn.shop.test"] })).await;
    let render_html = serde_json::from_str::<Value>(&out).unwrap()["html"].as_str().unwrap().to_string();
    for h in [&chat_html, &render_html] {
        assert!(h.contains("src=\"https://cdn.shop.test/a.jpg\""), "{h}");
        assert!(!h.contains("tracker.test/p.gif\"") && !h.contains("api.example.com/v1/media"), "a stranger's picture never loads: {h}");
    }
    assert_eq!(chat_html, render_html);
}

#[tokio::test(flavor = "multi_thread")]
async fn the_op_stream_is_the_cores_ops_piece_by_piece() {
    let replay = Replay::load(&every_folder(), Pace::None).unwrap();
    let all = answers(&replay);
    let at = start(Some(replay)).await;
    let http = reqwest::Client::new();
    let failures = each(&all, |a| {
        let (http, at) = (http.clone(), at.clone());
        async move {
            let run = json!({ "messages": [], "forwardedProps": { "model": format!("replay/{}", a.name), "packs": a.packs, "output": "ops" } });
            let (status, body) = post(&http, format!("{at}/v1/ui"), run).await;
            let got: Vec<String> = events(&body).into_iter().map(|e| e.1).collect();
            let names: Vec<&str> = a.packs.iter().map(String::as_str).collect();
            let mut p = Parser::new(Catalog::build(&names, &[]).unwrap());
            let mut want = String::new();
            for piece in pieces(&a.text) {
                p.push(piece);
                want.push_str(&p.take_ops());
            }
            p.finish(a.truncated);
            want.push_str(&p.take_ops());
            let want: Vec<String> = want.lines().map(String::from).collect();
            if status != 200 || got != want {
                return Err(format!("{}: {} ops, the core made {}", a.name, got.len(), want.len()));
            }
            Ok(())
        }
    })
    .await;
    assert!(failures.is_empty(), "{} of {}:\n{}", failures.len(), all.len(), failures.join("\n"));
}

#[tokio::test]
async fn an_agui_run_ends_with_the_cores_verdict() {
    let replay = Replay::load(&[raw().join("nemotron-v03")], Pace::None).unwrap();
    let all = answers(&replay);
    let at = start(Some(replay)).await;
    let http = reqwest::Client::new();
    for a in &all {
        let run = json!({ "threadId": "t", "runId": "r", "messages": [], "forwardedProps": { "model": format!("replay/{}", a.name) } });
        let (_, body) = post(&http, format!("{at}/v1/ui"), run).await;
        let types: Vec<Value> = events(&body).iter().map(|e| serde_json::from_str::<Value>(&e.1).unwrap()).collect();
        let n = types.len();
        assert_eq!(types[n - 3]["type"], "TEXT_MESSAGE_END", "{}", a.name);
        assert_eq!((&types[n - 2]["type"], &types[n - 2]["name"]), (&json!("CUSTOM"), &json!("morphscreen.verdict")), "{}", a.name);
        assert_eq!(types[n - 1]["type"], "RUN_FINISHED", "{}", a.name);
        let want = core(&a.text, &a.packs, false, &[]).verdict(false, 0, false);
        assert_eq!(types[n - 2]["value"]["valid"], want.complete, "{}", a.name);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn render_draws_a_kept_answer_again() {
    let all = answers(&Replay::load(&every_folder(), Pace::None).unwrap());
    let at = start(None).await;
    let http = reqwest::Client::new();
    let failures = each(&all, |a| {
        let (http, at) = (http.clone(), at.clone());
        async move {
            let url = format!("{at}/v1/render");
            let p = core(&a.text, &a.packs, false, &[]);
            let mut whole = core(&a.text, &a.packs, false, &[]);
            let ops: Vec<Value> = {
                let names: Vec<&str> = a.packs.iter().map(String::as_str).collect();
                let mut q = Parser::new(Catalog::build(&names, &[]).unwrap());
                q.push(&a.text);
                q.finish(false);
                q.take_ops().lines().map(|l| serde_json::from_str(l).unwrap()).collect()
            };
            let _ = whole.take_ops();
            let (s1, html_out) = post(&http, url.clone(), json!({ "text": a.text, "packs": a.packs })).await;
            let (s2, ops_out) = post(&http, url.clone(), json!({ "text": a.text, "packs": a.packs, "output": "ops" })).await;
            let (s3, tree_out) = post(&http, url, json!({ "text": a.text, "packs": a.packs, "output": "tree" })).await;
            let (h, o, t): (Value, Value, Value) = (serde_json::from_str(&html_out).unwrap(), serde_json::from_str(&ops_out).unwrap(), serde_json::from_str(&tree_out).unwrap());
            let checks = [
                ((s1, s2, s3) == (200, 200, 200), "status 200"),
                (h["html"] == html::render(&p).as_str(), "the core's HTML"),
                (o["ops"] == Value::Array(ops), "the core's ops"),
                (t["tree"] == serde_json::from_str::<Value>(&p.tree_json()).unwrap(), "the core's tree"),
                (h["morphscreen"]["valid"] == p.verdict(false, 0, false).complete, "the core's verdict"),
            ];
            match checks.iter().find(|(ok, _)| !ok) {
                Some((_, what)) => Err(format!("{}: {what}", a.name)),
                None => Ok(()),
            }
        }
    })
    .await;
    assert!(failures.is_empty(), "{} of {}:\n{}", failures.len(), all.len(), failures.join("\n"));
}

/// For an agent with its own model: the prompt the web SDK's core.prompt gives.
#[tokio::test]
async fn the_prompt_for_some_packs_is_the_cores() {
    let at = start(None).await;
    let http = reqwest::Client::new();
    let logs = json!({ "name": "logs", "version": "1.0.0", "components": { "Log": { "about": "a log line", "attrs": { "level": ["debug", "info", "error"] }, "content": "text" } } });
    let (status, out) = post(&http, format!("{at}/v1/prompt"), json!({ "packs": ["data"], "components": [logs] })).await;
    let prompt = serde_json::from_str::<Value>(&out).unwrap()["prompt"].as_str().unwrap().to_string();
    let cat = Catalog::build(&["data"], &[logs.to_string().as_str()]).unwrap();
    assert_eq!((status, prompt), (200, morphscreen_core::prompt::system_prompt(&cat)));
    let (status, all) = post(&http, format!("{at}/v1/prompt"), json!({})).await;
    assert_eq!(status, 200);
    assert!(all.contains("Gallery") && all.contains("Quiz"), "no packs named: every pack");
    let (status, bad) = post(&http, format!("{at}/v1/prompt"), json!({ "packs": ["nope"] })).await;
    assert_eq!((status, serde_json::from_str::<Value>(&bad).unwrap()["error"]["type"].clone()), (400, json!("invalid_catalog")), "{bad}");
}

#[tokio::test]
async fn the_apps_own_components_join_the_catalog() {
    let at = start(None).await;
    let http = reqwest::Client::new();
    let logs = json!({ "name": "logs", "version": "1.0.0", "components": { "Log": { "about": "a log line", "attrs": { "level": ["debug", "info", "error"] }, "content": "text" } } });
    let text = "<Log level=\"info\">Started</Log>\n";
    let (_, with) = post(&http, format!("{at}/v1/render"), json!({ "text": text, "components": [logs] })).await;
    let (_, without) = post(&http, format!("{at}/v1/render"), json!({ "text": text })).await;
    let (with, without): (Value, Value) = (serde_json::from_str(&with).unwrap(), serde_json::from_str(&without).unwrap());
    assert_eq!(with["morphscreen"]["valid"], true, "{with}");
    assert_eq!(without["morphscreen"]["valid"], false, "{without}");
    let (status, bad) = post(&http, format!("{at}/v1/render"), json!({ "text": text, "components": [{ "name": "x", "components": { "Bad": { "content": "nonsense" } } }] })).await;
    assert_eq!((status, serde_json::from_str::<Value>(&bad).unwrap()["error"]["type"].clone()), (400, json!("invalid_catalog")));
}

#[tokio::test]
async fn chat_requests_it_cant_run_get_json_errors() {
    let replay = Replay::load(&[raw().join("smoke")], Pace::None).unwrap();
    let at = start(Some(replay)).await;
    let http = reqwest::Client::new();
    let ok = json!({ "model": "replay/smoke/b1-uptime__r1", "messages": [{ "role": "user", "content": "x" }] });
    let with = |k: &str, v: Value| {
        let mut b = ok.clone();
        b[k] = v;
        b
    };
    let cases = [
        ("no model", json!({ "messages": [{ "role": "user", "content": "x" }] }), 400, "model_required"),
        ("no messages", with("messages", json!([])), 400, "invalid_messages"),
        ("a role we don't know", with("messages", json!([{ "role": "robot", "content": "x" }])), 400, "invalid_messages"),
        ("two answers", with("n", json!(2)), 400, "invalid_input"),
        ("stream not true or false", with("stream", json!("yes")), 400, "invalid_input"),
        ("options not an object", with("morphscreen", json!(["data"])), 400, "invalid_options"),
        ("an output it doesn't have", with("morphscreen", json!({ "output": "ops" })), 400, "invalid_options"),
        ("HTML streamed", { let mut b = with("stream", json!(true)); b["morphscreen"] = json!({ "output": "html" }); b }, 400, "invalid_options"),
        ("a model we don't have", with("model", json!("openai/gpt-x")), 404, "model_not_found"),
    ];
    for (what, body, status, code) in cases {
        let (s, out) = post(&http, format!("{at}/v1/chat/completions"), body).await;
        assert_eq!(s, status, "{what}: {out}");
        assert_eq!(serde_json::from_str::<Value>(&out).unwrap()["error"]["type"], code, "{what}");
    }
    // Fields that aren't ours go to the model; they don't stop the call.
    let (s, _) = post(&http, format!("{at}/v1/chat/completions"), with("temperature", json!(0.2))).await;
    assert_eq!(s, 200);
    let (s, out) = post(&http, format!("{at}/v1/render"), json!({ "packs": [] })).await;
    assert_eq!((s, serde_json::from_str::<Value>(&out).unwrap()["error"]["type"].clone()), (400, json!("text_required")));
}
