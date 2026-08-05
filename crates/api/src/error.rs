//! A minimal, stable API error type.
//!
//! Every error the API returns to a client is converted into the same JSON
//! shape via [`ApiError::into_response`]. Internal details (SQL errors,
//! paths, connection strings, stack traces) never reach the client — they
//! are logged instead, with `tracing`, for correlation with the request
//! that triggered them.

use axum::extract::{FromRequest, Request};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::de::DeserializeOwned;
use serde_json::json;

#[derive(Debug)]
pub enum ApiError {
    /// A required dependency (currently: PostgreSQL) is not reachable.
    ServiceUnavailable,
    /// No route matched the request.
    NotFound,
    /// A single stable response for every authentication failure mode
    /// (missing/malformed/expired/invalid-signature access token, magic-link
    /// token invalid/expired/already-used, wrong signing key) — callers must
    /// never be able to distinguish these from the response alone.
    InvalidCredentials,
    /// No `Authorization: Bearer` token was presented at all.
    AuthenticationRequired,
    /// A refresh session is missing, expired, revoked, or failed replay
    /// detection.
    SessionExpired,
    /// The request body was structurally invalid (missing/malformed
    /// required fields) — distinct from authentication failures, since it
    /// carries no information about account existence.
    InvalidRequest,
}

impl ApiError {
    fn status(&self) -> StatusCode {
        match self {
            ApiError::ServiceUnavailable => StatusCode::SERVICE_UNAVAILABLE,
            ApiError::NotFound => StatusCode::NOT_FOUND,
            ApiError::InvalidCredentials
            | ApiError::AuthenticationRequired
            | ApiError::SessionExpired => StatusCode::UNAUTHORIZED,
            ApiError::InvalidRequest => StatusCode::BAD_REQUEST,
        }
    }

    fn code(&self) -> &'static str {
        match self {
            ApiError::ServiceUnavailable => "service_unavailable",
            ApiError::NotFound => "not_found",
            ApiError::InvalidCredentials => "invalid_credentials",
            ApiError::AuthenticationRequired => "authentication_required",
            ApiError::SessionExpired => "session_expired",
            ApiError::InvalidRequest => "invalid_request",
        }
    }

    fn message(&self) -> &'static str {
        match self {
            ApiError::ServiceUnavailable => "The service is temporarily unavailable.",
            ApiError::NotFound => "The requested resource was not found.",
            ApiError::InvalidCredentials => "The provided credentials are invalid or have expired.",
            ApiError::AuthenticationRequired => "Authentication is required.",
            ApiError::SessionExpired => "The session is no longer valid.",
            ApiError::InvalidRequest => "The request is invalid.",
        }
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let body = Json(json!({
            "error": {
                "code": self.code(),
                "message": self.message(),
            }
        }));
        (self.status(), body).into_response()
    }
}

/// A drop-in replacement for `axum::Json` as a request extractor whose
/// rejection is this crate's stable `{"error":{...}}` shape
/// (`ApiError::InvalidRequest`) instead of axum's default plain-text
/// rejection body — every other error this API returns already uses that
/// shape, so a malformed request body shouldn't be the one exception.
pub struct AppJson<T>(pub T);

#[axum::async_trait]
impl<T, S> FromRequest<S> for AppJson<T>
where
    T: DeserializeOwned,
    S: Send + Sync,
{
    type Rejection = ApiError;

    async fn from_request(req: Request, state: &S) -> Result<Self, Self::Rejection> {
        let Json(value) = Json::<T>::from_request(req, state)
            .await
            .map_err(|_| ApiError::InvalidRequest)?;
        Ok(AppJson(value))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::to_bytes;

    #[tokio::test]
    async fn service_unavailable_maps_to_503_with_stable_body() {
        let response = ApiError::ServiceUnavailable.into_response();
        assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);

        let content_type = response
            .headers()
            .get(axum::http::header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .unwrap_or_default();
        assert!(content_type.starts_with("application/json"));

        let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        let json: serde_json::Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(json["error"]["code"], "service_unavailable");
        assert_eq!(
            json["error"]["message"],
            "The service is temporarily unavailable."
        );
    }

    #[tokio::test]
    async fn not_found_maps_to_404_with_stable_body() {
        let response = ApiError::NotFound.into_response();
        assert_eq!(response.status(), StatusCode::NOT_FOUND);

        let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        let json: serde_json::Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(json["error"]["code"], "not_found");
    }

    #[test]
    fn error_bodies_never_disclose_internal_details() {
        for err in [
            ApiError::ServiceUnavailable,
            ApiError::NotFound,
            ApiError::InvalidCredentials,
            ApiError::AuthenticationRequired,
            ApiError::SessionExpired,
            ApiError::InvalidRequest,
        ] {
            let message = err.message();
            for forbidden in ["sqlx", "SELECT", "panic", "/home", "postgres://"] {
                assert!(
                    !message.to_lowercase().contains(&forbidden.to_lowercase()),
                    "message {message:?} unexpectedly mentions {forbidden:?}"
                );
            }
        }
    }

    #[tokio::test]
    async fn every_authentication_failure_maps_to_401_with_a_stable_code() {
        for (err, expected_code) in [
            (ApiError::InvalidCredentials, "invalid_credentials"),
            (ApiError::AuthenticationRequired, "authentication_required"),
            (ApiError::SessionExpired, "session_expired"),
        ] {
            let response = err.into_response();
            assert_eq!(response.status(), StatusCode::UNAUTHORIZED);

            let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
            let json: serde_json::Value = serde_json::from_slice(&body).unwrap();
            assert_eq!(json["error"]["code"], expected_code);
        }
    }

    #[tokio::test]
    async fn invalid_request_maps_to_400() {
        let response = ApiError::InvalidRequest.into_response();
        assert_eq!(response.status(), StatusCode::BAD_REQUEST);

        let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        let json: serde_json::Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(json["error"]["code"], "invalid_request");
    }

    #[tokio::test]
    async fn app_json_rejects_malformed_bodies_with_the_stable_error_shape() {
        use axum::body::Body;
        use axum::http::{header, Request};
        use axum::routing::post;
        use axum::Router;
        use tower::ServiceExt;

        #[derive(serde::Deserialize)]
        struct Body_ {
            #[allow(dead_code)]
            email: String,
        }

        async fn handler(AppJson(_body): AppJson<Body_>) -> StatusCode {
            StatusCode::OK
        }

        let app = Router::new().route("/echo", post(handler));
        let response = app
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/echo")
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from("not valid json"))
                    .unwrap(),
            )
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
        let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        let json: serde_json::Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(json["error"]["code"], "invalid_request");
    }
}
