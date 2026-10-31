//! The customer's own key (roadmap P2), against a stand-in for OpenRouter on
//! this machine that answers the way OpenRouter does: SSE with keep-alive
//! comments, usage and cost in the last chunk, errors as statuses before the
//! stream and as an `error` chunk inside it. Every error it sends repeats the
//! key, so the tests can check the key never comes back out.

mod common;

use axum::body::{Body, Bytes};
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::post;
use axum::Router;
use common::{events, raw, serve};
use futures::StreamExt;
use morphscreen_api::model::{Call, Route};
use morphscreen_api::openrouter::OpenRouter;
use morphscreen_api::source::Piece;
use morphscreen_api::Api;
use morphscreen_core::agui::Client;
use morphscreen_core::{prompt, Catalog};
use serde_json::{json, Value};
use std::convert::Infallible;
use std::sync::{Arc, Mutex};
use std::time::Duration;

const GOOD: &str = "sk-or-v1-good000000000000000000";
const BROKE: &str = "sk-or-v1-broke00000000000000000";
const BUSY: &str = "sk-or-v1-busy000000000000000000";
const WRONG: &str = "sk-or-v1-wrong00000000000000000";
/// Rate limited once, for a second; then fine.
const SLOW: &str = "sk-or-v1-slow000000000000000000";

fn answer() -> String {
    std::fs::read_to_string(raw().join("nemotron-v03/ours__b1-uptime__r1.txt")).unwrap()
}

/// OpenRouter's usage object, its detail fields and all.
fn usage_object() -> Value {
    json!({ "prompt_tokens": 1180, "completion_tokens": 240, "total_tokens": 1420, "cost": 0.0012, "is_byok": false, "prompt_tokens_details": { "cached_tokens": 0 }, "completion_tokens_details": { "reasoning_tokens": 12 }, "cost_details": { "upstream_inference_cost": null } })
}

/// An answer with one error: Button has no `style` (line 3).
const FIXABLE: &str = "<Card title=\"Invoice\">\n<Stat label=\"Due\" value=\"$4,750\" />\n<Button style=\"wide\">Pay</Button>\n</Card>\n";
const FIXED: &str = "<Card title=\"Invoice\">\n<Stat label=\"Due\" value=\"$4,750\" />\n<Button>Pay</Button>\n</Card>\n";
/// An answer that stops before closing its Card, as DeepSeek sometimes does.
const UNCLOSED: &str = "<Card title=\"Invoice\">\n<Stat label=\"Due\" value=\"$4,750\" />\n";

/// A whole reply as OpenRouter streams it.
fn reply(model: &str, text: &str) -> Vec<String> {
    let mut e: Vec<String> = common::pieces(text).into_iter().map(|p| chunk_from(model, json!({ "content": p }), None)).collect();
    e.push(chunk_from(model, json!({ "content": "" }), Some("stop")));
    e.push(format!("data: {}\n\n", json!({ "id": "gen-1", "object": "chat.completion.chunk", "choices": [], "usage": { "prompt_tokens": 1300, "completion_tokens": 20, "total_tokens": 1320, "cost": 0.0001 } })));
    e.push("data: [DONE]\n\n".into());
    e
}

fn is_repair(body: &Value) -> bool {
    body["messages"][1]["content"].as_str().is_some_and(|c| c.starts_with("The answer below breaks"))
}

/// What the stand-in was sent: the Authorization header and the body.
type Seen = Arc<Mutex<Vec<(String, Value)>>>;

/// A chunk as OpenRouter sends it, from the model that answered.
fn chunk_from(model: &str, delta: Value, finish: Option<&str>) -> String {
    format!("data: {}\n\n", json!({ "id": "gen-1", "provider": "Nvidia", "model": model, "object": "chat.completion.chunk", "created": 1, "choices": [{ "index": 0, "delta": delta, "finish_reason": finish }] }))
}

fn chunk(delta: &str, finish: Option<&str>) -> String {
    chunk_from("mock/ok", json!({ "content": delta }), finish)
}

