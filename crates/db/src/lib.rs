//! Persistence layer for the tenant management application.
//!
//! This crate will hold the PostgreSQL connection pool, migrations runner,
//! and repository implementations backing the `domain` crate's types.
//!
//! Intentionally minimal for now: only a connection pool helper exists.
//! Repositories will be added as the domain model is built out.

use sqlx::postgres::{PgPool, PgPoolOptions};

/// Create a PostgreSQL connection pool from a database URL.
pub async fn connect(database_url: &str) -> Result<PgPool, sqlx::Error> {
    PgPoolOptions::new()
        .max_connections(5)
        .connect(database_url)
        .await
}
