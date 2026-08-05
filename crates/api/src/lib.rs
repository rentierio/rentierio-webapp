//! HTTP entrypoint library for the tenant management application.
//!
//! Router construction lives here, separate from `main.rs`'s process
//! startup sequence, so it can be exercised directly in tests without
//! binding a real TCP listener.

pub mod auth;
pub mod config;
pub mod error;
pub mod properties;
pub mod rate_limit;
pub mod routes;
pub mod secret;
pub mod state;
pub mod telemetry;

use std::sync::Arc;

use axum::http::HeaderName;
use axum::routing::{get, post};
use axum::Router;
use tower_governor::GovernorLayer;
use tower_http::request_id::{MakeRequestUuid, PropagateRequestIdLayer, SetRequestIdLayer};
use tower_http::trace::{DefaultOnFailure, DefaultOnResponse, TraceLayer};
use tracing::Level;

use auth::routes as auth_routes;
use properties::routes as properties_routes;
use rate_limit::AuthGovernorConfig;
use state::AppState;

const REQUEST_ID_HEADER: &str = "x-request-id";

/// Build the application router: routes, state, and cross-cutting HTTP
/// middleware (request ID generation/propagation, request tracing).
///
/// `auth_governor_config` is accepted rather than built internally so a
/// caller that also wants to run the rate limiter's periodic cleanup task
/// (see `rate_limit::auth_governor_config`'s doc comment) can share the
/// exact same instance with it — `main.rs` does; tests that don't care
/// about cleanup just build a fresh one per call.
pub fn build_router(state: AppState, auth_governor_config: Arc<AuthGovernorConfig>) -> Router {
    let request_id_header = HeaderName::from_static(REQUEST_ID_HEADER);

    // Rate limiting is scoped to /auth/* specifically (not /health or
    // /ready, which orchestrators poll frequently and aren't
    // credential-stuffing/token-guessing targets).
    let auth_router = Router::new()
        .route(
            "/auth/magic-link/request",
            post(auth_routes::request_magic_link),
        )
        .route(
            "/auth/magic-link/verify",
            post(auth_routes::verify_magic_link),
        )
        .route("/auth/refresh", post(auth_routes::refresh))
        .route("/auth/logout", post(auth_routes::logout))
        .route("/auth/me", get(auth_routes::me))
        .layer(GovernorLayer {
            config: auth_governor_config,
        });

    // Workspace-scoped business routes. Every handler takes `AuthContext`
    // and constrains its `db` calls to `ctx.workspace_id` — see
    // `properties`'s module doc comment. Not behind the auth rate limiter:
    // that's scoped to credential/token-guessing surfaces specifically.
    let properties_router = Router::new()
        .route(
            "/properties",
            get(properties_routes::list_properties).post(properties_routes::create_property),
        )
        .route(
            "/properties/:property_id",
            get(properties_routes::get_property).patch(properties_routes::update_property),
        )
        .route(
            "/properties/:property_id/archive",
            post(properties_routes::archive_property),
        )
        .route(
            "/properties/:property_id/units",
            get(properties_routes::list_units).post(properties_routes::create_unit),
        )
        .route(
            "/units/:unit_id",
            get(properties_routes::get_unit).patch(properties_routes::update_unit),
        )
        .route(
            "/units/:unit_id/archive",
            post(properties_routes::archive_unit),
        );

    Router::new()
        .route("/health", get(routes::health))
        .route("/ready", get(routes::ready))
        .merge(auth_router)
        .merge(properties_router)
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