async fn openrouter(State(seen): State<Seen>, headers: HeaderMap, body: Bytes) -> Response {
    let auth = headers.get("authorization").and_then(|v| v.to_str().ok()).unwrap_or("").to_string();
    let mut body: Value = serde_json::from_slice(&body).unwrap();
    // Kept with the body for the tests: who OpenRouter would credit, and any key of ours.
    let h = |n: &str| headers.get(n).and_then(|v| v.to_str().ok()).map(String::from);
    body["_headers"] = json!({ "referer": h("http-referer"), "title": h("x-openrouter-title").or(h("x-title")), "categories": h("x-openrouter-categories"), "ours": headers.get("x-morphscreen-key").is_some() });
    seen.lock().unwrap().push((auth.clone(), body.clone()));
    let key = auth.strip_prefix("Bearer ").unwrap_or("");
    let error = |status: u16, message: String| (StatusCode::from_u16(status).unwrap(), axum::Json(json!({ "error": { "code": status, "message": message } }))).into_response();
    // Which try at this model this is.
    let model_name = body["model"].as_str().unwrap_or("").to_string();
    let try_no = seen.lock().unwrap().iter().filter(|(_, b)| b["model"] == model_name.as_str()).count();
    match key {
        GOOD => {}
        SLOW if try_no == 1 => return ([("retry-after", "1")], error(429, "Rate limit exceeded".into())).into_response(),
        SLOW => {}
        BROKE => return error(402, format!("Insufficient credits on {key}")),
        BUSY => return ([("retry-after", "7")], error(429, "Rate limit exceeded".into())).into_response(),
        _ => return error(401, format!("No user found for key {key}")),
    }
    match model_name.as_str() {
        "mock/flaky" | "mock/outage" if try_no == 1 => return error(503, "Provider returned error".into()),
        "mock/always-down" => return error(503, "Provider returned error".into()),
        _ => {}
    }
    let text = answer();
    let pieces: Vec<String> = common::pieces(&text).into_iter().map(String::from).collect();
    let usage = format!("data: {}\n\n", json!({ "id": "gen-1", "object": "chat.completion.chunk", "choices": [], "usage": usage_object() }));
    let mut events: Vec<String> = vec![": OPENROUTER PROCESSING\n\n".into()];
    let stall = match model_name.as_str() {
        // Asked to repair: the fixed line, or prose that isn't one.
        "mock/fixable" if is_repair(&body) => {
            events.extend(reply("mock/fixable", "@@ 3\n<Button>Pay</Button>\n"));
            false
        }
        "mock/fixable-bad-fix" if is_repair(&body) => {
            events.extend(reply("mock/fixable-bad-fix", "Sure! The Button should not have a style attribute."));
            false
        }
        // Slow to start answering a repair: nothing, not even headers, for 3 s.
        "mock/fixable-slow" if is_repair(&body) => {
            tokio::time::sleep(Duration::from_secs(3)).await;
            events.extend(reply("mock/fixable-slow", "@@ 3\n<Button>Pay</Button>\n"));
            false
        }
        "mock/unclosed" => {
            events.extend(reply("mock/unclosed", UNCLOSED));
            false
        }
        "mock/fixable" | "mock/fixable-bad-fix" | "mock/fixable-slow" => {
            events.extend(reply(&model_name, FIXABLE));
            false
        }
        // Nothing written, the first time.
        "mock/blank-once" if try_no == 1 => {
            events.push(chunk_from("mock/blank-once", json!({ "content": "" }), Some("stop")));
            events.push("data: [DONE]\n\n".into());
            false
        }
        "mock/blank-once" => {
            events.extend(reply("mock/blank-once", &answer()));
            false
        }
        // A stream that fails before its first word, the first time.
        "mock/early-fail" if try_no == 1 => {
            events.push(format!("data: {}\n\n", json!({ "error": { "code": 502, "message": "Provider disconnected" }, "choices": [{ "index": 0, "delta": { "content": "" }, "finish_reason": "error" }] })));
            false
        }
        // OpenRouter itself answering from the app's fallback after its first model went down.
        "mock/outage" => {
            let second = body["models"][1].as_str().unwrap_or("").to_string();
            events.extend(pieces.iter().map(|p| chunk_from(&second, json!({ "content": p }), None)));
            events.push(chunk_from(&second, json!({ "content": "" }), Some("stop")));
            events.push("data: [DONE]\n\n".into());
            false
        }
        m if m == "mock/ok" || m == "mock/flaky" || m == "mock/early-fail" || ["anthropic/", "openai/", "google/", "deepseek/"].iter().any(|p| m.starts_with(p)) => {
            events.extend(pieces.iter().map(|p| chunk(p, None)));
            events.push(chunk("", Some("stop")));
            events.push(usage);
            events.push("data: [DONE]\n\n".into());
            false
        }
        // OpenRouter fell back to the second of `models`, and the model reasoned first.
        "mock/fallback" => {
            let second = body["models"][1].as_str().unwrap_or("").to_string();
            events.push(chunk_from(&second, json!({ "reasoning": "Uptime first, " }), None));
            events.push(chunk_from(&second, json!({ "reasoning": "then incidents." }), None));
            events.extend(pieces.iter().map(|p| chunk_from(&second, json!({ "content": p }), None)));
            events.push(chunk_from(&second, json!({ "content": "" }), Some("stop")));
            events.push(usage);
            events.push("data: [DONE]\n\n".into());
            false
        }
        "mock/length" => {
            events.extend(pieces[..3].iter().map(|p| chunk(p, None)));
            events.push(chunk("", Some("length")));
            events.push("data: [DONE]\n\n".into());
            false
        }
        "mock/midfail" => {
            events.extend(pieces[..3].iter().map(|p| chunk(p, None)));
            events.push(format!("data: {}\n\n", json!({ "error": { "code": "server_error", "message": format!("Provider crashed serving {key}") }, "choices": [{ "index": 0, "delta": { "content": "" }, "finish_reason": "error" }] })));
            false
        }
        "mock/cut" => {
            events.extend(pieces[..3].iter().map(|p| chunk(p, None)));
            false
        }
        "mock/stall" => {
            events.extend(pieces[..3].iter().map(|p| chunk(p, None)));
            true
        }
        "mock/down" => return error(502, "Provider returned error".into()),
        m => return error(400, format!("{m} is not a valid model ID")),
    };
    // Each event in two writes cut at its middle byte, through a character
    // at times, as a network may deliver them.
    let bytes: Vec<Result<Bytes, Infallible>> = events
        .into_iter()
        .flat_map(|e| {
            let b = Bytes::from(e);
            let half = b.len() / 2;
            [Ok(b.slice(..half)), Ok(b.slice(half..))]
        })
        .collect();
    let s = futures::stream::iter(bytes);
    let body = if stall { Body::from_stream(s.chain(futures::stream::pending())) } else { Body::from_stream(s) };
    ([("content-type", "text/event-stream")], body).into_response()
}

/// The stand-in on a free port: where it is, and what it was sent.
async fn stand_in() -> (String, Seen) {
    let seen: Seen = Arc::default();
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let at = format!("http://{}/api/v1", l.local_addr().unwrap());
    let router = Router::new().route("/api/v1/chat/completions", post(openrouter)).with_state(seen.clone());
    tokio::spawn(async move { axum::serve(l, router).await.unwrap() });
    (at, seen)
}

async fn ours(base: &str) -> String {
    let mut api = Api::new(None);
    let mut or = OpenRouter::new(base);
    or.idle = Duration::from_secs(1);
    or.waits = vec![Duration::from_millis(10), Duration::from_millis(10)];
    api.openrouter = Some(or);
    serve(api).await
}

async fn call(at: &str, path: &str, key: Option<&str>, body: Value) -> (u16, HeaderMap, String) {
    call_as(at, path, key, body, &[]).await
}

