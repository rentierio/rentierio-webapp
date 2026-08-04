//! HTTP handlers: liveness, readiness, and the catch-all 404.

use std::time::Duration;

use axum::extract::State;
use axum::response::IntoResponse;
use axum::Json;
use serde_json::json;

use crate::error::ApiError;
use crate::state::AppState;

/// A readiness check must not hang the probe if PostgreSQL is unresponsive.
const READY_CHECK_TIMEOUT: Duration = Duration::from_secs(2);

/// Liveness: confirms the HTTP process itself is running. Never touches
/// PostgreSQL — a database outage must not make this endpoint fail.
pub async fn health() -> impl IntoResponse {
    Json(json!({ "status": "ok" }))
}

/// Readiness: confirms required dependencies (currently: PostgreSQL) are
/// reachable. Returns 503 rather than falsely reporting readiness.
pub async fn ready(State(state): State<AppState>) -> Result<impl IntoResponse, ApiError> {
    match tokio::time::timeout(READY_CHECK_TIMEOUT, db::check_ready(&state.db_pool)).await {
        Ok(Ok(())) => Ok(Json(json!({ "status": "ok" }))),
        Ok(Err(err)) => {
            // `warn`, not `error`: an unavailable dependency is an expected,
            // recoverable condition that orchestrators poll for regularly —
            // logging it at `error` would make repeated probes noisy.
            tracing::warn!(error = %err, "readiness check failed: database query error");
            Err(ApiError::ServiceUnavailable)
        }
        Err(_) => {
            tracing::warn!("readiness check failed: database check timed out");
            Err(ApiError::ServiceUnavailable)
        }
    }
}

pub async fn not_found() -> ApiError {
    ApiError::NotFound
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use axum::body::{to_bytes, Body};
    use axum::http::{Request, StatusCode};
    use tower::ServiceExt;
    use url::Url;

    use super::*;
    use crate::config::{AppEnv, Config, SmtpTlsMode};
    use crate::secret::SecretString;

    fn test_config() -> Config {
        Config {
            app_env: AppEnv::Development,
            public_app_url: Url::parse("http://localhost:3000").unwrap(),
            http_host: "127.0.0.1".parse().unwrap(),
            http_port: 8080,
            database_url: test_database_url(),
            rust_log: "info".to_string(),
            smtp_host: "127.0.0.1".to_string(),
            smtp_port: 1025,
            smtp_from: "tenant-app@localhost".to_string(),
            smtp_username: None,
            smtp_password: None,
            smtp_tls_mode: SmtpTlsMode::None,
            auth_jwt_signing_key: SecretString::new(
                "test-only-signing-key-at-least-32-bytes-long".to_string(),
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

    /// The dev PostgreSQL container started via `task dev:up` (or the
    /// PostgreSQL service container in CI) is expected to be reachable at
    /// this address unless DATABASE_URL overrides it.
    fn test_database_url() -> String {
        std::env::var("DATABASE_URL").unwrap_or_else(|_| {
            "postgres://tenant_dev:tenant_dev_password@127.0.0.1:5432/tenant_dev".to_string()
        })
    }

    fn app_with_pool(pool: db::PgPool) -> axum::Router {
        let state = AppState {
            config: Arc::new(test_config()),
            db_pool: pool,
        };
        crate::build_router(state, crate::rate_limit::auth_governor_config())
    }

    async fn get(app: axum::Router, uri: &str) -> axum::response::Response {
        app.oneshot(Request::builder().uri(uri).body(Body::empty()).unwrap())
            .await
            .unwrap()
    }

    #[tokio::test]
    async fn health_returns_ok_without_touching_the_database() {
        // A pool pointed at an address nothing listens on: if `/health`
        // needed the database this test would hang or fail, proving it
        // doesn't depend on PostgreSQL at all.
        let pool = db::connect_lazy("postgres://user:pass@127.0.0.1:1/db").unwrap();
        let response = get(app_with_pool(pool), "/health").await;

        assert_eq!(response.status(), StatusCode::OK);
        let content_type = response
            .headers()
            .get(axum::http::header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .unwrap_or_default();
        assert!(content_type.starts_with("application/json"));

        let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        let json: serde_json::Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(json["status"], "ok");
    }

    #[tokio::test]
    async fn ready_returns_200_when_database_is_available() {
        let pool = db::connect_lazy(&test_database_url()).unwrap();
        let response = get(app_with_pool(pool), "/ready").await;
        assert_eq!(response.status(), StatusCode::OK);
    }

    #[tokio::test]
    async fn ready_returns_503_when_database_is_unavailable() {
        // Nothing listens on port 1. sqlx retries the connection with
        // backoff, so this resolves via READY_CHECK_TIMEOUT (~2s) rather
        // than an immediate connection-refused error — exercising the
        // timeout branch of `routes::ready`, which also maps to 503.
        let pool = db::connect_lazy("postgres://user:pass@127.0.0.1:1/db").unwrap();
        let response = get(app_with_pool(pool), "/ready").await;
        assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);

        let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        let json: serde_json::Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(json["error"]["code"], "service_unavailable");
        // Must never leak sqlx/connection internals to the client.
        let rendered = json.to_string();
        assert!(!rendered.contains("postgres://"));
        assert!(!rendered.to_lowercase().contains("sqlx"));
    }

    #[tokio::test]
    async fn unknown_routes_return_a_json_404() {
        let pool = db::connect_lazy("postgres://user:pass@127.0.0.1:1/db").unwrap();
        let response = get(app_with_pool(pool), "/nope").await;
        assert_eq!(response.status(), StatusCode::NOT_FOUND);

        let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        let json: serde_json::Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(json["error"]["code"], "not_found");
    }
}
