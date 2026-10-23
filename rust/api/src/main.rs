//! msapi: the API server.
//!
//!   msapi serve [--addr 127.0.0.1:8780] [--origin URL] [--replay DIR]... [--replay-pace recorded|none] [--no-media]
//!   msapi repair --model M [--packs a,b] [--provider JSON] [--replies] FILE...
//!                                                   repair saved answers, one JSON line each
//!                                                   (the key from OPENROUTER_API_KEY; for bench/repair.mjs)
//!
//! --origin is where apps and readers reach the API (https://api.morphscreen.com);
//! photo and tile URLs in answers point there. --replay serves the recorded
//! answers in DIR (a bench/raw folder) as models named replay/<folder>/<answer>.
//! Models run through OpenRouter on each caller's own key
//! (MORPHSCREEN_OPENROUTER_URL, https://openrouter.ai/api/v1 by default). The
//! media routes take msmedia's settings (MORPHSCREEN_MEDIA_KEY and the rest);
//! MORPHSCREEN_TRUST_PROXY=1 behind Caddy. MORPHSCREEN_REPAIR_LIMIT is the
//! longest a repair may take, in seconds (30). MORPHSCREEN_MODEL_API=openai
//! for an OpenAI-compatible server at MORPHSCREEN_OPENROUTER_URL that isn't
//! OpenRouter (a measurement on Google's, say): no OpenRouter-only fields.

use morphscreen_api::openrouter::OpenRouter;
use morphscreen_api::replay::{Pace, Replay};
use morphscreen_api::{app, listen, Api};
use morphscreen_media::{serve, Media};
use std::net::SocketAddr;
use std::sync::Arc;

fn flag(args: &mut Vec<String>, name: &str) -> Option<String> {
    let i = args.iter().position(|a| a == name)?;
    args.remove(i);
    (i < args.len()).then(|| args.remove(i))
}

fn switch(args: &mut Vec<String>, name: &str) -> bool {
    let i = args.iter().position(|a| a == name);
    if let Some(i) = i {
        args.remove(i);
    }
    i.is_some()
}

/// OpenRouter, or the OpenAI-compatible server the environment names.
fn model_api() -> OpenRouter {
    let mut or = OpenRouter::new(&std::env::var("MORPHSCREEN_OPENROUTER_URL").unwrap_or_else(|_| "https://openrouter.ai/api/v1".into()));
    or.openrouter_fields = std::env::var("MORPHSCREEN_MODEL_API").map_or(true, |v| v != "openai");
    or
}

fn repair_limit() -> std::time::Duration {
    std::time::Duration::from_secs(std::env::var("MORPHSCREEN_REPAIR_LIMIT").ok().and_then(|v| v.parse().ok()).unwrap_or(30))
}

/// Ctrl-C, or SIGTERM from podman or systemd.
async fn stopped() {
    let mut term = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()).expect("SIGTERM handler");
    tokio::select! {
        _ = tokio::signal::ctrl_c() => {}
        _ = term.recv() => {}
    }
    eprintln!("stopping: no new connections; streams in progress run to their end");
}

