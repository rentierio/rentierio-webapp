//! Shared test helpers for this crate's repository tests.
//!
//! Every test that uses these helpers requires a real, migrated PostgreSQL
//! instance (`task dev:up` + `task db:migrate`) and is marked `#[ignore]`
//! so `task test` (plain `cargo test --workspace`) never fails just
//! because PostgreSQL isn't running — `task test:integration` runs them
//! explicitly (`cargo test --workspace -- --ignored`).

#![cfg(test)]

use crate::PgPool;

/// Matches the credentials in `compose.dev.yml` / `.env.development.example`
/// — the same default the existing `crates/api/src/routes.rs` tests use.
pub fn test_database_url() -> String {
    std::env::var("DATABASE_URL").unwrap_or_else(|_| {
        "postgres://tenant_dev:tenant_dev_password@127.0.0.1:5432/tenant_dev".to_string()
    })
}

pub async fn test_pool() -> PgPool {
    crate::connect_lazy(&test_database_url()).expect("DATABASE_URL must be a valid Postgres URL")
}

/// A unique, obviously-fake email for a single test run — tests must never
/// collide with each other or with real data, and this crate's tests run
/// concurrently by default.
pub fn unique_email(prefix: &str) -> String {
    format!("{prefix}-{}@example.test", uuid::Uuid::new_v4())
}

/// A unique 32-byte value standing in for a real SHA-256 token hash (the
/// real hashing lives in `crates/api/src/auth/tokens.rs`, added in a later
/// commit — this crate never hashes anything itself). Exactly 32 bytes to
/// satisfy the schema's `octet_length(...) = 32` check constraints, and
/// randomized so concurrently-running tests never collide on the
/// `token_hash`/`refresh_token_hash` UNIQUE constraints.
pub fn unique_hash() -> Vec<u8> {
    let mut bytes = uuid::Uuid::new_v4().as_bytes().to_vec();
    bytes.extend_from_slice(uuid::Uuid::new_v4().as_bytes());
    bytes
}
