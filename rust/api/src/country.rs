//! The country a request came from (roadmap V1), read from its address in
//! DB-IP's free country file, IP to Country Lite (CC BY 4.0: DB-IP is credited
//! with a link wherever the results show). The address itself is never kept.
//! tools/country-db.sh fetches the month's file; the server reads it again
//! when it changes.

use axum::http::HeaderMap;
use maxminddb::{path, Reader};
use std::net::{IpAddr, SocketAddr};
use std::path::PathBuf;
use std::sync::{Arc, RwLock};
use std::time::{Duration, SystemTime};

pub struct Countries {
    path: PathBuf,
    /// The file as read, and when it had last changed then.
    db: RwLock<(Arc<Reader<Vec<u8>>>, SystemTime)>,
}

fn read(path: &PathBuf) -> Result<(Reader<Vec<u8>>, SystemTime), String> {
    let modified = std::fs::metadata(path).and_then(|m| m.modified()).map_err(|e| format!("{}: {e}", path.display()))?;
    let r = Reader::open_readfile(path).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok((r, modified))
}

impl Countries {
    pub fn open(path: impl Into<PathBuf>) -> Result<Countries, String> {
        let path = path.into();
        let (r, modified) = read(&path)?;
        Ok(Countries { path, db: RwLock::new((Arc::new(r), modified)) })
    }

    /// Two letters (US, IN), or None for a private address or one the file doesn't place.
    pub fn country(&self, ip: IpAddr) -> Option<String> {
        let db = self.db.read().unwrap().0.clone();
        let code: Option<String> = db.lookup(ip).ok()?.decode_path(&path!["country", "iso_code"]).ok()?;
        code.filter(|c| c.len() == 2)
    }

    /// Reads the file again when it has changed; whether it had.
    pub fn refresh(&self) -> Result<bool, String> {
        let modified = std::fs::metadata(&self.path).and_then(|m| m.modified()).map_err(|e| format!("{}: {e}", self.path.display()))?;
        if modified == self.db.read().unwrap().1 {
            return Ok(false);
        }
        let (r, modified) = read(&self.path)?;
        *self.db.write().unwrap() = (Arc::new(r), modified);
        Ok(true)
    }

    /// Looks for a new month's file every hour, for as long as the server runs;
    /// one that can't be read leaves the last one in use.
    pub fn keep_fresh(self: Arc<Self>) {
        tokio::spawn(async move {
            loop {
                tokio::time::sleep(Duration::from_secs(3600)).await;
                match self.refresh() {
                    Ok(true) => eprintln!("country file read again: {}", self.path.display()),
                    Ok(false) => {}
                    Err(e) => eprintln!("country file: {e}"),
                }
            }
        });
    }
}

/// The address a request came from: the connection's, or behind Caddy
/// (MORPHSCREEN_TRUST_PROXY=1) the last one Caddy added to X-Forwarded-For.
pub fn address(peer: SocketAddr, headers: &HeaderMap, trust_proxy: bool) -> IpAddr {
    if trust_proxy {
        if let Some(ip) = headers.get("x-forwarded-for").and_then(|v| v.to_str().ok()).and_then(|v| v.rsplit(',').next()).and_then(|v| v.trim().parse().ok()) {
            return ip;
        }
    }
    peer.ip()
}

#[cfg(test)]
mod tests {
    use super::address;
    use axum::http::HeaderMap;

    #[test]
    fn the_forwarded_address_is_believed_only_behind_the_proxy() {
        let peer = "10.0.0.2:5000".parse().unwrap();
        let mut h = HeaderMap::new();
        h.insert("x-forwarded-for", "203.0.113.9, 49.36.1.1".parse().unwrap());
        assert_eq!(address(peer, &h, false).to_string(), "10.0.0.2", "anyone can send the header");
        assert_eq!(address(peer, &h, true).to_string(), "49.36.1.1", "the one Caddy added, not one the client wrote");
        assert_eq!(address(peer, &HeaderMap::new(), true).to_string(), "10.0.0.2");
    }
}