#[tokio::main]
async fn main() {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let cmd = if args.is_empty() { String::new() } else { args.remove(0) };
    if cmd == "repair" {
        return repair(args).await;
    }
    if cmd != "serve" {
        eprintln!("msapi serve [--addr 127.0.0.1:8780] [--origin URL] [--replay DIR]... [--replay-pace recorded|none] [--no-media]");
        std::process::exit(2);
    }
    let addr = flag(&mut args, "--addr").unwrap_or_else(|| "127.0.0.1:8780".into());
    let origin = flag(&mut args, "--origin").unwrap_or_else(|| format!("http://{addr}"));
    let pace = match flag(&mut args, "--replay-pace").as_deref() {
        None | Some("recorded") => Pace::Recorded,
        Some("none") => Pace::None,
        Some(p) => panic!("--replay-pace recorded or none, not {p}"),
    };
    let no_media = switch(&mut args, "--no-media");
    let mut dirs = Vec::new();
    while let Some(d) = flag(&mut args, "--replay") {
        dirs.push(d);
    }
    if !args.is_empty() {
        panic!("unknown arguments: {}", args.join(" "));
    }
    let replay = if dirs.is_empty() {
        None
    } else {
        let r = Replay::load(&dirs, pace).expect("--replay: read the folder");
        eprintln!("replaying {} recorded answers ({pace:?} pace)", r.len());
        Some(r)
    };
    let media = (!no_media).then(|| {
        let m = Arc::new(Media::from_env(&origin));
        serve::keep_pruned(m.cache.clone());
        serve::router(m, serve::Config::from_env())
    });
    let mut api = Api::new(replay);
    api.repair_limit = repair_limit();
    api.media_origin = media.is_some().then(|| origin.clone());
    api.openrouter = Some(model_api());
    let router = app(Arc::new(api), media);
    let l = listen(&addr).await.expect("bind");
    eprintln!("api on {origin}");
    axum::serve(l, router.into_make_service_with_connect_info::<SocketAddr>()).with_graceful_shutdown(stopped()).await.expect("serve");
}

/// Repairs saved answers the way a run would, and says how each went.
async fn repair(mut args: Vec<String>) {
    use morphscreen_api::options::Options;
    use morphscreen_api::repair::Repairer;
    let model = flag(&mut args, "--model").expect("--model M");
    let packs: Vec<String> = flag(&mut args, "--packs").map(|p| p.split(',').filter(|s| !s.is_empty()).map(String::from).collect()).unwrap_or_default();
    // OpenRouter's routing preferences, as an app would send them.
    let provider: Option<serde_json::Value> = flag(&mut args, "--provider").map(|p| serde_json::from_str(&p).expect("--provider: JSON"));
    // The model's own replies beside each result, to see why one was turned down.
    let replies = switch(&mut args, "--replies");
    let key = std::env::var("OPENROUTER_API_KEY").expect("OPENROUTER_API_KEY");
    let mut api = Api::new(None);
    api.log = false;
    api.repair_limit = repair_limit();
    api.openrouter = Some(model_api());
    let api = Arc::new(api);
    let opts = Options { packs, components: Vec::new(), image_hosts: Vec::new(), output: "text", repair: true };
    let kit = api.kit(&opts).map_err(|f| f.message).expect("packs");
    let mut headers = axum::http::HeaderMap::new();
    headers.insert(axum::http::header::AUTHORIZATION, format!("Bearer {key}").parse().expect("key"));
    let mut params = serde_json::Map::new();
    if let Some(p) = provider {
        params.insert("provider".into(), p);
    }
    let call = morphscreen_api::model::Call { model: model.clone(), messages: Vec::new(), params, blank_retry: false };
    let r = Repairer { api: api.clone(), call, headers, kit: kit.clone(), req: "bench".into() };
    for file in &args {
        let text = std::fs::read_to_string(file).expect("read");
        let mut core = morphscreen_core::Parser::shared(kit.cat.clone());
        core.push(&text);
        core.finish(false);
        let line = match r.run(&text, &core).await {
            None => serde_json::json!({ "file": file, "errors_before": 0 }),
            Some(rep) => {
                let mut v = rep.json();
                v["file"] = serde_json::json!(file);
                v["errors_after"] = serde_json::json!(rep.fixed.as_ref().map(|f| morphscreen_api::repair::errors(&f.core).len()));
                if replies {
                    v["reply"] = serde_json::json!(rep.reply);
                    v["problems"] = serde_json::json!(morphscreen_api::repair::problems(&text, &core).iter().map(|p| format!("{} {}", p.line, p.advice)).collect::<Vec<_>>());
                }
                v
            }
        };
        println!("{line}");
    }
}
