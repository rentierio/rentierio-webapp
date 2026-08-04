//! Authentication context: a typed Axum extractor exposing the
//! authenticated identity to handlers.
//!
//! This extractor only validates the access JWT itself (signature,
//! expiration, issuer, audience) — it never touches the database. Handlers
//! that need up-to-date freshness guarantees (e.g. "is this user still
//! active, is this membership still valid" — see `GET /auth/me`) perform
//! that check themselves; baking a database round-trip into every
//! authenticated request would defeat the point of a short-lived,
//! self-contained access token.

use axum::extract::FromRequestParts;
use axum::http::header;
use axum::http::request::Parts;
use uuid::Uuid;

use crate::auth::jwt;
use crate::error::ApiError;
use crate::state::AppState;

/// The authenticated identity backing the current request: user, session,
/// and workspace — exactly the three ids CLAUDE.md requires the
/// authenticated context to carry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AuthContext {
    pub user_id: Uuid,
    pub session_id: Uuid,
    pub workspace_id: Uuid,
}

#[axum::async_trait]
impl FromRequestParts<AppState> for AuthContext {
    // A single stable failure response (`ApiError::AuthenticationRequired`,
    // HTTP 401) for every way authentication can fail — missing header,
    // malformed header, invalid/expired/wrong-issuer/wrong-audience token —
    // consistent with CLAUDE.md's rule that public failure responses must
    // not let a caller distinguish between reasons.
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, ApiError> {
        let header_value = parts
            .headers
            .get(header::AUTHORIZATION)
            .and_then(|value| value.to_str().ok())
            .ok_or(ApiError::AuthenticationRequired)?;

        // Case-insensitive per RFC 7235 §2.1 ("bearer", "Bearer", "BEARER"
        // are all the same auth-scheme) — this app only ever sends the
        // canonical casing itself, but a case-sensitive check here would be
        // an undocumented interop trap for any other conforming client.
        // "Bearer " is 7 ASCII bytes, so slicing at that byte offset can
        // never land mid-character.
        const SCHEME_PREFIX: &str = "Bearer ";
        let token = header_value
            .get(..SCHEME_PREFIX.len())
            .filter(|prefix| prefix.eq_ignore_ascii_case(SCHEME_PREFIX))
            .map(|_| &header_value[SCHEME_PREFIX.len()..])
            .ok_or(ApiError::AuthenticationRequired)?;

        let claims = jwt::validate_access_token(
            token,
            &state.config.auth_jwt_signing_key,
            &state.config.auth_jwt_issuer,
            &state.config.auth_jwt_audience,
        )
        .map_err(|_| ApiError::AuthenticationRequired)?;

        Ok(AuthContext {
            user_id: claims.user_id,
            session_id: claims.session_id,
            workspace_id: claims.workspace_id,
        })
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use axum::body::{to_bytes, Body};
    use axum::http::{Request, StatusCode};
    use axum::routing::get;
    use axum::{Json, Router};
    use chrono::Utc;
    use serde_json::json;
    use tower::ServiceExt;
    use url::Url;

    use super::*;
    use crate::auth::jwt::{issue_access_token, AccessTokenClaims, AccessTokenRequest};
    use crate::config::{AppEnv, Config, SmtpTlsMode};
    use crate::secret::SecretString;

    fn test_config() -> Config {
        Config {
            app_env: AppEnv::Development,
            public_app_url: Url::parse("http://localhost:3000").unwrap(),
            http_host: "127.0.0.1".parse().unwrap(),
            http_port: 8080,
            database_url: "postgres://user:pass@127.0.0.1:1/db".to_string(),
            rust_log: "info".to_string(),
            smtp_host: "127.0.0.1".to_string(),
            smtp_port: 1025,
            smtp_from: "tenant-app@localhost".to_string(),
            smtp_username: None,
            smtp_password: None,
            smtp_tls_mode: SmtpTlsMode::None,
            auth_jwt_signing_key: SecretString::new(
                "test-signing-key-at-least-32-bytes-long".into(),
            ),
            auth_jwt_issuer: "rentierio-test".to_string(),
            auth_jwt_audience: "rentierio-test".to_string(),
            auth_access_token_ttl_seconds: 900,
            auth_magic_link_ttl_seconds: 900,
            auth_magic_link_cooldown_seconds: 60,
            auth_refresh_session_ttl_days: 60,
            auth_refresh_cookie_name: "rentierio_refresh".to_string(),
            auth_cookie_secure: false,
            auth_cookie_domain: None,
        }
    }

    fn test_state() -> AppState {
        AppState {
            config: Arc::new(test_config()),
            db_pool: db::connect_lazy("postgres://user:pass@127.0.0.1:1/db").unwrap(),
        }
    }

    async fn protected_handler(ctx: AuthContext) -> Json<serde_json::Value> {
        Json(json!({
            "user_id": ctx.user_id,
            "session_id": ctx.session_id,
            "workspace_id": ctx.workspace_id,
        }))
    }

    fn test_router() -> Router {
        Router::new()
            .route("/protected", get(protected_handler))
            .with_state(test_state())
    }

    fn valid_token(config: &Config) -> String {
        issue_access_token(AccessTokenRequest {
            signing_key: &config.auth_jwt_signing_key,
            issuer: &config.auth_jwt_issuer,
            audience: &config.auth_jwt_audience,
            ttl_seconds: config.auth_access_token_ttl_seconds,
            claims: AccessTokenClaims {
                user_id: Uuid::new_v4(),
                session_id: Uuid::new_v4(),
                workspace_id: Uuid::new_v4(),
            },
            now: Utc::now(),
        })
        .unwrap()
    }

    #[tokio::test]
    async fn accepts_a_request_with_a_valid_bearer_token() {
        let config = test_config();
        let token = valid_token(&config);

        let response = test_router()
            .oneshot(
                Request::builder()
                    .uri("/protected")
                    .header(header::AUTHORIZATION, format!("Bearer {token}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::OK);
    }

    #[tokio::test]
    async fn accepted_response_reflects_the_actual_token_claims() {
        // Regression guard against a field-swap bug in the sub/sid/wid ->
        // user_id/session_id/workspace_id mapping.
        let config = test_config();
        let user_id = Uuid::new_v4();
        let session_id = Uuid::new_v4();
        let workspace_id = Uuid::new_v4();
        let token = issue_access_token(AccessTokenRequest {
            signing_key: &config.auth_jwt_signing_key,
            issuer: &config.auth_jwt_issuer,
            audience: &config.auth_jwt_audience,
            ttl_seconds: config.auth_access_token_ttl_seconds,
            claims: AccessTokenClaims {
                user_id,
                session_id,
                workspace_id,
            },
            now: Utc::now(),
        })
        .unwrap();

        let response = test_router()
            .oneshot(
                Request::builder()
                    .uri("/protected")
                    .header(header::AUTHORIZATION, format!("Bearer {token}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();

        let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        let json: serde_json::Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(json["user_id"], user_id.to_string());
        assert_eq!(json["session_id"], session_id.to_string());
        assert_eq!(json["workspace_id"], workspace_id.to_string());
    }

    #[tokio::test]
    async fn accepts_a_lowercase_bearer_scheme() {
        // RFC 7235 §2.1: the auth-scheme name is case-insensitive.
        let config = test_config();
        let token = valid_token(&config);

        let response = test_router()
            .oneshot(
                Request::builder()
                    .uri("/protected")
                    .header(header::AUTHORIZATION, format!("bearer {token}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::OK);
    }

    #[tokio::test]
    async fn rejects_a_request_with_no_authorization_header() {
        let response = test_router()
            .oneshot(
                Request::builder()
                    .uri("/protected")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::UNAUTHORIZED);

        let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        let json: serde_json::Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(json["error"]["code"], "authentication_required");
    }

    #[tokio::test]
    async fn rejects_a_non_bearer_authorization_header() {
        let response = test_router()
            .oneshot(
                Request::builder()
                    .uri("/protected")
                    .header(header::AUTHORIZATION, "Basic dXNlcjpwYXNz")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    }

    #[tokio::test]
    async fn rejects_a_malformed_bearer_token() {
        let response = test_router()
            .oneshot(
                Request::builder()
                    .uri("/protected")
                    .header(header::AUTHORIZATION, "Bearer not-a-real-token")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    }

    #[tokio::test]
    async fn rejects_a_token_signed_with_a_different_key() {
        let mut other_config = test_config();
        other_config.auth_jwt_signing_key =
            SecretString::new("a-totally-different-signing-key-value".to_string());
        let token = valid_token(&other_config);

        let response = test_router()
            .oneshot(
                Request::builder()
                    .uri("/protected")
                    .header(header::AUTHORIZATION, format!("Bearer {token}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    }
}
