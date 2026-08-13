//! Persistence layer for the tenant management application.
//!
//! This crate holds the PostgreSQL connection pool, the readiness check
//! used by the API's `/ready` endpoint, and repositories for the
//! authentication/workspace schema. Repositories use plain (non-macro)
//! `sqlx::query`/`query_as` rather than `query!`/`query_as!`, so building
//! this crate never requires a live, migrated PostgreSQL instance —
//! CI's lint/build steps run before any migration step.
//!
//! `properties` and `units` are the first business repositories; `people`
//! and `rental_contracts` are the second (Phase 1b); `recurring_charges`
//! is the third (Phase 2, PR 2.2); `monthly_obligations` is the fourth
//! (Phase 2, PR 2.4); `adjustments` is the fifth (Phase 2, PR 2.5);
//! `utility_meters` is the sixth (Phase 5, PR 5.1); `payments` is the
//! seventh (Phase 3, PR 3.1); `bank_statement_imports` is the eighth
//! (Phase 3, PR 3.6) — a workspace-scoped staging table, never a
//! contract-nested one, see its own module doc comment.

use std::time::Duration;

use sqlx::postgres::PgPoolOptions;

pub use sqlx::{Error, PgPool};

pub mod account_summary;
pub mod adjustments;
pub mod bank_statement_imports;
pub mod deposits;
pub mod magic_links;
pub mod memberships;
pub mod monthly_obligations;
pub mod payment_allocations;
pub mod payment_reallocations;
pub mod payment_schedule;
pub mod payments;
pub mod people;
pub mod properties;
pub mod recurring_charges;
pub mod rental_contracts;
pub mod sessions;
#[cfg(test)]
mod test_support;
pub mod units;
pub mod users;
pub mod utility_meters;
pub mod workspaces;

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
