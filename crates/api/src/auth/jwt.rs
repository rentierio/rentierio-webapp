//! Short-lived access JWT issuing and validation.
//!
//! A symmetric HMAC algorithm (HS256) is deliberately fixed and never read
//! from the token itself — `jsonwebtoken`'s `Validation` only accepts a
//! token whose header algorithm matches what the caller explicitly
//! configured, so a forged `"alg":"none"` or `"alg":"RS256"` header is
//! rejected outright rather than dynamically trusted (`jsonwebtoken` also
//! simply has no `none` variant to accept). Claims deliberately carry no
//! email or other profile data — only opaque ids.

use chrono::{DateTime, Duration, Utc};
use jsonwebtoken::{decode, encode, Algorithm, DecodingKey, EncodingKey, Header, Validation};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::secret::SecretString;

const ALGORITHM: Algorithm = Algorithm::HS256;

/// The full set of claims encoded in an access JWT. All fields are
/// required — a token missing any of them fails to deserialize, which is
/// exactly the "reject malformed or incomplete claims" behavior CLAUDE.md
/// asks for.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct Claims {
    sub: Uuid,
    sid: Uuid,
    wid: Uuid,
    iat: i64,
    exp: i64,
    iss: String,
    aud: String,
    jti: Uuid,
}

/// The subset of an access token's claims callers outside this module
/// actually need — deliberately not the raw [`Claims`] type, so `iat`/
/// `exp`/`jti` stay this module's implementation detail.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AccessTokenClaims {
    pub user_id: Uuid,
    pub session_id: Uuid,
    pub workspace_id: Uuid,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("invalid or expired access token")]
pub struct JwtError;

/// Everything needed to issue one access token, grouped into a single
/// argument for readability (and to keep clippy's argument-count lint
/// happy) rather than eight positional parameters.
pub struct AccessTokenRequest<'a> {
    pub signing_key: &'a SecretString,
    pub issuer: &'a str,
    pub audience: &'a str,
    pub ttl_seconds: u64,
    pub claims: AccessTokenClaims,
    /// Explicit rather than read from the clock internally, so tests can
    /// construct tokens with a precise, controlled `iat`/`exp` without
    /// sleeping.
    pub now: DateTime<Utc>,
}

/// Comfortably bounds any real TTL (Config itself caps
/// `AUTH_ACCESS_TOKEN_TTL_SECONDS` at one day) while keeping the
/// `Duration`/`DateTime` arithmetic below in this function panic-free
/// regardless of what a caller outside that config path passes in.
const MAX_TTL_SECONDS: u64 = 10 * 365 * 24 * 60 * 60;

pub fn issue_access_token(request: AccessTokenRequest<'_>) -> Result<String, JwtError> {
    let ttl_seconds = request.ttl_seconds.min(MAX_TTL_SECONDS) as i64;
    let expires_at = request
        .now
        .checked_add_signed(Duration::seconds(ttl_seconds))
        .ok_or(JwtError)?;
    let claims = Claims {
        sub: request.claims.user_id,
        sid: request.claims.session_id,
        wid: request.claims.workspace_id,
        iat: request.now.timestamp(),
        exp: expires_at.timestamp(),
        iss: request.issuer.to_string(),
        aud: request.audience.to_string(),
        jti: Uuid::new_v4(),
    };

    encode(
        &Header::new(ALGORITHM),
        &claims,
        &EncodingKey::from_secret(request.signing_key.expose_secret().as_bytes()),
    )
    .map_err(|_| JwtError)
}

