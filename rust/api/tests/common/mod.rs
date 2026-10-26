//! What the server's tests share: the recordings, and a server on a real socket.

#![allow(dead_code)]

use morphscreen_api::replay::{Replay, PIECE};
use morphscreen_api::{app, listen, Api};
use std::path::PathBuf;
use std::sync::Arc;

pub fn raw() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../bench/raw")
}

/// Every benchmark run's folder.
pub fn every_folder() -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = std::fs::read_dir(raw()).unwrap().map(|e| e.unwrap().path()).filter(|p| p.is_dir()).collect();
    dirs.sort();
    dirs
}

/// The server on a free port, quiet.
pub async fn start(replay: Option<Replay>) -> String {
    let mut api = Api::new(replay);
    // Each recorded piece as it comes, so the core reads the pieces these tests read.
    api.batch = std::time::Duration::ZERO;
    serve(api).await
}

/// This server on a free port, quiet.
pub async fn serve(mut api: Api) -> String {
    let l = listen("127.0.0.1:0").await.unwrap();
    let at = format!("http://{}", axum::serve::Listener::local_addr(&l).unwrap());
    api.log = false;
    let router = app(Arc::new(api));
    // With the connection's address, as msapi serves (main.rs).
    tokio::spawn(async move { axum::serve(l, router.into_make_service_with_connect_info::<std::net::SocketAddr>()).await.unwrap() });
    at
}

/// The pieces a recording plays in, the way the replay cuts them.
pub fn pieces(text: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut at = 0;
    while at < text.len() {
        let mut cut = (at + PIECE).min(text.len());
        while !text.is_char_boundary(cut) {
            cut += 1;
        }
        out.push(&text[at..cut]);
        at = cut;
    }
    out
}

/// The `data:` lines of a server-sent event stream, and the named events.
pub fn events(sse: &str) -> Vec<(Option<String>, String)> {
    sse.split("\n\n")
        .filter(|e| !e.trim().is_empty() && !e.starts_with(':'))
        .map(|e| {
            let name = e.lines().find_map(|l| l.strip_prefix("event: ")).map(String::from);
            let data = e.lines().filter_map(|l| l.strip_prefix("data: ")).collect::<Vec<_>>().join("\n");
            (name, data)
        })
        .collect()
}
