//! Secure random token generation and hashing.
//!
//! Two kinds of secrets are generated here, both with the same underlying
//! entropy source and hash function:
//!
//! - **Magic-link tokens**: a single random secret, sent to the user by
//!   email and submitted back as-is.
//! - **Refresh tokens**: an opaque `"<session id>.<random secret>"` string.
//!   The session id is not secret — it only locates the session row so a
//!   refresh attempt doesn't need to scan every session's hash. Only the
//!   secret half is hashed and compared.
//!
//! Only a value's SHA-256 hash is ever persisted (see `crates/db`) — this
//! module is the only place a plaintext secret and its hash exist
//! together, and only ever in memory, never logged.

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use rand::rngs::OsRng;
use rand::RngCore;
use sha2::{Digest, Sha256};
use uuid::Uuid;

/// 256 bits: comfortably unguessable for a value that is only ever
/// compared against a single stored hash (no offline brute-force surface
/// beyond that one comparison).
const SECRET_BYTES: usize = 32;

/// SHA-256 is appropriate here specifically because the input is already a
/// high-entropy random secret, not a low-entropy value like a password —
/// a slow password-hashing algorithm (bcrypt/argon2) would add no real
/// resistance to brute-forcing a 256-bit random value, only latency.
pub fn hash_token(value: &str) -> Vec<u8> {
    Sha256::digest(value.as_bytes()).to_vec()
}

fn random_secret() -> String {
    let mut bytes = [0u8; SECRET_BYTES];
    OsRng.fill_bytes(&mut bytes);
    URL_SAFE_NO_PAD.encode(bytes)
}

/// A freshly generated single-use secret (magic-link token) and the hash
/// that should be persisted for it.
///
/// Deliberately does not derive `Debug`: it holds a plaintext secret, and a
/// stray `tracing::debug!(?token)` must fail to compile rather than log it.
pub struct GeneratedToken {
    pub value: String,
    pub hash: Vec<u8>,
}

pub fn generate_magic_link_token() -> GeneratedToken {
    let value = random_secret();
    let hash = hash_token(&value);
    GeneratedToken { value, hash }
}

/// A freshly generated refresh token for a specific session: `value` is
/// the full opaque cookie value, `secret_hash` is what gets persisted on
/// the session row.
///
/// Deliberately does not derive `Debug`, for the same reason as
/// [`GeneratedToken`]: `value` contains a plaintext secret.
pub struct GeneratedRefreshToken {
    pub value: String,
    pub secret_hash: Vec<u8>,
}

pub fn generate_refresh_token(session_id: Uuid) -> GeneratedRefreshToken {
    let secret = random_secret();
    let secret_hash = hash_token(&secret);
    GeneratedRefreshToken {
        value: format!("{session_id}.{secret}"),
        secret_hash,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("malformed refresh token")]
pub struct RefreshTokenParseError;

/// Unlike `GeneratedRefreshToken`, this is safe to derive `Debug` for: it
/// carries only a session id and an already-hashed secret, never a
/// plaintext value.
#[derive(Debug)]
pub struct ParsedRefreshToken {
    pub session_id: Uuid,
    pub secret_hash: Vec<u8>,
}

/// Splits a refresh cookie's value into its session id and secret, hashing
/// the secret immediately — callers should never need to hold the raw
/// secret past this call. The error variant never carries the offending
/// input, so a caller can safely log it without risking a partial token
/// leak.
pub fn parse_refresh_token(raw: &str) -> Result<ParsedRefreshToken, RefreshTokenParseError> {
    let (id_part, secret_part) = raw.split_once('.').ok_or(RefreshTokenParseError)?;
    let session_id = Uuid::parse_str(id_part).map_err(|_| RefreshTokenParseError)?;
    if secret_part.is_empty() {
        return Err(RefreshTokenParseError);
    }

    Ok(ParsedRefreshToken {
        session_id,
        secret_hash: hash_token(secret_part),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generated_magic_link_tokens_have_full_entropy_and_are_unique() {
        let a = generate_magic_link_token();
        let b = generate_magic_link_token();

        assert_ne!(a.value, b.value);
        assert_ne!(a.hash, b.hash);

        let decoded = URL_SAFE_NO_PAD.decode(&a.value).unwrap();
        assert_eq!(decoded.len(), SECRET_BYTES);
    }

    #[test]
    fn hash_token_is_deterministic_and_sensitive_to_input() {
        let value = "some-token-value";
        assert_eq!(hash_token(value), hash_token(value));
        assert_ne!(hash_token(value), hash_token("some-token-valuex"));
        assert_eq!(hash_token(value).len(), 32);
    }

    #[test]
    fn refresh_tokens_round_trip_through_parsing() {
        let session_id = Uuid::new_v4();
        let generated = generate_refresh_token(session_id);

        let parsed = parse_refresh_token(&generated.value).unwrap();
        assert_eq!(parsed.session_id, session_id);
        assert_eq!(parsed.secret_hash, generated.secret_hash);
    }

    #[test]
    fn refresh_token_parsing_rejects_malformed_input() {
        for bad in [
            "",
            "no-dot-here",
            "not-a-uuid.secret",
            "00000000-0000-0000-0000-000000000000.",
        ] {
            assert!(
                parse_refresh_token(bad).is_err(),
                "expected {bad:?} to be rejected"
            );
        }
    }

    #[test]
    fn refresh_token_parse_error_never_echoes_the_input() {
        let err = parse_refresh_token("no-dot-here").unwrap_err();
        assert!(!err.to_string().contains("no-dot-here"));
    }

    #[test]
    fn different_secrets_for_the_same_session_hash_differently() {
        let session_id = Uuid::new_v4();
        let a = generate_refresh_token(session_id);
        let b = generate_refresh_token(session_id);
        assert_ne!(a.secret_hash, b.secret_hash);
    }
}
