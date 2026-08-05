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
/// The "not in cooldown" check and the insert happen in the same
/// transaction, serialized per user by a transaction-scoped advisory
/// lock: without it, two truly simultaneous requests for the same user
/// each evaluate `WHERE NOT EXISTS` against a snapshot that doesn't yet
/// see the other's uncommitted insert, so both could succeed and bypass
/// the cooldown entirely (e.g. email-bombing a known user). The lock
/// forces the second request to wait for the first to commit (or roll
/// back) before it re-evaluates the check, so it correctly then sees the
/// first request's committed row. Releases automatically at the end of
/// the transaction. Returns the new token's id, or `None` if the cooldown
/// is still active (in which case the caller must not send an email).
pub async fn create_if_not_in_cooldown(
    pool: &PgPool,
    user_id: Uuid,
    token_hash: &[u8],
    expires_at: DateTime<Utc>,
    cooldown_cutoff: DateTime<Utc>,
) -> Result<Option<Uuid>, sqlx::Error> {
    let mut tx = pool.begin().await?;

    sqlx::query("SELECT pg_advisory_xact_lock(hashtext($1::text)::bigint)")
        .bind(user_id)
        .execute(&mut *tx)
        .await?;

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
    .fetch_optional(&mut *tx)
    .await?;

    tx.commit().await?;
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

/// Marks a token used without ever handing out its owner — used when
/// email delivery fails after the token was already created, so the
/// now-undeliverable token can never be redeemed. Reuses the
/// `used_at` column rather than adding a separate one: an invalidated
/// token and a used one are indistinguishable to anyone who might present
/// it later, which is exactly the desired outcome.
pub async fn invalidate(pool: &PgPool, id: Uuid, now: DateTime<Utc>) -> Result<(), sqlx::Error> {
    sqlx::query("UPDATE magic_link_tokens SET used_at = $2 WHERE id = $1 AND used_at IS NULL")
        .bind(id)
        .bind(now)
        .execute(pool)
        .await?;
    Ok(())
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

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn invalidate_prevents_later_redemption() {
        let pool = test_pool().await;
        let user_id = new_user(&pool, "invalidate").await;
        let now = Utc::now();
        let hash = unique_hash();

        let token_id =
            create_if_not_in_cooldown(&pool, user_id, &hash, now + Duration::minutes(15), now)
                .await
                .unwrap()
                .expect("cooldown should not block the first request in a fresh test");

        invalidate(&pool, token_id, now).await.unwrap();

        let outcome = mark_used_if_valid(&pool, &hash, now).await.unwrap();
        assert_eq!(outcome, None, "an invalidated token must not be redeemable");
    }

    /// The single-statement `UPDATE ... RETURNING` in `mark_used_if_valid`
    /// is what makes a token single-use even under concurrent redemption:
    /// PostgreSQL's row lock serializes the two `UPDATE`s, and the loser's
    /// `WHERE used_at IS NULL` no longer matches once it re-reads the row.
    /// This proves that atomicity holds against two truly simultaneous
    /// attempts, not just two sequential ones.
    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn concurrent_redemption_of_the_same_token_succeeds_at_most_once() {
        let pool = test_pool().await;
        let user_id = new_user(&pool, "concurrent-single-use").await;
        let now = Utc::now();
        let hash = unique_hash();

        create_if_not_in_cooldown(&pool, user_id, &hash, now + Duration::minutes(15), now)
            .await
            .unwrap()
            .expect("cooldown should not block the first request in a fresh test");

        let pool_a = pool.clone();
        let pool_b = pool.clone();
        let hash_a = hash.clone();
        let hash_b = hash.clone();

        let task_a =
            tokio::spawn(async move { mark_used_if_valid(&pool_a, &hash_a, now).await.unwrap() });
        let task_b =
            tokio::spawn(async move { mark_used_if_valid(&pool_b, &hash_b, now).await.unwrap() });

        let (result_a, result_b) = tokio::join!(task_a, task_b);
        let outcomes = [result_a.unwrap(), result_b.unwrap()];

        let success_count = outcomes.iter().filter(|o| o.is_some()).count();
        assert_eq!(
            success_count, 1,
            "exactly one concurrent redemption must succeed"
        );
    }

    /// Proves the cooldown holds against two truly simultaneous requests
    /// for the same user, not just two sequential ones — without the
    /// advisory lock in `create_if_not_in_cooldown`, both could observe
    /// "not in cooldown" before either commits and both would succeed.
    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn concurrent_requests_for_the_same_user_create_at_most_one_token() {
        let pool = test_pool().await;
        let user_id = new_user(&pool, "concurrent-cooldown").await;
        let now = Utc::now();

        let pool_a = pool.clone();
        let pool_b = pool.clone();

        let task_a = tokio::spawn(async move {
            create_if_not_in_cooldown(
                &pool_a,
                user_id,
                &unique_hash(),
                now + Duration::minutes(15),
                now - Duration::seconds(60),
            )
            .await
            .unwrap()
        });
        let task_b = tokio::spawn(async move {
            create_if_not_in_cooldown(
                &pool_b,
                user_id,
                &unique_hash(),
                now + Duration::minutes(15),
                now - Duration::seconds(60),
            )
            .await
            .unwrap()
        });

        let (result_a, result_b) = tokio::join!(task_a, task_b);
        let outcomes = [result_a.unwrap(), result_b.unwrap()];

        let success_count = outcomes.iter().filter(|o| o.is_some()).count();
        assert_eq!(
            success_count, 1,
            "exactly one of two concurrent requests for the same user must create a token"
        );
    }
}
