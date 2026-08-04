//! Persistence layer for the tenant management application.
//!
//! This crate holds the PostgreSQL connection pool and the readiness check
//! used by the API's `/ready` endpoint. Repositories will be added as the
//! domain model is built out.

use std::time::Duration;

use sqlx::postgres::PgPoolOptions;

pub use sqlx::PgPool;

/// Create a PostgreSQL connection pool without connecting immediately.
///
/// This validates that `database_url` is a well-formed PostgreSQL connection
/// string (returning an error otherwise, which callers should treat as a
/// startup-blocking configuration error), but does not attempt a network
/// connection. Actual connections are established lazily on first use, so a
/// temporarily unreachable database does not prevent the process from
/// starting — only from reporting itself ready (see [`check_ready`]).
pub fn connect_lazy(database_url: &str) -> Result<PgPool, sqlx::Error> {
    PgPoolOptions::new()
        .max_connections(5)
        .acquire_timeout(Duration::from_secs(5))
        .connect_lazy(database_url)
}

/// Run a lightweight query to confirm the database is reachable.
///
/// Intended for readiness probes: callers should wrap this in their own
/// timeout, since a hung connection attempt should not hang the probe.
pub async fn check_ready(pool: &PgPool) -> Result<(), sqlx::Error> {
    sqlx::query("SELECT 1").execute(pool).await.map(|_| ())
}
