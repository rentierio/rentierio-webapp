//! Refresh session persistence.
//!
//! A session's `refresh_token_hash` is rotated on every successful refresh
//! (see [`rotate_or_detect_replay`]) and only ever compared in application
//! code with [`domain::crypto::constant_time_eq`] — never via a SQL `WHERE
//! refresh_token_hash = $1`, which would leak nothing itself but would
//! bypass the explicit constant-time comparison CLAUDE.md requires for
//! application-code token comparisons.

use chrono::{DateTime, Utc};
use domain::crypto::constant_time_eq;
use sqlx::FromRow;
use uuid::Uuid;

use crate::PgPool;

const SELECT_COLUMNS: &str = "id, user_id, workspace_id, refresh_token_hash, user_agent, \
     created_at, expires_at, last_used_at, revoked_at";

#[derive(Debug, Clone, PartialEq, Eq, FromRow)]
pub struct Session {
    pub id: Uuid,
    pub user_id: Uuid,
    pub workspace_id: Uuid,
    pub refresh_token_hash: Vec<u8>,
    pub user_agent: Option<String>,
    pub created_at: DateTime<Utc>,
    pub expires_at: DateTime<Utc>,
    pub last_used_at: DateTime<Utc>,
    pub revoked_at: Option<DateTime<Utc>>,
}

impl Session {
    pub fn is_usable(&self, now: DateTime<Utc>) -> bool {
        self.revoked_at.is_none() && self.expires_at > now
    }
}

pub async fn create(
    pool: &PgPool,
    user_id: Uuid,
    workspace_id: Uuid,
    refresh_token_hash: &[u8],
    user_agent: Option<&str>,
    now: DateTime<Utc>,
    expires_at: DateTime<Utc>,
) -> Result<Session, sqlx::Error> {
    sqlx::query_as::<_, Session>(&format!(
        "INSERT INTO sessions
             (user_id, workspace_id, refresh_token_hash, user_agent, created_at, expires_at, last_used_at)
         VALUES ($1, $2, $3, $4, $5, $6, $5)
         RETURNING {SELECT_COLUMNS}"
    ))
    .bind(user_id)
    .bind(workspace_id)
    .bind(refresh_token_hash)
    .bind(user_agent)
    .bind(now)
    .bind(expires_at)
    .fetch_one(pool)
    .await
}

pub async fn find_by_id(pool: &PgPool, id: Uuid) -> Result<Option<Session>, sqlx::Error> {
    sqlx::query_as::<_, Session>(&format!(
        "SELECT {SELECT_COLUMNS} FROM sessions WHERE id = $1"
    ))
    .bind(id)
    .fetch_optional(pool)
    .await
}