/// Validates an access token's signature, expiration, issuer, and
/// audience, returning its identity claims on success.
///
/// A single [`JwtError`] covers every failure mode (malformed, expired,
/// wrong signature, wrong issuer/audience, wrong algorithm) — callers must
/// not be able to distinguish these from the error alone, consistent with
/// CLAUDE.md's "public failure responses must not distinguish" rule
/// applied to authentication in general.
pub fn validate_access_token(
    token: &str,
    signing_key: &SecretString,
    issuer: &str,
    audience: &str,
) -> Result<AccessTokenClaims, JwtError> {
    let mut validation = Validation::new(ALGORITHM);
    validation.set_issuer(&[issuer]);
    validation.set_audience(&[audience]);
    validation.set_required_spec_claims(&["exp", "iss", "aud", "sub"]);

    let data = decode::<Claims>(
        token,
        &DecodingKey::from_secret(signing_key.expose_secret().as_bytes()),
        &validation,
    )
    .map_err(|_| JwtError)?;

    Ok(AccessTokenClaims {
        user_id: data.claims.sub,
        session_id: data.claims.sid,
        workspace_id: data.claims.wid,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const ISSUER: &str = "rentierio-test";
    const AUDIENCE: &str = "rentierio-test-app";

    fn signing_key(value: &str) -> SecretString {
        SecretString::new(value.to_string())
    }

    #[test]
    fn issues_and_validates_a_token_round_trip() {
        let key = signing_key("test-signing-key-at-least-32-bytes-long");
        let user_id = Uuid::new_v4();
        let session_id = Uuid::new_v4();
        let workspace_id = Uuid::new_v4();
        let now = Utc::now();

        let token = issue_access_token(AccessTokenRequest {
            signing_key: &key,
            issuer: ISSUER,
            audience: AUDIENCE,
            ttl_seconds: 900,
            claims: AccessTokenClaims {
                user_id,
                session_id,
                workspace_id,
            },
            now,
        })
        .unwrap();

        let claims = validate_access_token(&token, &key, ISSUER, AUDIENCE).unwrap();
        assert_eq!(claims.user_id, user_id);
        assert_eq!(claims.session_id, session_id);
        assert_eq!(claims.workspace_id, workspace_id);
    }

    #[test]
    fn rejects_a_token_signed_with_a_different_key() {
        let key = signing_key("test-signing-key-at-least-32-bytes-long");
        let other_key = signing_key("a-completely-different-signing-key-value");
        let token = issue_access_token(AccessTokenRequest {
            signing_key: &key,
            issuer: ISSUER,
            audience: AUDIENCE,
            ttl_seconds: 900,
            claims: AccessTokenClaims {
                user_id: Uuid::new_v4(),
                session_id: Uuid::new_v4(),
                workspace_id: Uuid::new_v4(),
            },
            now: Utc::now(),
        })
        .unwrap();

        assert!(validate_access_token(&token, &other_key, ISSUER, AUDIENCE).is_err());
    }

    #[test]
    fn rejects_a_token_with_the_wrong_issuer() {
        let key = signing_key("test-signing-key-at-least-32-bytes-long");
        let token = issue_access_token(AccessTokenRequest {
            signing_key: &key,
            issuer: "wrong-issuer",
            audience: AUDIENCE,
            ttl_seconds: 900,
            claims: AccessTokenClaims {
                user_id: Uuid::new_v4(),
                session_id: Uuid::new_v4(),
                workspace_id: Uuid::new_v4(),
            },
            now: Utc::now(),
        })
        .unwrap();

        assert!(validate_access_token(&token, &key, ISSUER, AUDIENCE).is_err());
    }

    #[test]
    fn rejects_a_token_with_the_wrong_audience() {
        let key = signing_key("test-signing-key-at-least-32-bytes-long");
        let token = issue_access_token(AccessTokenRequest {
            signing_key: &key,
            issuer: ISSUER,
            audience: "wrong-audience",
            ttl_seconds: 900,
            claims: AccessTokenClaims {
                user_id: Uuid::new_v4(),
                session_id: Uuid::new_v4(),
                workspace_id: Uuid::new_v4(),
            },
            now: Utc::now(),
        })
        .unwrap();

        assert!(validate_access_token(&token, &key, ISSUER, AUDIENCE).is_err());
    }

    #[test]
    fn rejects_an_expired_token() {
        let key = signing_key("test-signing-key-at-least-32-bytes-long");
        // Well beyond jsonwebtoken's default 60s clock-skew leeway.
        let issued_in_the_past = Utc::now() - Duration::hours(1);
        let token = issue_access_token(AccessTokenRequest {
            signing_key: &key,
            issuer: ISSUER,
            audience: AUDIENCE,
            ttl_seconds: 900,
            claims: AccessTokenClaims {
                user_id: Uuid::new_v4(),
                session_id: Uuid::new_v4(),
                workspace_id: Uuid::new_v4(),
            },
            now: issued_in_the_past,
        })
        .unwrap();

        assert!(validate_access_token(&token, &key, ISSUER, AUDIENCE).is_err());
    }

    #[test]
    fn rejects_a_malformed_token_string() {
        let key = signing_key("test-signing-key-at-least-32-bytes-long");
        assert!(validate_access_token("not-a-jwt-at-all", &key, ISSUER, AUDIENCE).is_err());
        assert!(validate_access_token("", &key, ISSUER, AUDIENCE).is_err());
    }

    /// A hand-crafted token asserting `"alg":"none"` with no signature at
    /// all — the classic JWT vulnerability. `jsonwebtoken` has no `none`
    /// algorithm variant and `Validation::new(HS256)` only accepts a
    /// header whose `alg` matches, so this must be rejected regardless of
    /// its (unsigned, attacker-controlled) payload.
    #[test]
    fn rejects_a_forged_none_algorithm_token() {
        use base64::engine::general_purpose::URL_SAFE_NO_PAD;
        use base64::Engine;

        let key = signing_key("test-signing-key-at-least-32-bytes-long");
        let header = URL_SAFE_NO_PAD.encode(r#"{"alg":"none","typ":"JWT"}"#);
        let payload = URL_SAFE_NO_PAD.encode(format!(
            r#"{{"sub":"{}","sid":"{}","wid":"{}","iat":0,"exp":9999999999,"iss":"{ISSUER}","aud":"{AUDIENCE}","jti":"{}"}}"#,
            Uuid::new_v4(),
            Uuid::new_v4(),
            Uuid::new_v4(),
            Uuid::new_v4(),
        ));
        let forged = format!("{header}.{payload}.");

        assert!(validate_access_token(&forged, &key, ISSUER, AUDIENCE).is_err());
    }

    #[test]
    fn rejects_a_token_missing_a_required_claim() {
        // Signed with the real key but missing `aud` entirely — proves
        // structural claim validation, not just signature checking.
        use jsonwebtoken::{encode, EncodingKey, Header};
        use serde_json::json;

        let key = signing_key("test-signing-key-at-least-32-bytes-long");
        let incomplete = json!({
            "sub": Uuid::new_v4(),
            "sid": Uuid::new_v4(),
            "wid": Uuid::new_v4(),
            "iat": Utc::now().timestamp(),
            "exp": (Utc::now() + Duration::minutes(15)).timestamp(),
            "iss": ISSUER,
            // "aud" deliberately omitted
            "jti": Uuid::new_v4(),
        });
        let token = encode(
            &Header::new(ALGORITHM),
            &incomplete,
            &EncodingKey::from_secret(key.expose_secret().as_bytes()),
        )
        .unwrap();

        assert!(validate_access_token(&token, &key, ISSUER, AUDIENCE).is_err());
    }

    /// Distinct from the forged `"alg":"none"` test: this token is
    /// genuinely signed (with the correct key) but under HS384, proving
    /// `Validation::new(HS256)`'s algorithm allowlist itself rejects a
    /// mismatched-but-valid signature, not just an absent one.
    #[test]
    fn rejects_a_token_signed_with_a_different_algorithm() {
        let key = signing_key("test-signing-key-at-least-32-bytes-long");
        let claims = Claims {
            sub: Uuid::new_v4(),
            sid: Uuid::new_v4(),
            wid: Uuid::new_v4(),
            iat: Utc::now().timestamp(),
            exp: (Utc::now() + Duration::minutes(15)).timestamp(),
            iss: ISSUER.to_string(),
            aud: AUDIENCE.to_string(),
            jti: Uuid::new_v4(),
        };
        let token = encode(
            &Header::new(Algorithm::HS384),
            &claims,
            &EncodingKey::from_secret(key.expose_secret().as_bytes()),
        )
        .unwrap();

        assert!(validate_access_token(&token, &key, ISSUER, AUDIENCE).is_err());
    }

    /// Distinct from the missing-`aud`-claim test: `sid` is a custom claim
    /// jsonwebtoken's spec-claims validator doesn't know about, so its
    /// enforcement relies entirely on `Claims` struct deserialization
    /// failing on the missing field.
    #[test]
    fn rejects_a_token_missing_a_custom_claim() {
        use jsonwebtoken::{encode, EncodingKey, Header};
        use serde_json::json;

        let key = signing_key("test-signing-key-at-least-32-bytes-long");
        let incomplete = json!({
            "sub": Uuid::new_v4(),
            // "sid" deliberately omitted
            "wid": Uuid::new_v4(),
            "iat": Utc::now().timestamp(),
            "exp": (Utc::now() + Duration::minutes(15)).timestamp(),
            "iss": ISSUER,
            "aud": AUDIENCE,
            "jti": Uuid::new_v4(),
        });
        let token = encode(
            &Header::new(ALGORITHM),
            &incomplete,
            &EncodingKey::from_secret(key.expose_secret().as_bytes()),
        )
        .unwrap();

        assert!(validate_access_token(&token, &key, ISSUER, AUDIENCE).is_err());
    }
}
