//! PKCE (RFC 7636, S256) and the `state` check for a browser sign-in.
//!
//! Each sign-in makes a fresh verifier and state from the OS's random source
//! (through `uuid` v4). The browser only ever sees the challenge; the verifier
//! goes with the code exchange, so a code caught on the way back is useless
//! without it. The callback is only taken when its `state` matches.

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use sha2::{Digest, Sha256};

/// A fresh code verifier: two v4 UUIDs as hex, 64 characters (244 random
/// bits), inside RFC 7636's 43 to 128 unreserved characters.
pub fn new_verifier() -> String {
    format!(
        "{}{}",
        uuid::Uuid::new_v4().simple(),
        uuid::Uuid::new_v4().simple()
    )
}

/// The S256 challenge for a verifier: base64url, no padding, of its SHA-256.
pub fn challenge_s256(verifier: &str) -> String {
    URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()))
}

/// A fresh random `state` for one sign-in (122 random bits).
pub fn new_state() -> String {
    uuid::Uuid::new_v4().simple().to_string()
}

/// Equal without stopping at the first differing byte.
pub fn same_secret(a: &str, b: &str) -> bool {
    a.len() == b.len()
        && a.bytes()
            .zip(b.bytes())
            .fold(0u8, |diff, (x, y)| diff | (x ^ y))
            == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_challenge_matches_rfc_7636_appendix_b() {
        assert_eq!(
            challenge_s256("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk"),
            "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
        );
    }

    #[test]
    fn verifiers_and_states_are_fresh_and_well_formed() {
        let (a, b) = (new_verifier(), new_verifier());
        assert_eq!(a.len(), 64);
        assert_ne!(a, b);
        assert!(a.chars().all(|c| c.is_ascii_alphanumeric()));
        assert_ne!(new_state(), new_state());
        assert_eq!(new_state().len(), 32);
    }

    #[test]
    fn same_secret_needs_every_byte() {
        assert!(same_secret("abc", "abc"));
        assert!(!same_secret("abc", "abd"));
        assert!(!same_secret("abc", "abcd"));
        assert!(!same_secret("", "a"));
    }
}
