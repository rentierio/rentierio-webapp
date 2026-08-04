//! A minimal, stable API error type.
//!
//! Every error the API returns to a client is converted into the same JSON
//! shape via [`ApiError::into_response`]. Internal details (SQL errors,
//! paths, connection strings, stack traces) never reach the client — they
//! are logged instead, with `tracing`, for correlation with the request
//! that triggered them.

use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde_json::json;

#[derive(Debug)]
pub enum ApiError {
    /// A required dependency (currently: PostgreSQL) is not reachable.
    ServiceUnavailable,
    /// No route matched the request.
    NotFound,
}

impl ApiError {
    fn status(&self) -> StatusCode {
        match self {
            ApiError::ServiceUnavailable => StatusCode::SERVICE_UNAVAILABLE,
            ApiError::NotFound => StatusCode::NOT_FOUND,
        }
    }

    fn code(&self) -> &'static str {
        match self {
            ApiError::ServiceUnavailable => "service_unavailable",
            ApiError::NotFound => "not_found",
        }
    }

    fn message(&self) -> &'static str {
        match self {
            ApiError::ServiceUnavailable => "The service is temporarily unavailable.",
            ApiError::NotFound => "The requested resource was not found.",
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
        for err in [ApiError::ServiceUnavailable, ApiError::NotFound] {
            let message = err.message();
            for forbidden in ["sqlx", "SELECT", "panic", "/home", "postgres://"] {
                assert!(
                    !message.to_lowercase().contains(&forbidden.to_lowercase()),
                    "message {message:?} unexpectedly mentions {forbidden:?}"
                );
            }
        }
    }
}
