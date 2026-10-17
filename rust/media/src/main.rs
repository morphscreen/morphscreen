//! msmedia: the media service on its own, until the API serves it.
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

use base64::engine::general_purpose::URL_SAFE_NO_PAD as B64;
use base64::Engine;
use morphscreen_media::{serve, Media};
use std::io::Read;
use std::path::PathBuf;
use std::sync::Arc;

fn home() -> PathBuf {
    PathBuf::from(std::env::var("HOME").unwrap_or_else(|_| ".".into()))
}

fn key() -> Vec<u8> {
    if let Ok(k) = std::env::var("MORPHSCREEN_MEDIA_KEY") {
        return B64.decode(k.trim()).expect("MORPHSCREEN_MEDIA_KEY: base64url");
    }
    let path = home().join(".config/morphscreen/media.key");
    if let Ok(k) = std::fs::read_to_string(&path) {
        return B64.decode(k.trim()).expect("media.key: base64url");
    }
    let mut k = [0u8; 32];
    std::fs::File::open("/dev/urandom").and_then(|mut f| f.read_exact(&mut k)).expect("random key");
    std::fs::create_dir_all(path.parent().unwrap()).expect("config dir");
    std::fs::write(&path, B64.encode(k)).expect("write media.key");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600));
    }
    k.to_vec()
}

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
    let cache = std::env::var("MORPHSCREEN_MEDIA_CACHE").map(PathBuf::from).unwrap_or_else(|_| home().join(".cache/morphscreen/media"));
    let media = Arc::new(Media::new(&key(), &origin, cache));
    match cmd.as_str() {
        "serve" => {
            let cfg = serve::Config {
                tiles: std::env::var("MORPHSCREEN_TILES").unwrap_or_else(|_| "https://tile.openstreetmap.org/{z}/{x}/{y}.png".into()),
                trust_proxy: std::env::var("MORPHSCREEN_TRUST_PROXY").is_ok_and(|v| v == "1"),
            };
            // Keep the cache in bounds (MORPHSCREEN_MEDIA_CACHE_MAX bytes of photos, 2 GB by default).
            let max = std::env::var("MORPHSCREEN_MEDIA_CACHE_MAX").ok().and_then(|v| v.parse().ok()).unwrap_or(2u64 << 30);
            let dir = media.cache.clone();
            tokio::spawn(async move {
                loop {
                    let d = dir.clone();
                    if let Ok((n, bytes)) = tokio::task::spawn_blocking(move || serve::prune(&d, max)).await {
                        if n > 0 {
                            eprintln!("pruned {n} files, {bytes} bytes");
                        }
                    }
                    tokio::time::sleep(std::time::Duration::from_secs(6 * 3600)).await;
                }
            });
            let app = serve::router(media, cfg);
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
                let (new, r) = media.rewrite(&text).await;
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
