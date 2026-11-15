//! The server held to its description (openapi.json, roadmap G10): the routes
//! are the description's paths, the description is what /v1/openapi.json
//! serves at the server's version, and every operation, its errors too,
//! answers with a status the description lists and a body (every event of a
//! stream, as well) its schema allows. A change to either side alone fails
//! here.

mod common;

use axum::serve::Listener;
use common::{events, raw};
use morphscreen_api::replay::{Pace, Replay};
use morphscreen_api::{app, listen, Api, OPENAPI, ROUTES};
use serde_json::{json, Value};
use std::collections::BTreeSet;
use std::sync::Arc;

fn spec() -> Value {
    serde_json::from_str(OPENAPI).expect("openapi.json is JSON")
}

fn resolve<'a>(spec: &'a Value, r: &str) -> &'a Value {
    r.trim_start_matches("#/").split('/').fold(spec, |v, k| &v[k])
}

fn is(ty: &str, v: &Value) -> bool {
    match ty {
        "null" => v.is_null(),
        "boolean" => v.is_boolean(),
        "integer" => v.is_i64() || v.is_u64(),
        "number" => v.is_number(),
        "string" => v.is_string(),
        "array" => v.is_array(),
        "object" => v.is_object(),
        _ => false,
    }
}

/// The parts of JSON Schema the description uses: $ref, oneOf, type, enum,
/// required, properties, items, min and max items and length.
fn check(spec: &Value, schema: &Value, v: &Value, at: &str, errs: &mut Vec<String>) {
    if let Some(r) = schema.get("$ref").and_then(Value::as_str) {
        return check(spec, resolve(spec, r), v, at, errs);
    }
    if let Some(any) = schema.get("oneOf").and_then(Value::as_array) {
        if !any.iter().any(|s| {
            let mut e = Vec::new();
            check(spec, s, v, at, &mut e);
            e.is_empty()
        }) {
            errs.push(format!("{at}: none of oneOf allows {v}"));
        }
        return;
    }
    if let Some(t) = schema.get("type") {
        let types: Vec<&str> = match t {
            Value::String(s) => vec![s.as_str()],
            Value::Array(a) => a.iter().filter_map(Value::as_str).collect(),
            _ => Vec::new(),
        };
        if !types.iter().any(|ty| is(ty, v)) {
            errs.push(format!("{at}: {v} is not {types:?}"));
            return;
        }
    }
    if let Some(e) = schema.get("enum").and_then(Value::as_array) {
        if !e.contains(v) {
            errs.push(format!("{at}: {v} is not one of {e:?}"));
        }
    }
    let bound = |k: &str| schema.get(k).and_then(Value::as_u64).map(|n| n as usize);
    match v {
        Value::Object(o) => {
            for k in schema.get("required").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str) {
                if !o.contains_key(k) {
                    errs.push(format!("{at}: no {k}"));
                }
            }
            for (k, s) in schema.get("properties").and_then(Value::as_object).into_iter().flatten() {
                if let Some(x) = o.get(k) {
                    check(spec, s, x, &format!("{at}.{k}"), errs);
                }
            }
        }
        Value::Array(a) => {
            if bound("minItems").is_some_and(|n| a.len() < n) || bound("maxItems").is_some_and(|n| a.len() > n) {
                errs.push(format!("{at}: {} items", a.len()));
            }
            if let Some(s) = schema.get("items") {
                for (i, x) in a.iter().enumerate() {
                    check(spec, s, x, &format!("{at}[{i}]"), errs);
                }
            }
        }
        Value::String(s) => {
            let n = s.chars().count();
            if bound("minLength").is_some_and(|m| n < m) || bound("maxLength").is_some_and(|m| n > m) {
                errs.push(format!("{at}: {n} characters"));
            }
        }
        _ => {}
    }
}

#[test]
fn the_routes_are_the_descriptions_paths() {
    let spec = spec();
    let described: BTreeSet<(String, String)> = spec["paths"].as_object().unwrap().iter().flat_map(|(p, ops)| ops.as_object().unwrap().keys().map(move |m| (m.to_uppercase(), p.clone()))).collect();
    let served: BTreeSet<(String, String)> = ROUTES.iter().map(|(m, p)| (m.to_string(), p.to_string())).collect();
    assert_eq!(described, served, "openapi.json's paths and the server's routes");
}

#[test]
fn the_description_is_versioned_with_the_server() {
    assert_eq!(spec()["info"]["version"], env!("CARGO_PKG_VERSION"));
    assert_eq!(spec()["openapi"], "3.1.0");
}

