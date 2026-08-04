//! Magic-link token persistence.
//!
//! Only a token's SHA-256 hash is ever stored (see
//! `crates/api/src/auth/tokens.rs` for generation/hashing) — this module
//! never sees or stores a plaintext token.

use chrono::{DateTime, Utc};
use uuid::Uuid;

use crate::PgPool;

/// Creates a magic-link token unless the user requested one too recently.
///
/// Both checks — "not in cooldown" and "insert" — happen in one statement
/// so the cooldown is enforced by PostgreSQL itself (per CLAUDE.md) rather
/// than by a separate read-then-write race in application code. Returns
/// the new token's id, or `None` if the cooldown is still active (in which
/// case the caller must not send an email).
pub async fn create_if_not_in_cooldown(
    pool: &PgPool,
    user_id: Uuid,
    token_hash: &[u8],
    expires_at: DateTime<Utc>,
    cooldown_cutoff: DateTime<Utc>,
) -> Result<Option<Uuid>, sqlx::Error> {
    let row: Option<(Uuid,)> = sqlx::query_as(
        "INSERT INTO magic_link_tokens (user_id, token_hash, expires_at)
         SELECT $1, $2, $3
         WHERE NOT EXISTS (
             SELECT 1 FROM magic_link_tokens
             WHERE user_id = $1 AND created_at > $4
         )
         RETURNING id",
    )
    .bind(user_id)
    .bind(token_hash)
    .bind(expires_at)
    .bind(cooldown_cutoff)
    .fetch_optional(pool)
    .await?;

    Ok(row.map(|(id,)| id))
}

/// Atomically marks a token used if — and only if — it exists, is unused,
/// and is unexpired, returning the token owner's user id on success.
///
/// This single `UPDATE ... WHERE used_at IS NULL AND expires_at > $now
/// RETURNING` is what makes the token single-use: PostgreSQL's row locking
/// means two concurrent calls with the same hash can never both succeed —
/// whichever commits first flips `used_at`, so the second's `WHERE` no
/// longer matches once it re-reads the row.
pub async fn mark_used_if_valid(
    pool: &PgPool,
    token_hash: &[u8],
    now: DateTime<Utc>,
) -> Result<Option<Uuid>, sqlx::Error> {
    let row: Option<(Uuid,)> = sqlx::query_as(
        "UPDATE magic_link_tokens
         SET used_at = $2
         WHERE token_hash = $1 AND used_at IS NULL AND expires_at > $2
         RETURNING user_id",
    )
    .bind(token_hash)
    .bind(now)
    .fetch_optional(pool)
    .await?;

    Ok(row.map(|(user_id,)| user_id))
}

#[cfg(test)]
mod tests {
    use chrono::Duration;

    use super::*;
    use crate::test_support::{test_pool, unique_email, unique_hash};
    use crate::{users, PgPool};

    async fn new_user(pool: &PgPool, prefix: &str) -> Uuid {
        let email = unique_email(prefix);
        users::find_or_create(pool, &email, &email)
            .await
            .unwrap()
            .0
            .id
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn creates_a_token_and_then_enforces_the_cooldown() {
        let pool = test_pool().await;
        let user_id = new_user(&pool, "cooldown").await;
        let now = Utc::now();

        let first = create_if_not_in_cooldown(
            &pool,
            user_id,
            &unique_hash(),
            now + Duration::minutes(15),
            now - Duration::seconds(60),
        )
        .await
        .unwrap();
        assert!(first.is_some());

        // Same cooldown window (created within the last 60s) must reject a
        // second request.
        let second = create_if_not_in_cooldown(
            &pool,
            user_id,
            &unique_hash(),
            now + Duration::minutes(15),
            now - Duration::seconds(60),
        )
        .await
        .unwrap();
        assert!(
            second.is_none(),
            "expected the cooldown to reject a second request"
        );

        // A cutoff at (or after) the current instant means "nothing created
        // before this call counts as within cooldown" — the existing
        // token's created_at is necessarily earlier than a cutoff captured
        // just now, so it no longer blocks. This proves the cutoff is a
        // real parameter the caller controls, not a hardcoded policy —
        // waiting out a real cooldown isn't something a fast test should
        // rely on wall-clock sleep for.
        let third = create_if_not_in_cooldown(
            &pool,
            user_id,
            &unique_hash(),
            now + Duration::minutes(15),
            Utc::now(),
        )
        .await
        .unwrap();
        assert!(third.is_some());
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn marks_a_valid_token_used_exactly_once() {
        let pool = test_pool().await;
        let user_id = new_user(&pool, "single-use").await;
        let now = Utc::now();
        let hash = unique_hash();

        create_if_not_in_cooldown(&pool, user_id, &hash, now + Duration::minutes(15), now)
            .await
            .unwrap()
            .expect("cooldown should not block the first request in a fresh test");

        let first_use = mark_used_if_valid(&pool, &hash, now).await.unwrap();
        assert_eq!(first_use, Some(user_id));

        let second_use = mark_used_if_valid(&pool, &hash, now).await.unwrap();
        assert_eq!(second_use, None, "a used token must not be usable again");
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn rejects_an_expired_token() {
        let pool = test_pool().await;
        let user_id = new_user(&pool, "expired").await;
        let now = Utc::now();
        let hash = unique_hash();

        create_if_not_in_cooldown(&pool, user_id, &hash, now - Duration::seconds(1), now)
            .await
            .unwrap()
            .expect("cooldown should not block the first request in a fresh test");

        let outcome = mark_used_if_valid(&pool, &hash, now).await.unwrap();
        assert_eq!(outcome, None);
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn rejects_an_unknown_token_hash() {
        let pool = test_pool().await;
        let outcome = mark_used_if_valid(&pool, &unique_hash(), Utc::now())
            .await
            .unwrap();
        assert_eq!(outcome, None);
    }
}