async fn call_as(at: &str, path: &str, key: Option<&str>, body: Value, headers: &[(&str, &str)]) -> (u16, HeaderMap, String) {
    let mut r = reqwest::Client::new().post(format!("{at}{path}")).body(body.to_string());
    for (k, v) in headers {
        r = r.header(*k, *v);
    }
    if let Some(k) = key {
        r = r.header("authorization", format!("Bearer {k}"));
    }
    let res = r.send().await.unwrap();
    let (status, headers) = (res.status().as_u16(), res.headers().clone());
    (status, headers, res.text().await.unwrap())
}

/// What the API sends the model first for a catalog: the prompt, today's
/// date, and (an app with no pictures, no photo key and no image hosts) that
/// it shows none.
fn system_prompt(cat: &Catalog) -> String {
    morphscreen_api::model::with_pictures(morphscreen_api::model::with_today(&prompt::system_prompt(cat)), false, &[], &[])
}

fn chat(model: &str, stream: bool) -> Value {
    json!({
        "model": model, "stream": stream,
        "messages": [{ "role": "user", "content": "How's uptime this month?" }],
        "temperature": 0.2, "models": ["a/one", "b/two"], "provider": { "order": ["x"] },
        "morphscreen": { "packs": [] },
    })
}

#[tokio::test]
async fn a_chat_completion_runs_on_the_customers_key() {
    let (base, seen) = stand_in().await;
    let at = ours(&base).await;
    let (status, _, out) = call(&at, "/v1/chat/completions", Some(GOOD), chat("mock/ok", false)).await;
    assert_eq!(status, 200, "{out}");
    let r: Value = serde_json::from_str(&out).unwrap();
    assert_eq!(r["choices"][0]["message"]["content"], answer());
    assert_eq!(r["usage"], usage_object(), "OpenRouter's usage, every field of it");
    assert_eq!((&r["id"], &r["model"], &r["provider"]), (&json!("gen-1"), &json!("mock/ok"), &json!("Nvidia")), "OpenRouter's generation id, model and provider");
    assert_eq!(r["morphscreen"]["valid"], true);
    let (auth, sent) = seen.lock().unwrap()[0].clone();
    assert_eq!(auth, format!("Bearer {GOOD}"));
    assert_eq!(sent["model"], "mock/ok");
    assert_eq!(sent["stream"], true, "we always stream from the model");
    assert_eq!(sent["usage"], json!({ "include": true }));
    assert_eq!(sent["messages"][0], json!({ "role": "system", "content": system_prompt(&Catalog::core()) }));
    let system = sent["messages"][0]["content"].as_str().unwrap();
    assert!(system.trim_end().rsplit('\n').nth(1).unwrap().starts_with("Today is "), "today's date, then pictures: {}", &system[system.len() - 100..]);
    assert_eq!(sent["messages"][1], json!({ "role": "user", "content": "How's uptime this month?" }));
    assert_eq!((&sent["temperature"], &sent["models"], &sent["provider"]), (&json!(0.2), &json!(["a/one", "b/two"]), &json!({ "order": ["x"] })), "the app's own fields go through as written");
    assert!(sent.get("morphscreen").is_none() && sent.get("stream_options").is_none(), "our own fields stay with us");
}

#[tokio::test]
async fn it_streams_as_chunks_and_as_agui() {
    let (base, _) = stand_in().await;
    let at = ours(&base).await;
    let (status, _, out) = call(&at, "/v1/chat/completions", Some(GOOD), chat("mock/ok", true)).await;
    assert_eq!(status, 200);
    let ev = events(&out);
    assert_eq!(ev.last().unwrap().1, "[DONE]");
    let text: String = ev[..ev.len() - 1].iter().filter_map(|e| serde_json::from_str::<Value>(&e.1).ok()).filter_map(|c| c["choices"][0]["delta"]["content"].as_str().map(String::from)).collect();
    assert_eq!(text, answer());
    let run = json!({ "threadId": "t", "runId": "r", "messages": [{ "id": "u1", "role": "user", "content": "How's uptime?" }], "forwardedProps": { "model": "mock/ok" } });
    let (status, _, out) = call(&at, "/v1/ui", Some(GOOD), run).await;
    assert_eq!(status, 200);
    let mut c = Client::new();
    c.feed(out.as_bytes());
    c.close();
    assert!(c.take().contains("\"outcome\":\"success\""));
    assert_eq!(c.messages().iter().find(|m| m.get("role").and_then(|r| r.as_str()) == Some("assistant")).and_then(|m| m.get("content")).and_then(|t| t.as_str()), Some(answer().as_str()));
}

#[tokio::test]
async fn openrouters_refusals_come_back_as_statuses_without_the_key() {
    let (base, _) = stand_in().await;
    let at = ours(&base).await;
    let cases = [
        ("no key", None, "mock/ok", 401, "openrouter_key_required"),
        ("a key OpenRouter doesn't know", Some(WRONG), "mock/ok", 401, "openrouter_key_invalid"),
        ("an account out of credit", Some(BROKE), "mock/ok", 402, "openrouter_out_of_credit"),
        ("a rate-limited key", Some(BUSY), "mock/ok", 429, "openrouter_rate_limited"),
        ("a model that isn't there", Some(GOOD), "mock/nothing", 400, "model_request_invalid"),
        ("a provider that's down", Some(GOOD), "mock/down", 502, "model_unavailable"),
    ];
    for (what, key, model, status, code) in cases {
        for path in ["/v1/chat/completions", "/v1/ui"] {
            let body = if path == "/v1/ui" { json!({ "messages": [], "forwardedProps": { "model": model } }) } else { chat(model, true) };
            let (s, headers, out) = call(&at, path, key, body).await;
            assert_eq!(s, status, "{what} on {path}: {out}");
            assert_eq!(serde_json::from_str::<Value>(&out).unwrap()["error"]["type"], code, "{what} on {path}");
            assert!(!out.contains("sk-or-v1-"), "{what} on {path}: the key came back: {out}");
            if status == 429 {
                assert_eq!(headers["retry-after"], "7", "{what}: OpenRouter's Retry-After is passed on");
            }
        }
    }
    let (_, _, out) = call(&at, "/v1/chat/completions", Some(WRONG), chat("mock/ok", false)).await;
    assert!(out.contains("[your key]"), "{out}");
    let nowhere = ours("http://127.0.0.1:1/api/v1").await;
    let (s, _, out) = call(&nowhere, "/v1/chat/completions", Some(GOOD), chat("mock/ok", false)).await;
    assert_eq!((s, serde_json::from_str::<Value>(&out).unwrap()["error"]["type"].clone()), (502, json!("model_unavailable")));
}