/// Revokes a session if it exists and isn't already revoked. Idempotent by
/// construction: revoking an already-revoked or nonexistent session simply
/// affects zero rows rather than erroring, which is exactly what a
/// logout-endpoint's "succeed even if already logged out" requirement needs.
pub async fn revoke(pool: &PgPool, id: Uuid, now: DateTime<Utc>) -> Result<(), sqlx::Error> {
    sqlx::query("UPDATE sessions SET revoked_at = $2 WHERE id = $1 AND revoked_at IS NULL")
        .bind(id)
        .bind(now)
        .execute(pool)
        .await?;
    Ok(())
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RefreshOutcome {
    Rotated(Session),
    /// The presented secret didn't match the session's current hash. The
    /// session has already been revoked as a precaution by the time this
    /// variant is returned (see the function doc comment).
    ReplayDetected,
    NotFound,
    Expired,
    Revoked,
}

/// Validates a refresh attempt and, if valid, atomically rotates the
/// session's refresh-token hash.
///
/// The whole check-then-act sequence runs inside one transaction holding a
/// `SELECT ... FOR UPDATE` row lock, which is what makes "concurrent use of
/// the same refresh token allows at most one success" true: a second
/// concurrent call for the same session blocks on the lock until the first
/// commits, then re-reads the row with the now-rotated hash — so its
/// comparison against the caller's (stale) secret fails, and it is treated
/// as a replay rather than racing the first call to also succeed.
///
/// If the provided secret's hash doesn't match the stored one, the session
/// is revoked before returning `ReplayDetected` — CLAUDE.md requires
/// treating a hash mismatch against an otherwise-valid session id as
/// suspected replay.
pub async fn rotate_or_detect_replay(
    pool: &PgPool,
    session_id: Uuid,
    provided_secret_hash: &[u8],
    new_secret_hash: &[u8],
    now: DateTime<Utc>,
) -> Result<RefreshOutcome, sqlx::Error> {
    let mut tx = pool.begin().await?;

    let session = sqlx::query_as::<_, Session>(&format!(
        "SELECT {SELECT_COLUMNS} FROM sessions WHERE id = $1 FOR UPDATE"
    ))
    .bind(session_id)
    .fetch_optional(&mut *tx)
    .await?;

    let Some(session) = session else {
        tx.commit().await?;
        return Ok(RefreshOutcome::NotFound);
    };

    if session.revoked_at.is_some() {
        tx.commit().await?;
        return Ok(RefreshOutcome::Revoked);
    }
    if session.expires_at <= now {
        tx.commit().await?;
        return Ok(RefreshOutcome::Expired);
    }

    if !constant_time_eq(&session.refresh_token_hash, provided_secret_hash) {
        sqlx::query("UPDATE sessions SET revoked_at = $2 WHERE id = $1")
            .bind(session_id)
            .bind(now)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        return Ok(RefreshOutcome::ReplayDetected);
    }

    sqlx::query("UPDATE sessions SET refresh_token_hash = $2, last_used_at = $3 WHERE id = $1")
        .bind(session_id)
        .bind(new_secret_hash)
        .bind(now)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;

    let mut rotated = session;
    rotated.refresh_token_hash = new_secret_hash.to_vec();
    rotated.last_used_at = now;
    Ok(RefreshOutcome::Rotated(rotated))
}

#[cfg(test)]
mod tests {
    use chrono::Duration;

    use super::*;
    use crate::test_support::{test_pool, unique_email, unique_hash};
    use crate::{users, workspaces};

    async fn new_session_fixture(pool: &PgPool, prefix: &str) -> (Uuid, Vec<u8>) {
        let email = unique_email(prefix);
        let (user, _) = users::find_or_create(pool, &email, &email).await.unwrap();
        let workspace = workspaces::create(pool, &format!("Workspace {}", Uuid::new_v4()))
            .await
            .unwrap();

        let now = Utc::now();
        let initial_hash = unique_hash();
        let session = create(
            pool,
            user.id,
            workspace.id,
            &initial_hash,
            Some("integration-test"),
            now,
            now + Duration::days(60),
        )
        .await
        .unwrap();

        (session.id, initial_hash)
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn create_and_find_round_trip() {
        let pool = test_pool().await;
        let (session_id, hash) = new_session_fixture(&pool, "create").await;

        let found = find_by_id(&pool, session_id).await.unwrap().unwrap();
        assert_eq!(found.refresh_token_hash, hash);
        assert!(found.revoked_at.is_none());
        assert!(found.is_usable(Utc::now()));
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn revoke_is_idempotent() {
        let pool = test_pool().await;
        let (session_id, _hash) = new_session_fixture(&pool, "revoke").await;
        let now = Utc::now();

        revoke(&pool, session_id, now).await.unwrap();
        let found = find_by_id(&pool, session_id).await.unwrap().unwrap();
        assert!(found.revoked_at.is_some());
        assert!(!found.is_usable(now));

        // Revoking again (or a nonexistent session) must not error.
        revoke(&pool, session_id, now).await.unwrap();
        revoke(&pool, Uuid::new_v4(), now).await.unwrap();
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn rotate_succeeds_with_the_correct_secret() {
        let pool = test_pool().await;
        let (session_id, old_hash) = new_session_fixture(&pool, "rotate").await;
        let new_hash = unique_hash();

        let outcome = rotate_or_detect_replay(&pool, session_id, &old_hash, &new_hash, Utc::now())
            .await
            .unwrap();

        match outcome {
            RefreshOutcome::Rotated(session) => {
                assert_eq!(session.refresh_token_hash, new_hash);
            }
            other => panic!("expected Rotated, got {other:?}"),
        }

        let persisted = find_by_id(&pool, session_id).await.unwrap().unwrap();
        assert_eq!(persisted.refresh_token_hash, new_hash);
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn rotate_with_the_wrong_secret_is_treated_as_replay_and_revokes_the_session() {
        let pool = test_pool().await;
        let (session_id, _old_hash) = new_session_fixture(&pool, "replay").await;
        let wrong_hash = unique_hash();
        let new_hash = unique_hash();

        let outcome =
            rotate_or_detect_replay(&pool, session_id, &wrong_hash, &new_hash, Utc::now())
                .await
                .unwrap();
        assert_eq!(outcome, RefreshOutcome::ReplayDetected);

        let persisted = find_by_id(&pool, session_id).await.unwrap().unwrap();
        assert!(
            persisted.revoked_at.is_some(),
            "a hash mismatch must revoke the session as suspected replay"
        );
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn rotate_rejects_an_expired_session() {
        let pool = test_pool().await;
        let email = unique_email("expired-session");
        let (user, _) = users::find_or_create(&pool, &email, &email).await.unwrap();
        let workspace = workspaces::create(&pool, &format!("Workspace {}", Uuid::new_v4()))
            .await
            .unwrap();
        let now = Utc::now();
        let hash = unique_hash();
        let session = create(
            &pool,
            user.id,
            workspace.id,
            &hash,
            None,
            now - Duration::days(61),
            now - Duration::days(1),
        )
        .await
        .unwrap();

        let outcome = rotate_or_detect_replay(&pool, session.id, &hash, &unique_hash(), now)
            .await
            .unwrap();
        assert_eq!(outcome, RefreshOutcome::Expired);
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn rotate_rejects_an_already_revoked_session() {
        let pool = test_pool().await;
        let (session_id, hash) = new_session_fixture(&pool, "already-revoked").await;
        revoke(&pool, session_id, Utc::now()).await.unwrap();

        let outcome = rotate_or_detect_replay(&pool, session_id, &hash, &unique_hash(), Utc::now())
            .await
            .unwrap();
        assert_eq!(outcome, RefreshOutcome::Revoked);
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn rotate_returns_not_found_for_an_unknown_session() {
        let pool = test_pool().await;
        let outcome = rotate_or_detect_replay(
            &pool,
            Uuid::new_v4(),
            &unique_hash(),
            &unique_hash(),
            Utc::now(),
        )
        .await
        .unwrap();
        assert_eq!(outcome, RefreshOutcome::NotFound);
    }

    /// CLAUDE.md requires a concurrency test proving at most one of two
    /// simultaneous refresh attempts against the same session can succeed.
    /// The `SELECT ... FOR UPDATE` transaction in `rotate_or_detect_replay`
    /// is what makes this true: the loser blocks until the winner commits,
    /// then re-reads the already-rotated hash and correctly fails its own
    /// comparison instead of racing to also succeed.
    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn concurrent_refresh_with_the_same_secret_allows_only_one_success() {
        let pool = test_pool().await;
        let (session_id, old_hash) = new_session_fixture(&pool, "concurrent").await;

        let pool_a = pool.clone();
        let pool_b = pool.clone();
        let hash_a = old_hash.clone();
        let hash_b = old_hash.clone();

        let new_hash_a = unique_hash();
        let new_hash_b = unique_hash();

        let task_a = tokio::spawn(async move {
            rotate_or_detect_replay(&pool_a, session_id, &hash_a, &new_hash_a, Utc::now())
                .await
                .unwrap()
        });
        let task_b = tokio::spawn(async move {
            rotate_or_detect_replay(&pool_b, session_id, &hash_b, &new_hash_b, Utc::now())
                .await
                .unwrap()
        });

        let (result_a, result_b) = tokio::join!(task_a, task_b);
        let outcomes = [result_a.unwrap(), result_b.unwrap()];

        let rotated_count = outcomes
            .iter()
            .filter(|o| matches!(o, RefreshOutcome::Rotated(_)))
            .count();
        let replay_count = outcomes
            .iter()
            .filter(|o| matches!(o, RefreshOutcome::ReplayDetected))
            .count();

        assert_eq!(
            rotated_count, 1,
            "exactly one concurrent refresh must succeed"
        );
        assert_eq!(
            replay_count, 1,
            "the loser must observe a replay (stale secret against the rotated hash)"
        );
    }
}