/// The server on a free port, as msapi runs it: recordings as models and a
/// model API that can't be reached.
async fn server() -> (String, std::path::PathBuf) {
    let l = listen("127.0.0.1:0").await.unwrap();
    let at = format!("http://{}", l.local_addr().unwrap());
    let cache = std::env::temp_dir().join(format!("msapi-contract-{}", std::process::id()));
    let mut api = Api::new(Some(Replay::load(&[raw().join("smoke"), raw().join("nemotron-full-v09")], Pace::None).unwrap()));
    api.log = false;
    api.openrouter = Some(morphscreen_api::openrouter::OpenRouter::new("http://127.0.0.1:1/api/v1"));
    if let Some(o) = api.openrouter.as_mut() {
        o.waits = Vec::new();
    }
    let router = app(Arc::new(api));
    tokio::spawn(async move { axum::serve(l, router.into_make_service_with_connect_info::<std::net::SocketAddr>()).await.unwrap() });
    (at, cache)
}

/// One call, held to the description: its status listed for the operation,
/// its content type one of that response's, its body (or each event) allowed.
async fn call(spec: &Value, at: &str, method: &str, path: &str, route: &str, headers: &[(&str, &str)], body: Option<String>) -> (u16, String) {
    // A redirect is the answer to check, not a page to follow.
    let http = reqwest::Client::builder().redirect(reqwest::redirect::Policy::none()).build().unwrap();
    let mut r = if method == "GET" { http.get(format!("{at}{path}")) } else { http.post(format!("{at}{path}")) };
    for (k, v) in headers {
        r = r.header(*k, *v);
    }
    if let Some(b) = body {
        r = r.body(b);
    }
    let res = r.send().await.unwrap();
    let status = res.status().as_u16();
    let kind = res.headers().get("content-type").and_then(|v| v.to_str().ok()).unwrap_or("").split(';').next().unwrap_or("").to_string();
    let text = res.text().await.unwrap();
    let op = &spec["paths"][route][method.to_lowercase()];
    let mut response = &op["responses"][status.to_string()];
    assert!(!response.is_null(), "{method} {path}: {status} isn't in the description ({text})");
    if let Some(r) = response.get("$ref").and_then(Value::as_str) {
        response = resolve(spec, r);
    }
    if let Some(content) = response.get("content").and_then(Value::as_object) {
        let media = content.get(&kind).or_else(|| content.get(&format!("{}/*", kind.split('/').next().unwrap_or("")))).unwrap_or_else(|| panic!("{method} {path} {status}: {kind} isn't described ({:?})", content.keys().collect::<Vec<_>>()));
        let mut errs = Vec::new();
        if kind == "text/event-stream" {
            let each = &media["x-event-schema"];
            for (i, (_, data)) in events(&text).iter().enumerate() {
                if data == "[DONE]" {
                    continue;
                }
                let v: Value = serde_json::from_str(data).unwrap_or_else(|_| panic!("{method} {path}: event {i} isn't JSON: {data}"));
                check(spec, each, &v, &format!("event {i}"), &mut errs);
            }
        } else if kind == "application/json" {
            check(spec, &media["schema"], &serde_json::from_str(&text).unwrap(), "body", &mut errs);
        } else {
            check(spec, &media["schema"], &json!(text), "body", &mut errs);
        }
        assert!(errs.is_empty(), "{method} {path} {status}: the body breaks its schema:\n{}", errs.join("\n"));
    }
    (status, text)
}

/// A call: its path, method, headers, body, and the status it should get.
type Case<'a> = (&'a str, &'a str, Vec<(&'a str, &'a str)>, Option<String>, u16);

