//! Time-based one-time codes (RFC 6238): the admin's second factor (V2).
//! Six digits, a 30-second step, HMAC-SHA1, as every authenticator app
//! reads an otpauth:// address.

use hmac::{Hmac, Mac};
use sha1::Sha1;

pub const STEP: u64 = 30;

/// The code for a time step.
pub fn code(secret: &[u8], step: u64) -> String {
    let mut mac = Hmac::<Sha1>::new_from_slice(secret).expect("any key length");
    mac.update(&step.to_be_bytes());
    let h = mac.finalize().into_bytes();
    let o = (h[19] & 0x0f) as usize;
    let n = u32::from_be_bytes([h[o] & 0x7f, h[o + 1], h[o + 2], h[o + 3]]) % 1_000_000;
    format!("{n:06}")
}

/// The time step a code is for, when it's one of the current step's or a
/// neighbour's (a clock a little off) and later than `last`, the step last used.
pub fn check(secret: &[u8], given: &str, now: u64, last: Option<u64>) -> Option<u64> {
    let given: String = given.chars().filter(|c| !c.is_whitespace()).collect();
    if given.len() != 6 || !given.bytes().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let at = now / STEP;
    [at.saturating_sub(1), at, at + 1].into_iter().filter(|s| last.is_none_or(|l| *s > l)).find(|s| code(secret, *s) == given)
}

/// RFC 4648 base32, unpadded: how a secret goes into an otpauth:// address.
pub fn base32(b: &[u8]) -> String {
    const A: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ234567";
    let mut out = String::new();
    for chunk in b.chunks(5) {
        let mut buf = [0u8; 5];
        buf[..chunk.len()].copy_from_slice(chunk);
        let n = u64::from_be_bytes([0, 0, 0, buf[0], buf[1], buf[2], buf[3], buf[4]]);
        let chars = (chunk.len() * 8).div_ceil(5);
        for i in 0..chars {
            out.push(A[((n >> (35 - i * 5)) & 31) as usize] as char);
        }
    }
    out
}

/// The address an authenticator app reads, as text or a QR code.
pub fn uri(secret: &[u8], email: &str) -> String {
    let label: String = email.chars().filter(|c| c.is_ascii_alphanumeric() || "@.-_+".contains(*c)).collect();
    format!("otpauth://totp/MorphScreen:{label}?secret={}&issuer=MorphScreen&digits=6&period=30", base32(secret))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// RFC 6238's SHA-1 vectors, their last six digits.
    #[test]
    fn the_rfcs_own_codes() {
        let secret = b"12345678901234567890";
        for (t, want) in [(59u64, "287082"), (1_111_111_109, "081804"), (1_111_111_111, "050471"), (1_234_567_890, "005924"), (2_000_000_000, "279037")] {
            assert_eq!(code(secret, t / STEP), want, "at {t}");
        }
    }

    #[test]
    fn a_code_works_once_and_only_near_its_time() {
        let s = b"12345678901234567890";
        let now = 1_111_111_111;
        let c = code(s, now / STEP);
        assert_eq!(check(s, &c, now, None), Some(now / STEP));
        assert_eq!(check(s, &c, now, Some(now / STEP)), None, "not twice");
        assert_eq!(check(s, &code(s, now / STEP - 1), now, None), Some(now / STEP - 1), "a clock a step behind");
        assert_eq!(check(s, &code(s, now / STEP - 2), now, None), None, "a minute old");
        assert_eq!(check(s, "12 34 5", now, None), None);
        assert_eq!(check(s, &format!("{} {}", &c[..3], &c[3..]), now, None), Some(now / STEP), "spaces as apps show them");
    }

    #[test]
    fn base32_as_rfc_4648_has_it() {
        for (b, want) in [(&b""[..], ""), (b"f", "MY"), (b"fo", "MZXQ"), (b"foo", "MZXW6"), (b"foob", "MZXW6YQ"), (b"fooba", "MZXW6YTB"), (b"foobar", "MZXW6YTBOI")] {
            assert_eq!(base32(b), want);
        }
        assert!(uri(b"12345678901234567890", "a.b+c@x.org").starts_with("otpauth://totp/MorphScreen:a.b+c@x.org?secret=GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ&issuer=MorphScreen"));
    }
}