#[tokio::test]
async fn a_model_that_fails_part_way_says_so_in_the_stream() {
    let (base, _) = stand_in().await;
    let at = ours(&base).await;
    for (model, code) in [("mock/midfail", "model_error"), ("mock/cut", "model_stream_ended"), ("mock/stall", "model_timeout")] {
        let t0 = std::time::Instant::now();
        let (s, _, out) = call(&at, "/v1/chat/completions", Some(GOOD), chat(model, true)).await;
        assert_eq!(s, 200, "{model}: the stream had started");
        let ev = events(&out);
        assert_eq!(ev.last().unwrap().1, "[DONE]", "{model}");
        let err: Value = serde_json::from_str(&ev[ev.len() - 2].1).unwrap();
        let status = if code == "model_timeout" { 504 } else { 502 };
        assert_eq!((&err["error"]["type"], &err["error"]["code"], &err["choices"][0]["finish_reason"]), (&json!(code), &json!(status), &json!("error")), "{model}: {out}");
        assert!(!out.contains("sk-or-v1-"), "{model}: the key came back");
        let (_, _, ag) = call(&at, "/v1/ui", Some(GOOD), json!({ "messages": [], "forwardedProps": { "model": model } })).await;
        let last: Value = serde_json::from_str(&events(&ag).last().unwrap().1).unwrap();
        assert_eq!((&last["type"], &last["code"]), (&json!("RUN_ERROR"), &json!(code)), "{model}");
        let (s, _, whole) = call(&at, "/v1/chat/completions", Some(GOOD), chat(model, false)).await;
        assert_eq!((s, serde_json::from_str::<Value>(&whole).unwrap()["error"]["type"].clone()), (502, json!(code)), "{model}");
        if model == "mock/stall" {
            assert!(t0.elapsed() < Duration::from_secs(8), "a silent model fails after its deadline, {:?}", t0.elapsed());
        }
    }
    let (_, _, out) = call(&at, "/v1/chat/completions", Some(GOOD), chat("mock/length", false)).await;
    let r: Value = serde_json::from_str(&out).unwrap();
    assert_eq!((&r["choices"][0]["finish_reason"], &r["morphscreen"]["truncated"]), (&json!("length"), &json!(true)));
}

#[tokio::test]
async fn tools_are_turned_down_until_they_work() {
    let (base, seen) = stand_in().await;
    let at = ours(&base).await;
    let mut body = chat("mock/ok", false);
    body["tools"] = json!([{ "type": "function", "function": { "name": "f" } }]);
    let (s, _, out) = call(&at, "/v1/chat/completions", Some(GOOD), body).await;
    assert_eq!((s, serde_json::from_str::<Value>(&out).unwrap()["error"]["type"].clone()), (400, json!("unsupported_parameter")));
    let run = json!({ "messages": [], "tools": [{ "name": "f", "description": "x" }], "forwardedProps": { "model": "mock/ok" } });
    let (s, _, _) = call(&at, "/v1/ui", Some(GOOD), run).await;
    assert_eq!(s, 400);
    assert!(seen.lock().unwrap().is_empty(), "nothing reached the model");
}

