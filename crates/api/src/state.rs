//! Shared Axum application state.

use std::sync::Arc;

use db::PgPool;

use crate::config::Config;

/// State shared across all request handlers.
///
/// Kept intentionally small: only what handlers in this PR actually need.
/// New dependencies should be added here only once a concrete handler
/// requires them, not speculatively.
#[derive(Clone)]
pub struct AppState {
    pub config: Arc<Config>,
    pub db_pool: PgPool,
}