#[tokio::test(flavor = "multi_thread")]
async fn every_operation_answers_as_described() {
    let spec = spec();
    let (at, cache) = server().await;
    let model = "replay/nemotron-full-v09/b1-invoice__r2";
    let msgs = json!([{ "role": "user", "content": "An invoice" }]);
    let chat = |extra: Value| {
        let mut b = json!({ "model": model, "messages": msgs });
        for (k, v) in extra.as_object().unwrap() {
            b[k] = v.clone();
        }
        Some(b.to_string())
    };
    let cases: Vec<Case> = vec![
        // The answers, each way they come back.
        ("/v1/chat/completions", "POST", vec![], chat(json!({})), 200),
        ("/v1/chat/completions", "POST", vec![], chat(json!({ "stream": true, "stream_options": { "include_usage": true } })), 200),
        ("/v1/chat/completions", "POST", vec![], chat(json!({ "morphscreen": { "output": "html", "packs": [] } })), 200),
        ("/v1/ui", "POST", vec![], Some(json!({ "threadId": "t", "runId": "r", "messages": [], "forwardedProps": { "model": model } }).to_string()), 200),
        ("/v1/ui", "POST", vec![], Some(json!({ "messages": [], "forwardedProps": { "model": model, "output": "ops" } }).to_string()), 200),
        ("/v1/render", "POST", vec![], Some(json!({ "text": "<Card title=\"Hi\">\nThere.\n</Card>\n" }).to_string()), 200),
        ("/v1/render", "POST", vec![], Some(json!({ "text": "<Card title=\"Hi\">\nThere.\n</Card>\n", "output": "ops" }).to_string()), 200),
        ("/v1/render", "POST", vec![], Some(json!({ "text": "<Card title=\"Hi\">\nThere.\n</Card>\n", "output": "tree" }).to_string()), 200),
        ("/v1/health", "GET", vec![], None, 200),
        ("/v1/openapi.json", "GET", vec![], None, 200),
        // The errors.
        ("/v1/chat/completions", "POST", vec![], Some("{nope".into()), 400),
        ("/v1/chat/completions", "POST", vec![], chat(json!({ "model": "replay/nowhere" })), 404),
        ("/v1/chat/completions", "POST", vec![], chat(json!({ "model": "deepseek/deepseek-v4-flash" })), 401),
        ("/v1/chat/completions", "POST", vec![("authorization", "Bearer sk-or-v1-0000000000000000")], chat(json!({ "model": "deepseek/deepseek-v4-flash" })), 502),
        ("/v1/chat/completions", "POST", vec![], Some(" ".repeat(morphscreen_api::MAX_BODY + 1)), 413),
        ("/v1/ui", "POST", vec![], Some(json!({ "forwardedProps": {} }).to_string()), 400),
        ("/v1/ui", "POST", vec![], Some(json!({ "forwardedProps": { "model": "deepseek/deepseek-v4-flash" } }).to_string()), 401),
        ("/v1/render", "POST", vec![], Some(json!({ "packs": [] }).to_string()), 400),
        // Sign-up, closed on a server with no database, mail sender or Turnstile secret.
        ("/v1/signup", "POST", vec![], Some(json!({ "email": "a@example.org", "consent": "2026-10-26", "turnstile": "t" }).to_string()), 503),
        ("/v1/signup/verify", "POST", vec![], Some(json!({ "token": "ab" }).to_string()), 503),
        ("/v1/account/delete", "POST", vec![], Some(json!({ "email": "a@example.org", "turnstile": "t" }).to_string()), 503),
        // GitHub: closed with no OAuth app set; its way back sends the browser to the sign-in page.
        ("/v1/signin/github", "POST", vec![], Some(json!({ "consent": "2026-10-26", "turnstile": "t" }).to_string()), 503),
        ("/v1/signin/github/callback?code=c&state=s", "GET", vec![], None, 303),
        // The dashboard: signed in or nothing; signing out always works.
        ("/v1/account", "GET", vec![], None, 401),
        ("/v1/account/calls?failed=true", "GET", vec![], None, 401),
        ("/v1/account/keys", "POST", vec![], Some("{}".into()), 401),
        ("/v1/account/keys/revoke", "POST", vec![], Some(json!({ "prefix": "ms_live_0000" }).to_string()), 401),
        ("/v1/account/keys/restore", "POST", vec![], Some(json!({ "prefix": "ms_live_0000" }).to_string()), 401),
        ("/v1/account/debug", "POST", vec![], Some(json!({ "on": true }).to_string()), 401),
        ("/v1/signout", "POST", vec![], None, 200),
        // Billing: signed in or nothing; its webhook closed with no Dodo key set.
        ("/v1/billing", "GET", vec![], None, 401),
        ("/v1/billing/subscribe", "POST", vec![], Some(json!({ "plan": "build" }).to_string()), 401),
        ("/v1/billing/confirm", "POST", vec![], Some(json!({ "subscription": "sub_x" }).to_string()), 401),
        ("/v1/billing/change", "POST", vec![], Some(json!({ "plan": "scale" }).to_string()), 401),
        ("/v1/billing/cancel", "POST", vec![], Some("{}".into()), 401),
        ("/v1/billing/keep", "POST", vec![], Some("{}".into()), 401),
        ("/v1/billing/portal", "POST", vec![], Some("{}".into()), 401),
        ("/v1/billing/dodo", "POST", vec![], Some("{}".into()), 503),
        // The playground: closed on a server without our key.
        ("/v1/playground", "POST", vec![], Some(json!({ "messages": [{ "role": "user", "content": "A budget" }] }).to_string()), 503),
        ("/v1/playground/status", "GET", vec![], None, 503),
    ];
    for (path, method, headers, body, want) in cases {
        let route = path.split('?').next().unwrap();
        let (status, text) = call(&spec, &at, method, path, route, &headers, body).await;
        assert_eq!(status, want, "{method} {path}: {text}");
        if path == "/v1/openapi.json" {
            assert_eq!(serde_json::from_str::<Value>(&text).unwrap(), spec, "the description served is the one in the repository");
        }
    }
    let _ = std::fs::remove_dir_all(cache);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_change_to_a_response_the_description_doesnt_allow_fails_here() {
    // The check itself, on a body the server would never send: a chat
    // completion missing its verdict and with a finish reason it doesn't have.
    let spec = spec();
    let mut errs = Vec::new();
    let body = json!({ "id": "x", "object": "chat.completion", "created": 1, "model": "m", "system_fingerprint": null, "choices": [{ "index": 0, "message": { "role": "assistant", "content": "" }, "finish_reason": "maybe" }] });
    check(&spec, &json!({ "$ref": "#/components/schemas/ChatCompletion" }), &body, "body", &mut errs);
    assert_eq!(errs.len(), 2, "{errs:?}");
}
