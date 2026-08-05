//! User account persistence.

use chrono::{DateTime, Utc};
use sqlx::FromRow;
use uuid::Uuid;

use crate::PgPool;

/// Mirrors the `users` table. `status` is kept as the raw database string
/// rather than `domain::user::UserStatus` here — parsing it is the caller's
/// job (see `domain::user::UserStatus::from_str`), keeping this crate a
/// thin, honest reflection of what's actually stored.
#[derive(Debug, Clone, FromRow)]
pub struct User {
    pub id: Uuid,
    pub email: String,
    pub normalized_email: String,
    pub status: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

const SELECT_COLUMNS: &str = "id, email, normalized_email, status, created_at, updated_at";

pub async fn find_by_normalized_email(
    pool: &PgPool,
    normalized_email: &str,
) -> Result<Option<User>, sqlx::Error> {
    sqlx::query_as::<_, User>(&format!(
        "SELECT {SELECT_COLUMNS} FROM users WHERE normalized_email = $1"
    ))
    .bind(normalized_email)
    .fetch_optional(pool)
    .await
}

pub async fn find_by_id(pool: &PgPool, id: Uuid) -> Result<Option<User>, sqlx::Error> {
    sqlx::query_as::<_, User>(&format!("SELECT {SELECT_COLUMNS} FROM users WHERE id = $1"))
        .bind(id)
        .fetch_optional(pool)
        .await
}

/// Idempotent provisioning: returns the existing user if one already has
/// this normalized email, otherwise creates it. `email` is stored as
/// supplied (for display/audit purposes); `normalized_email` is what every
/// lookup and the uniqueness constraint actually use.
///
/// Returns `(user, created)` so callers (the provisioning binary) can print
/// an accurate "created" vs. "already existed" message.
pub async fn find_or_create(
    pool: &PgPool,
    email: &str,
    normalized_email: &str,
) -> Result<(User, bool), sqlx::Error> {
    let inserted = sqlx::query_as::<_, User>(&format!(
        "INSERT INTO users (email, normalized_email)
         VALUES ($1, $2)
         ON CONFLICT (normalized_email) DO NOTHING
         RETURNING {SELECT_COLUMNS}"
    ))
    .bind(email)
    .bind(normalized_email)
    .fetch_optional(pool)
    .await?;

    match inserted {
        Some(user) => Ok((user, true)),
        None => {
            let existing = find_by_normalized_email(pool, normalized_email)
                .await?
                .expect("a row must exist: ON CONFLICT DO NOTHING only skips when it already does");
            Ok((existing, false))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{test_pool, unique_email};

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn find_or_create_is_idempotent() {
        let pool = test_pool().await;
        let email = unique_email("provision");

        let (first, created_first) = find_or_create(&pool, &email, &email).await.unwrap();
        assert!(created_first);
        assert_eq!(first.normalized_email, email);
        assert_eq!(first.status, "active");

        let (second, created_second) = find_or_create(&pool, &email, &email).await.unwrap();
        assert!(!created_second);
        assert_eq!(first.id, second.id);
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn find_by_normalized_email_returns_none_for_unknown_address() {
        let pool = test_pool().await;
        let result = find_by_normalized_email(&pool, &unique_email("unknown"))
            .await
            .unwrap();
        assert!(result.is_none());
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn find_by_id_round_trips_a_created_user() {
        let pool = test_pool().await;
        let email = unique_email("lookup");
        let (created, _) = find_or_create(&pool, &email, &email).await.unwrap();

        let found = find_by_id(&pool, created.id).await.unwrap().unwrap();
        assert_eq!(found.id, created.id);
        assert_eq!(found.normalized_email, email);
    }
}