/// The real server, its log read: the key is in no line of it.
#[tokio::test(flavor = "multi_thread")]
async fn the_key_never_reaches_the_log() {
    let (base, _) = stand_in().await;
    let port = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap().local_addr().unwrap().port();
    let child = tokio::process::Command::new(env!("CARGO_BIN_EXE_msapi"))
        .args(["serve", "--addr", &format!("127.0.0.1:{port}")])
        .env("MORPHSCREEN_OPENROUTER_URL", &base)
        // Open, without accounts, whatever database the test run has.
        .env_remove("MORPHSCREEN_DATABASE_URL")
        .stderr(std::process::Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .unwrap();
    let at = format!("http://127.0.0.1:{port}");
    for _ in 0..100 {
        if reqwest::get(format!("{at}/v1/health")).await.is_ok() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    let mut bodies = String::new();
    for (key, model, stream) in [(GOOD, "mock/ok", true), (GOOD, "mock/ok", false), (WRONG, "mock/ok", false), (BROKE, "mock/ok", true), (GOOD, "mock/midfail", true), (GOOD, "mock/midfail", false)] {
        bodies.push_str(&call(&at, "/v1/chat/completions", Some(key), chat(model, stream)).await.2);
    }
    terminate(child.id().unwrap());
    let out = child.wait_with_output().await.unwrap();
    let log = String::from_utf8_lossy(&out.stderr);
    assert!(log.contains("chat openrouter mock/ok"), "{log}");
    for k in [GOOD, WRONG, BROKE] {
        assert!(!log.contains(k), "the key is in the log:\n{log}");
        assert!(!bodies.contains(k), "the key came back in a response");
    }
}

fn terminate(pid: u32) {
    let _ = std::process::Command::new("kill").args(["-TERM", &pid.to_string()]).status();
}

/// OpenRouter's format both ways (P7): a fallback from `models` shows as the
/// model that answered, reasoning comes through for apps that show it, and
/// the whole stream carries OpenRouter's id, model and provider.
#[tokio::test]
async fn openrouters_own_fields_come_back_as_it_sends_them() {
    let (base, seen) = stand_in().await;
    let at = ours(&base).await;
    let (_, _, out) = call(&at, "/v1/chat/completions", Some(GOOD), chat("mock/fallback", false)).await;
    let r: Value = serde_json::from_str(&out).unwrap();
    assert_eq!(seen.lock().unwrap()[0].1["models"], json!(["a/one", "b/two"]), "the fallback list went to OpenRouter as written");
    assert_eq!(r["model"], "b/two", "the model that answered");
    assert_eq!(r["choices"][0]["message"]["reasoning"], "Uptime first, then incidents.");
    assert_eq!(r["choices"][0]["message"]["content"], answer(), "reasoning stays out of the answer");
    assert_eq!(r["morphscreen"]["valid"], true);
    let mut body = chat("mock/fallback", true);
    body["usage"] = json!({ "include": true });
    let (_, _, out) = call(&at, "/v1/chat/completions", Some(GOOD), body).await;
    let ev = events(&out);
    let chunks: Vec<Value> = ev[..ev.len() - 1].iter().map(|e| serde_json::from_str(&e.1).unwrap()).collect();
    assert!(chunks.iter().all(|c| c["id"] == "gen-1" && c["model"] == "b/two" && c["provider"] == "Nvidia"), "every chunk carries OpenRouter's id, model and provider");
    assert_eq!(chunks[0]["choices"][0]["delta"]["role"], "assistant");
    let reasoning: String = chunks.iter().filter_map(|c| c["choices"][0]["delta"]["reasoning"].as_str()).collect();
    assert_eq!(reasoning, "Uptime first, then incidents.");
    assert_eq!(chunks.last().unwrap()["usage"], usage_object(), "OpenRouter's own usage flag asks for the usage chunk");
}

#[tokio::test]
async fn the_app_keeps_its_credit_on_openrouter_and_our_key_stays_with_us() {
    let (base, seen) = stand_in().await;
    let at = ours(&base).await;
    call(&at, "/v1/chat/completions", Some(GOOD), chat("mock/ok", false)).await;
    call_as(&at, "/v1/chat/completions", Some(GOOD), chat("mock/ok", false), &[("http-referer", "https://shop.test"), ("x-openrouter-title", "Shop"), ("x-openrouter-categories", "cli-agent"), ("x-morphscreen-key", "ms_test_1")]).await;
    call_as(&at, "/v1/chat/completions", Some(GOOD), chat("mock/ok", false), &[("x-title", "Old shop")]).await;
    let seen = seen.lock().unwrap();
    assert_eq!(seen[0].1["_headers"], json!({ "referer": "https://morphscreen.com", "title": "MorphScreen", "categories": null, "ours": false }), "with none of its own, we are credited");
    assert_eq!(seen[1].1["_headers"], json!({ "referer": "https://shop.test", "title": "Shop", "categories": "cli-agent", "ours": false }), "the app's own credit, and our key not passed on");
    assert_eq!(seen[2].1["_headers"]["title"], "Old shop", "the older X-Title too");
}

fn tries(seen: &Seen, model: &str) -> usize {
    seen.lock().unwrap().iter().filter(|(_, b)| b["model"] == model).count()
}

/// G3: the model started again while nothing has reached the app, and an
/// outage the app's fallback model answers.
#[tokio::test]
async fn an_outage_before_the_first_word_is_tried_again() {
    let (base, seen) = stand_in().await;
    let at = ours(&base).await;
    for (what, model, key) in [("OpenRouter down once", "mock/flaky", GOOD), ("a stream that failed before its first word", "mock/early-fail", GOOD), ("a one-second rate limit", "mock/ok", SLOW)] {
        for stream in [false, true] {
            let before = tries(&seen, model);
            let (s, _, out) = call(&at, "/v1/chat/completions", Some(key), chat(model, stream)).await;
            assert_eq!(s, 200, "{what}: {out}");
            let text: String = if stream {
                events(&out).iter().filter_map(|e| serde_json::from_str::<Value>(&e.1).ok()).filter_map(|c| c["choices"][0]["delta"]["content"].as_str().map(String::from)).collect()
            } else {
                serde_json::from_str::<Value>(&out).unwrap()["choices"][0]["message"]["content"].as_str().unwrap().to_string()
            };
            assert_eq!(text, answer(), "{what} (stream {stream}): the answer, once");
            assert!(!out.contains("\"error\""), "{what}: the failed try never reached the app");
            if key == GOOD {
                assert_eq!(tries(&seen, model) - before, if before == 0 { 2 } else { 1 }, "{what}: tried again once, the first time only");
            }
        }
    }
    // The G3 test: the provider is down, and a model from the app's `models` answers.
    let (s, _, out) = call(&at, "/v1/chat/completions", Some(GOOD), chat("mock/outage", false)).await;
    let r: Value = serde_json::from_str(&out).unwrap();
    assert_eq!((s, &r["model"], &r["choices"][0]["message"]["content"]), (200, &json!("b/two"), &json!(answer())), "{out}");
    // Down for every try: three, then the app hears of it.
    let (s, _, out) = call(&at, "/v1/chat/completions", Some(GOOD), chat("mock/always-down", false)).await;
    assert_eq!((s, tries(&seen, "mock/always-down")), (502, 3), "{out}");
    // A long rate limit goes back to the app at once, with its wait.
    let (s, headers, _) = call(&at, "/v1/chat/completions", Some(BUSY), chat("mock/ok", false)).await;
    assert_eq!((s, &headers["retry-after"]), (429, &axum::http::HeaderValue::from_static("7")));
}

/// Our system prompt marked for the models that cache only what is marked.
#[tokio::test]
async fn an_app_that_names_no_packs_gets_every_pack() {
    let (base, seen) = stand_in().await;
    let at = ours(&base).await;
    let mut body = chat("mock/ok", false);
    body.as_object_mut().unwrap().remove("morphscreen");
    let (s, _, out) = call(&at, "/v1/chat/completions", Some(GOOD), body).await;
    assert_eq!(s, 200, "{out}");
    let all = Catalog::build(&["all"], &[]).unwrap();
    assert_eq!(seen.lock().unwrap()[0].1["messages"][0]["content"], json!(system_prompt(&all)));
}

#[tokio::test]
async fn our_prompt_is_marked_for_caching_where_a_model_needs_it() {
    let (base, seen) = stand_in().await;
    let at = ours(&base).await;
    let mut fallback_to_claude = chat("openai/gpt-x", false);
    fallback_to_claude["models"] = json!(["openai/gpt-x", "anthropic/claude-x"]);
    for (model, body) in [("anthropic/claude-x", chat("anthropic/claude-x", false)), ("google/gemini-x", chat("google/gemini-x", false)), ("openai/gpt-x", chat("openai/gpt-x", false))] {
        let (s, _, out) = call(&at, "/v1/chat/completions", Some(GOOD), body).await;
        assert_eq!(s, 200, "{model}: {out}");
    }
    call(&at, "/v1/chat/completions", Some(GOOD), fallback_to_claude).await;
    let seen = seen.lock().unwrap();
    let first = |i: usize| seen[i].1["messages"][0]["content"].clone();
    let prompt = system_prompt(&Catalog::core());
    let marked = json!([{ "type": "text", "text": prompt, "cache_control": { "type": "ephemeral" } }]);
    assert_eq!(first(0), marked, "Claude caches what is marked");
    assert_eq!(first(1), marked, "Gemini too");
    assert_eq!(first(2), json!(prompt), "OpenAI's models cache by themselves: left as text");
    assert_eq!(first(3), marked, "marked when a fallback would need it");
    assert_eq!(seen[0].1["messages"][1]["content"], "How's uptime this month?", "the app's messages left as they came");
}

fn repairs(seen: &Seen) -> Vec<Value> {
    seen.lock().unwrap().iter().filter(|(_, b)| is_repair(b)).map(|(_, b)| b.clone()).collect()
}

/// G4: an answer with errors is repaired by the same model, on every output.
#[tokio::test]
async fn an_answer_with_errors_comes_back_repaired() {
    let (base, seen) = stand_in().await;
    let at = ours(&base).await;
    // Whole: the repaired answer itself.
    let (s, _, out) = call(&at, "/v1/chat/completions", Some(GOOD), chat("mock/fixable", false)).await;
    let r: Value = serde_json::from_str(&out).unwrap();
    assert_eq!((s, &r["choices"][0]["message"]["content"]), (200, &json!(FIXED)), "{out}");
    assert_eq!(r["morphscreen"]["valid"], true);
    assert_eq!((&r["morphscreen"]["repair"]["repaired"], &r["morphscreen"]["repair"]["lines"], &r["morphscreen"]["repair"]["errors_before"]), (&json!(true), &json!([3]), &json!(1)));
    let asked = &repairs(&seen)[0];
    assert_eq!(asked["temperature"].as_f64(), Some(0.0), "a steady first round");
    assert_eq!((&asked["max_tokens"], &asked["models"], &asked["provider"]), (&json!(4000), &json!(["a/one", "b/two"]), &json!({ "order": ["x"] })), "a steady, short reply, the app's routing kept");
    assert_eq!(asked["messages"][0]["role"], "system", "our prompt first, so the model knows the format");
    assert!(asked["messages"][0]["content"].as_str().unwrap().contains("This app has no pictures to show"), "the call's own system message, what it may show for pictures included");
    assert!(asked["messages"][1]["content"].as_str().unwrap().contains("- line 3 (the Button): Button has no attribute `style`: remove it"));
    // Streamed: the answer as written, a chunk when the repair starts, then the
    // repaired one and its verdict at the end (the verdict on what to draw, as
    // a whole response gives it).
    let (_, _, out) = call(&at, "/v1/chat/completions", Some(GOOD), chat("mock/fixable", true)).await;
    let ev = events(&out);
    let chunks: Vec<Value> = ev[..ev.len() - 1].iter().map(|e| serde_json::from_str(&e.1).unwrap()).collect();
    let text: String = chunks.iter().filter_map(|c| c["choices"][0]["delta"]["content"].as_str()).collect();
    let last = chunks.iter().rev().find(|c| c.get("morphscreen").is_some()).unwrap();
    assert_eq!(text, FIXABLE, "what was streamed stays as it was");
    assert_eq!((&last["morphscreen"]["valid"], &last["morphscreen"]["repair"]["text"], &last["morphscreen"]["repair"]["valid"]), (&json!(true), &json!(FIXED), &json!(true)));
    let started = chunks.iter().position(|c| c["morphscreen"]["repairing"].is_object()).expect("a chunk saying the repair started");
    assert_eq!((&chunks[started]["morphscreen"]["repairing"]["errors"], &chunks[started]["choices"][0]["delta"]), (&json!(1), &json!({})));
    assert!(chunks[..started].iter().all(|c| c.get("morphscreen").is_none()) && started < chunks.len() - 1, "after the text, before the end");
    // AG-UI: a snapshot puts the repaired answer in place, and the client reads it so.
    let run = json!({ "threadId": "t", "runId": "r", "messages": [{ "id": "u1", "role": "user", "content": "Invoice" }], "forwardedProps": { "model": "mock/fixable" } });
    let (_, _, out) = call(&at, "/v1/ui", Some(GOOD), run).await;
    let types: Vec<Value> = events(&out).iter().map(|e| serde_json::from_str(&e.1).unwrap()).collect();
    let names: Vec<String> = types.iter().map(|t| format!("{}{}", t["type"].as_str().unwrap(), t["name"].as_str().map(|n| format!(":{n}")).unwrap_or_default())).collect();
    let tail: Vec<&str> = names[names.len() - 5..].iter().map(String::as_str).collect();
    assert_eq!(tail, ["TEXT_MESSAGE_END", "MESSAGES_SNAPSHOT", "CUSTOM:morphscreen.verdict", "CUSTOM:morphscreen.repair", "RUN_FINISHED"]);
    assert_eq!(names[names.len() - 6], "CUSTOM:morphscreen.repairing", "the repair's start, just before the message closes");
    let mut c = Client::new();
    c.feed(out.as_bytes());
    c.close();
    assert_eq!(c.messages().iter().find(|m| m.get("role").and_then(|r| r.as_str()) == Some("assistant")).and_then(|m| m.get("content")).and_then(|t| t.as_str()), Some(FIXED));
    assert_eq!(c.messages().len(), 2, "the app's own message kept");
    // The op stream: a reset, then the repaired answer's ops.
    let (_, _, out) = call(&at, "/v1/ui", Some(GOOD), json!({ "messages": [], "forwardedProps": { "model": "mock/fixable", "output": "ops" } })).await;
    let ev = events(&out);
    let reset = ev.iter().position(|e| e.0.as_deref() == Some("reset")).expect("a reset event");
    assert_eq!(ev.last().unwrap().1, "{\"op\":\"end\",\"complete\":true,\"truncated\":false}");
    assert!(ev[..reset].iter().any(|e| e.1.contains("\"op\":\"diag\"")), "the answer as written had its error");
}

/// H1: an answer that only left its tags open is closed with no model, and
/// a stream sends the closing lines as more of the answer, so an app's
/// drawing finishes where it is with nothing to swap.
#[tokio::test]
async fn closing_what_the_model_left_open_streams_on_instead_of_swapping() {
    let (base, seen) = stand_in().await;
    let at = ours(&base).await;
    let (_, _, out) = call(&at, "/v1/chat/completions", Some(GOOD), chat("mock/unclosed", false)).await;
    let whole: Value = serde_json::from_str(&out).unwrap();
    let closed = whole["choices"][0]["message"]["content"].as_str().unwrap().to_string();
    assert!(closed.starts_with(UNCLOSED) && closed.trim_end().ends_with("</Card>"), "{closed:?}");
    let (_, _, out) = call(&at, "/v1/chat/completions", Some(GOOD), chat("mock/unclosed", true)).await;
    let ev = events(&out);
    let chunks: Vec<Value> = ev[..ev.len() - 1].iter().map(|e| serde_json::from_str(&e.1).unwrap()).collect();
    let text: String = chunks.iter().filter_map(|c| c["choices"][0]["delta"]["content"].as_str()).collect();
    let last = chunks.iter().rev().find(|c| c.get("morphscreen").is_some()).unwrap();
    assert_eq!(text, closed, "the closing lines streamed after the answer");
    let repair = &last["morphscreen"]["repair"];
    assert_eq!((&last["morphscreen"]["valid"], &repair["appended"], &repair["valid"], &repair["nesting"]), (&json!(true), &json!(true), &json!(true), &json!(true)), "{last}");
    assert!(repair.get("text").is_none(), "nothing to draw in place of what streamed: {repair}");
    assert!(repairs(&seen).is_empty(), "closed with no model");
}

#[tokio::test]
async fn repair_turned_off_a_valid_answer_and_a_bad_fix_all_leave_the_answer_as_it_was() {
    let (base, seen) = stand_in().await;
    let at = ours(&base).await;
    let mut off = chat("mock/fixable", false);
    off["morphscreen"]["repair"] = json!(false);
    let (_, _, out) = call(&at, "/v1/chat/completions", Some(GOOD), off).await;
    let r: Value = serde_json::from_str(&out).unwrap();
    assert_eq!((&r["choices"][0]["message"]["content"], &r["morphscreen"]["valid"]), (&json!(FIXABLE), &json!(false)));
    assert!(r["morphscreen"].get("repair").is_none() && repairs(&seen).is_empty(), "repair off: no second call");
    call(&at, "/v1/chat/completions", Some(GOOD), chat("mock/ok", false)).await;
    assert!(repairs(&seen).is_empty(), "a valid answer needs no repair");
    let (_, _, out) = call(&at, "/v1/chat/completions", Some(GOOD), chat("mock/fixable-bad-fix", false)).await;
    let r: Value = serde_json::from_str(&out).unwrap();
    assert_eq!((&r["choices"][0]["message"]["content"], &r["morphscreen"]["repair"]["repaired"]), (&json!(FIXABLE), &json!(false)));
    assert!(r["morphscreen"]["repair"]["why"].as_str().unwrap().contains("fixed lines"), "{}", r["morphscreen"]["repair"]);
}

#[tokio::test]
async fn a_blank_answer_gets_one_fresh_try() {
    let (base, seen) = stand_in().await;
    let at = ours(&base).await;
    for stream in [false, true] {
        let (_, _, out) = call(&at, "/v1/chat/completions", Some(GOOD), chat("mock/blank-once", stream)).await;
        let text: String = if stream {
            events(&out).iter().filter_map(|e| serde_json::from_str::<Value>(&e.1).ok()).filter_map(|c| c["choices"][0]["delta"]["content"].as_str().map(String::from)).collect()
        } else {
            serde_json::from_str::<Value>(&out).unwrap()["choices"][0]["message"]["content"].as_str().unwrap().to_string()
        };
        assert_eq!(text, answer(), "stream {stream}: the fresh try's answer");
    }
    assert_eq!(tries(&seen, "mock/blank-once"), 3, "the first try was blank; the later ones answered");
    let (base, seen) = stand_in().await;
    let at = ours(&base).await;
    let mut off = chat("mock/blank-once", false);
    off["morphscreen"]["repair"] = json!(false);
    let (_, _, out) = call(&at, "/v1/chat/completions", Some(GOOD), off).await;
    assert_eq!(serde_json::from_str::<Value>(&out).unwrap()["choices"][0]["message"]["content"], "", "with repair off, the blank answer stands");
    assert_eq!(tries(&seen, "mock/blank-once"), 1);
}

/// Against an OpenAI-compatible server that isn't OpenRouter (Google's, for
/// a measurement): none of OpenRouter's own fields, which it turns down.
#[tokio::test]
async fn an_openai_compatible_server_gets_no_openrouter_fields() {
    let (base, seen) = stand_in().await;
    let mut api = Api::new(None);
    let mut or = OpenRouter::new(&base);
    or.openrouter_fields = false;
    or.waits = vec![];
    api.openrouter = Some(or);
    let at = serve(api).await;
    let (s, _, out) = call(&at, "/v1/chat/completions", Some(GOOD), chat("mock/fixable", false)).await;
    assert_eq!((s, serde_json::from_str::<Value>(&out).unwrap()["morphscreen"]["repair"]["repaired"].clone()), (200, json!(true)), "{out}");
    let seen = seen.lock().unwrap();
    for (_, body) in seen.iter() {
        assert!(body.get("usage").is_none() && body.get("reasoning").is_none(), "{body}");
        assert_eq!(body["stream_options"], json!({ "include_usage": true }));
        assert_eq!(body["_headers"]["referer"], Value::Null, "no OpenRouter credit headers either");
    }
    assert!(repairs_in(&seen)[0].get("reasoning_effort").is_none(), "no effort the model might not take");
}

fn repairs_in(seen: &[(String, Value)]) -> Vec<Value> {
    seen.iter().filter(|(_, b)| is_repair(b)).map(|(_, b)| b.clone()).collect()
}

/// The repair's time limit counts from asking, not from the first byte back.
#[tokio::test]
async fn a_repair_slow_to_start_stops_at_its_limit() {
    let (base, _) = stand_in().await;
    let mut api = Api::new(None);
    let mut or = OpenRouter::new(&base);
    or.waits = vec![];
    api.openrouter = Some(or);
    api.repair_limit = Duration::from_secs(1);
    let at = serve(api).await;
    let t0 = std::time::Instant::now();
    let (_, _, out) = call(&at, "/v1/chat/completions", Some(GOOD), chat("mock/fixable-slow", false)).await;
    let r: Value = serde_json::from_str(&out).unwrap();
    assert_eq!((&r["choices"][0]["message"]["content"], &r["morphscreen"]["repair"]["why"]), (&json!(FIXABLE), &json!("the model took too long")));
    assert!(t0.elapsed() < Duration::from_millis(2500), "stopped at the limit: {:?}", t0.elapsed());
}

/// A2 and repair (decided 2026-10-23): DeepSeek V4 Flash answers with
/// reasoning off unless the app sets its own; a repair never reasons, whatever
/// the app set.
#[tokio::test]
async fn deepseek_answers_without_reasoning_by_default_and_repairs_never_reason() {
    let (base, seen) = stand_in().await;
    let at = ours(&base).await;
    call(&at, "/v1/chat/completions", Some(GOOD), chat("deepseek/deepseek-v4-flash", false)).await;
    let mut own = chat("deepseek/deepseek-v4-flash", false);
    own["reasoning"] = json!({ "effort": "high" });
    call(&at, "/v1/chat/completions", Some(GOOD), own).await;
    call(&at, "/v1/chat/completions", Some(GOOD), chat("openai/gpt-x", false)).await;
    let mut fixable = chat("mock/fixable", false);
    fixable["reasoning"] = json!({ "effort": "high" });
    call(&at, "/v1/chat/completions", Some(GOOD), fixable).await;
    let seen = seen.lock().unwrap();
    assert_eq!(seen[0].1["reasoning"], json!({ "effort": "none" }), "off by default for DeepSeek V4 Flash");
    assert_eq!(seen[1].1["reasoning"], json!({ "effort": "high" }), "the app's own setting kept for its answer");
    assert!(seen[2].1.get("reasoning").is_none(), "other models left as the app sent them");
    let asked = repairs_in(&seen);
    assert_eq!(asked[0]["reasoning"], json!({ "effort": "none" }), "a repair never reasons, though the app asked for it");
}

/// A call on our key has routes of its own (included.rs): a model down at
/// the start, or a stream failing before its first word, moves it to the
/// next route at once, with that route's providers; our key or credit,
/// which no route would mend, doesn't.
#[tokio::test]
async fn a_call_falls_back_along_its_routes() {
    let (base, seen) = stand_in().await;
    let mut or = OpenRouter::new(&base);
    or.waits = vec![Duration::from_millis(10), Duration::from_millis(10)];
    let route = |m: &str| Route { model: m.into(), provider: json!({ "order": [m] }) };
    let call = |model: &str, fallbacks: Vec<Route>| Call { model: model.into(), messages: vec![json!({ "role": "user", "content": "Hi" })], params: serde_json::Map::new(), blank_retry: false, fallbacks };
    async fn read(mut s: morphscreen_api::openrouter::Stream) -> (String, u32) {
        let mut text = String::new();
        loop {
            match s.next().await {
                Piece::Text(t) => text.push_str(&t),
                Piece::End { .. } => return (text, s.up.fell_back),
                Piece::Failed { message, .. } => panic!("{message}"),
                _ => {}
            }
        }
    }
    let models = |seen: &Seen| seen.lock().unwrap().iter().map(|(_, b)| b["model"].as_str().unwrap().to_string()).collect::<Vec<_>>();

    let s = or.open(&call("mock/always-down", vec![route("mock/ok")]), GOOD, &HeaderMap::new()).await.unwrap();
    assert_eq!(read(s).await, (answer(), 1));
    assert_eq!(models(&seen), ["mock/always-down", "mock/ok"], "no retry of the one down: the next route at once");
    assert_eq!(seen.lock().unwrap()[1].1["provider"], json!({ "order": ["mock/ok"] }), "with the route's own providers");

    seen.lock().unwrap().clear();
    let s = or.open(&call("mock/early-fail", vec![route("mock/ok")]), GOOD, &HeaderMap::new()).await.unwrap();
    assert_eq!(read(s).await, (answer(), 1), "a stream failing before its first word");
    assert_eq!(models(&seen), ["mock/early-fail", "mock/ok"]);

    seen.lock().unwrap().clear();
    let f = or.open(&call("mock/ok", vec![route("mock/ok")]), BROKE, &HeaderMap::new()).await.err().unwrap();
    assert_eq!((f.status.as_u16(), seen.lock().unwrap().len()), (402, 1), "out of credit is out of credit on every route");
}
