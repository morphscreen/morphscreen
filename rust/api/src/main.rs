//! msapi: the API server.
//!
//!   msapi serve [--addr 127.0.0.1:8780] [--origin URL] [--replay DIR]... [--replay-pace recorded|none] [--no-media]
//!
//! --origin is where apps and readers reach the API (https://api.morphscreen.com);
//! photo and tile URLs in answers point there. --replay serves the recorded
//! answers in DIR (a bench/raw folder) as models named replay/<folder>/<answer>.
//! Models run through OpenRouter on each caller's own key
//! (MORPHSCREEN_OPENROUTER_URL, https://openrouter.ai/api/v1 by default). The
//! media routes take msmedia's settings (MORPHSCREEN_MEDIA_KEY and the rest);
//! MORPHSCREEN_TRUST_PROXY=1 behind Caddy.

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
    api.media_origin = media.is_some().then(|| origin.clone());
    api.openrouter = Some(OpenRouter::new(&std::env::var("MORPHSCREEN_OPENROUTER_URL").unwrap_or_else(|_| "https://openrouter.ai/api/v1".into())));
    let router = app(Arc::new(api), media);
    let l = listen(&addr).await.expect("bind");
    eprintln!("api on {origin}");
    axum::serve(l, router.into_make_service_with_connect_info::<SocketAddr>()).with_graceful_shutdown(stopped()).await.expect("serve");
}
