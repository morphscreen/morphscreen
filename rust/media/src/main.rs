//! msmedia: the media service on its own (msapi serves the same routes).
//!
//!   msmedia serve [--addr 127.0.0.1:8790] [--origin URL]
//!   msmedia rewrite [--origin URL] --out DIR FILE...   fill the photo requests in answers
//!   msmedia find "Belém Tower"                         the photo a request gets, as JSON
//!
//! MORPHSCREEN_MEDIA_KEY (base64url, 32+ bytes) signs media URLs; without it a
//! key is made once in ~/.config/morphscreen/media.key. MORPHSCREEN_MEDIA_CACHE is
//! where files are kept (~/.cache/morphscreen/media) and MORPHSCREEN_MEDIA_CACHE_MAX
//! how many bytes of photos (2 GB), MORPHSCREEN_TILES the tile server
//! ({z}/{x}/{y}), MORPHSCREEN_TRUST_PROXY=1 behind Caddy.

use morphscreen_media::{serve, Media};
use std::path::PathBuf;
use std::sync::Arc;

fn flag(args: &mut Vec<String>, name: &str) -> Option<String> {
    let i = args.iter().position(|a| a == name)?;
    args.remove(i);
    (i < args.len()).then(|| args.remove(i))
}

#[tokio::main]
async fn main() {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let cmd = if args.is_empty() { String::new() } else { args.remove(0) };
    let addr = flag(&mut args, "--addr").unwrap_or_else(|| "127.0.0.1:8790".into());
    let origin = flag(&mut args, "--origin").unwrap_or_else(|| format!("http://{addr}"));
    let media = Arc::new(Media::from_env(&origin));
    match cmd.as_str() {
        "serve" => {
            serve::keep_pruned(media.cache.clone());
            let app = serve::router(media, serve::Config::from_env());
            let l = tokio::net::TcpListener::bind(&addr).await.expect("bind");
            eprintln!("media on {origin}");
            axum::serve(l, app.into_make_service_with_connect_info::<std::net::SocketAddr>()).await.expect("serve");
        }
        "rewrite" => {
            let out = PathBuf::from(flag(&mut args, "--out").expect("--out DIR"));
            std::fs::create_dir_all(&out).expect("out dir");
            let (mut asked, mut found) = (0, 0);
            for f in &args {
                let text = std::fs::read_to_string(f).expect("read");
                let (new, r) = media.rewrite(&text, &[]).await;
                asked += r.asked;
                found += r.found;
                let name = PathBuf::from(f).file_name().unwrap().to_owned();
                std::fs::write(out.join(&name), new).expect("write");
                println!("{}\t{} of {}{}", name.to_string_lossy(), r.found, r.asked, if r.errors.is_empty() { String::new() } else { format!("\t{}", r.errors.join("; ")) });
            }
            println!("total\t{found} of {asked}");
        }
        "find" => {
            let alt = args.join(" ");
            match media.find(&alt).await {
                Ok(p) => println!("{}", serde_json::to_string_pretty(&p).unwrap()),
                Err(e) => {
                    eprintln!("{e}");
                    std::process::exit(1);
                }
            }
        }
        _ => {
            eprintln!("msmedia serve | rewrite --out DIR FILE... | find TEXT");
            std::process::exit(2);
        }
    }
}
