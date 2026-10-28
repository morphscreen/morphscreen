//! What the server's tests share: the recordings, and a server on a real socket.

#![allow(dead_code)]

pub mod dodo;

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

/// What the stand-in mail server was sent: each mail's recipient and its
/// text, as a mail app reads it (quoted-printable's soft breaks joined).
pub type Mails = Arc<std::sync::Mutex<Vec<(String, String)>>>;

/// A mail server on this machine that speaks just enough SMTP to keep what
/// it's sent; with `refuse` set it turns every sender down. Its URL for MORPHSCREEN_SMTP_URL.
pub async fn mail_server(refuse: Arc<std::sync::atomic::AtomicBool>) -> (String, Mails) {
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
    let got: Mails = Arc::default();
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("smtp://127.0.0.1:{}", l.local_addr().unwrap().port());
    let kept = got.clone();
    tokio::spawn(async move {
        loop {
            let (sock, _) = l.accept().await.unwrap();
            let (got, refuse) = (kept.clone(), refuse.clone());
            tokio::spawn(async move {
                let (r, mut w) = sock.into_split();
                let mut lines = BufReader::new(r).lines();
                w.write_all(b"220 stand-in\r\n").await.unwrap();
                let (mut to, mut data, mut reading) = (String::new(), String::new(), false);
                while let Ok(Some(line)) = lines.next_line().await {
                    if reading {
                        if line == "." {
                            reading = false;
                            let text = std::mem::take(&mut data).replace("=\n", "").replace("=3D", "=");
                            got.lock().unwrap().push((std::mem::take(&mut to), text));
                            w.write_all(b"250 kept\r\n").await.unwrap();
                        } else {
                            data.push_str(&line);
                            data.push('\n');
                        }
                        continue;
                    }
                    let verb = line.split_whitespace().next().unwrap_or("").to_ascii_uppercase();
                    let reply: &[u8] = match verb.as_str() {
                        "EHLO" | "HELO" => b"250 stand-in\r\n",
                        "MAIL" if refuse.load(std::sync::atomic::Ordering::Relaxed) => b"550 not today\r\n",
                        "RCPT" => {
                            to = line.split(['<', '>']).nth(1).unwrap_or("").to_string();
                            b"250 ok\r\n"
                        }
                        "DATA" => {
                            reading = true;
                            b"354 go on\r\n"
                        }
                        "QUIT" => {
                            let _ = w.write_all(b"221 bye\r\n").await;
                            break;
                        }
                        _ => b"250 ok\r\n",
                    };
                    w.write_all(reply).await.unwrap();
                }
            });
        }
    });
    (url, got)
}

/// The mails to `to` so far, waiting up to 5 s for at least `n`.
pub async fn mails_to(got: &Mails, to: &str, n: usize) -> Vec<String> {
    for _ in 0..100 {
        let mine: Vec<String> = got.lock().unwrap().iter().filter(|(t, _)| t == to).map(|(_, d)| d.clone()).collect();
        if mine.len() >= n {
            return mine;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    got.lock().unwrap().iter().filter(|(t, _)| t == to).map(|(_, d)| d.clone()).collect()
}
