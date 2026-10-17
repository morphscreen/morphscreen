//! Media URLs carry the upstream address and a signature, so the proxy only
//! fetches what we resolved: it can't be used to fetch anything else, and
//! needs no table of what was found.

use base64::engine::general_purpose::URL_SAFE_NO_PAD as B64;
use base64::Engine;
use hmac::{Hmac, Mac};
use sha2::Sha256;

type H = Hmac<Sha256>;

pub struct Signer {
    key: Vec<u8>,
}

impl Signer {
    pub fn new(key: &[u8]) -> Self {
        assert!(key.len() >= 32, "the media key needs at least 32 bytes");
        Signer { key: key.to_vec() }
    }

    fn mac(&self, data: &[u8]) -> [u8; 16] {
        let mut m = H::new_from_slice(&self.key).expect("hmac key");
        m.update(b"morphscreen-media-v1\0");
        m.update(data);
        let full = m.finalize().into_bytes();
        let mut out = [0u8; 16];
        out.copy_from_slice(&full[..16]);
        out
    }

    /// The token for an upstream URL.
    pub fn token(&self, url: &str) -> String {
        format!("{}.{}", B64.encode(url.as_bytes()), B64.encode(self.mac(url.as_bytes())))
    }

    /// The upstream URL a token stands for, if we signed it.
    pub fn open(&self, token: &str) -> Option<String> {
        let (body, sig) = token.split_once('.')?;
        let url = B64.decode(body).ok()?;
        let sig = B64.decode(sig).ok()?;
        let mut m = H::new_from_slice(&self.key).ok()?;
        m.update(b"morphscreen-media-v1\0");
        m.update(&url);
        m.verify_truncated_left(&sig).ok()?;
        if sig.len() != 16 {
            return None;
        }
        String::from_utf8(url).ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_we_signed_opens() {
        let s = Signer::new(&[7u8; 32]);
        let t = s.token("https://upload.wikimedia.org/a.jpg");
        assert_eq!(s.open(&t).as_deref(), Some("https://upload.wikimedia.org/a.jpg"));
        // Another URL with the same signature, or another key, doesn't.
        let (_, sig) = t.split_once('.').unwrap();
        assert!(s.open(&format!("{}.{sig}", B64.encode("https://evil.example/x"))).is_none());
        assert!(Signer::new(&[8u8; 32]).open(&t).is_none());
        assert!(s.open("nonsense").is_none());
    }
}
