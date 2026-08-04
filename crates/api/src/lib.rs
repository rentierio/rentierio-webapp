//! HTTP entrypoint library for the tenant management application.
//!
//! Router construction lives here, separate from `main.rs`'s process
//! startup sequence, so it can be exercised directly in tests without
//! binding a real TCP listener.

pub mod auth;
pub mod config;
pub mod error;
pub mod routes;
pub mod secret;
pub mod state;
pub mod telemetry;

use axum::http::HeaderName;
use axum::routing::get;
use axum::Router;
use tower_http::request_id::{MakeRequestUuid, PropagateRequestIdLayer, SetRequestIdLayer};
use tower_http::trace::{DefaultOnFailure, DefaultOnResponse, TraceLayer};
use tracing::Level;

use state::AppState;

const REQUEST_ID_HEADER: &str = "x-request-id";

/// Build the application router: routes, state, and cross-cutting HTTP
/// middleware (request ID generation/propagation, request tracing).
pub fn build_router(state: AppState) -> Router {
    let request_id_header = HeaderName::from_static(REQUEST_ID_HEADER);

    Router::new()
        .route("/health", get(routes::health))
        .route("/ready", get(routes::ready))
        .fallback(routes::not_found)
        .with_state(state)
        // Layers are applied outermost-last: `SetRequestIdLayer` must see
        // the request first (so the ID exists before the trace span is
        // created), and `PropagateRequestIdLayer` copies that ID onto the
        // outgoing response.
        .layer(PropagateRequestIdLayer::new(request_id_header.clone()))
        .layer(
            TraceLayer::new_for_http()
                .make_span_with(move |request: &axum::http::Request<_>| {
                    let request_id = request
                        .headers()
                        .get(REQUEST_ID_HEADER)
                        .and_then(|value| value.to_str().ok())
                        .unwrap_or("unknown")
                        .to_string();
                    tracing::info_span!(
                        "http_request",
                        method = %request.method(),
                        path = %request.uri().path(),
                        request_id = %request_id,
                    )
                })
                .on_response(DefaultOnResponse::new().level(Level::INFO))
                // `WARN`, not the default `ERROR`: a 503 from `/ready` is an
                // expected, recoverable condition that orchestrators poll
                // for repeatedly, not an unexpected failure worth paging on.
                .on_failure(DefaultOnFailure::new().level(Level::WARN)),
        )
        .layer(SetRequestIdLayer::new(request_id_header, MakeRequestUuid))
}
