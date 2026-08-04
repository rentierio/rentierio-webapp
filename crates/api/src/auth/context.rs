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
use axum::http::request::Parts;
use axum::http::{header, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde_json::json;
use uuid::Uuid;

use crate::auth::jwt;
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

/// A single stable failure response for every way authentication can fail
/// (missing header, malformed header, invalid/expired/wrong-issuer/
/// wrong-audience token) — consistent with CLAUDE.md's rule that public
/// failure responses must not let a caller distinguish between reasons.
pub struct AuthRejection;

impl IntoResponse for AuthRejection {
    fn into_response(self) -> Response {
        let body = Json(json!({
            "error": {
                "code": "authentication_required",
                "message": "Authentication is required.",
            }
        }));
        (StatusCode::UNAUTHORIZED, body).into_response()
    }
}

#[axum::async_trait]
impl FromRequestParts<AppState> for AuthContext {
    type Rejection = AuthRejection;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, AuthRejection> {
        let header_value = parts
            .headers
            .get(header::AUTHORIZATION)
            .and_then(|value| value.to_str().ok())
            .ok_or(AuthRejection)?;

        let token = header_value.strip_prefix("Bearer ").ok_or(AuthRejection)?;

        let claims = jwt::validate_access_token(
            token,
            &state.config.auth_jwt_signing_key,
            &state.config.auth_jwt_issuer,
            &state.config.auth_jwt_audience,
        )
        .map_err(|_| AuthRejection)?;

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

    use axum::body::Body;
    use axum::http::{Request, StatusCode};
    use axum::routing::get;
    use axum::Router;
    use chrono::Utc;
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
