//! Workspace membership persistence.
//!
//! No permission system beyond the `owner`/`member` role lives here — see
//! `domain::workspace::WorkspaceRole` and the "Workspace isolation from
//! day one" bullet in `.agents/architecture.md`'s "Authentication"
//! section. This stage of the app requires exactly
//! one active membership per user (see `list_with_workspace_for_user`'s
//! doc comment); workspace switching is deferred.

use chrono::{DateTime, Utc};
use domain::workspace::WorkspaceRole;
use sqlx::FromRow;
use uuid::Uuid;

use crate::workspaces::Workspace;
use crate::PgPool;

#[derive(Debug, Clone, FromRow)]
pub struct Membership {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub user_id: Uuid,
    pub role: String,
    pub created_at: DateTime<Utc>,
}

/// A membership joined with its workspace's name — exactly what the
/// magic-link verification handler and `/auth/me` need to build their
/// response, without a second round-trip.
#[derive(Debug, Clone, FromRow)]
pub struct MembershipWithWorkspace {
    pub workspace_id: Uuid,
    pub workspace_name: String,
    pub user_id: Uuid,
    pub role: String,
}

pub async fn create(
    pool: &PgPool,
    workspace_id: Uuid,
    user_id: Uuid,
    role: WorkspaceRole,
) -> Result<Membership, sqlx::Error> {
    sqlx::query_as::<_, Membership>(
        "INSERT INTO workspace_memberships (workspace_id, user_id, role)
         VALUES ($1, $2, $3)
         RETURNING id, workspace_id, user_id, role, created_at",
    )
    .bind(workspace_id)
    .bind(user_id)
    .bind(role.as_str())
    .fetch_one(pool)
    .await
}

/// Creates a workspace and its owner membership atomically, so a failure
/// partway through can never strand a workspace with zero memberships
/// (which `list_with_workspace_for_user` would then never see, letting a
/// retried provisioning run create yet another orphaned workspace instead
/// of self-healing).
pub async fn create_workspace_with_owner(
    pool: &PgPool,
    workspace_name: &str,
    owner_user_id: Uuid,
) -> Result<(Workspace, Membership), sqlx::Error> {
    let mut tx = pool.begin().await?;

    let workspace = sqlx::query_as::<_, Workspace>(
        "INSERT INTO workspaces (name) VALUES ($1)
         RETURNING id, name, created_at, updated_at",
    )
    .bind(workspace_name)
    .fetch_one(&mut *tx)
    .await?;

    let membership = sqlx::query_as::<_, Membership>(
        "INSERT INTO workspace_memberships (workspace_id, user_id, role)
         VALUES ($1, $2, $3)
         RETURNING id, workspace_id, user_id, role, created_at",
    )
    .bind(workspace.id)
    .bind(owner_user_id)
    .bind(WorkspaceRole::Owner.as_str())
    .fetch_one(&mut *tx)
    .await?;

    tx.commit().await?;
    Ok((workspace, membership))
}

/// All memberships for a user. Provisioning and login both need to know
/// how many a user has — a fresh user has zero, and this stage of the
/// app requires exactly one active membership per user to log in
/// (workspace switching is deferred, so more than one membership has no
/// way to be selected between yet).
pub async fn list_with_workspace_for_user(
    pool: &PgPool,
    user_id: Uuid,
) -> Result<Vec<MembershipWithWorkspace>, sqlx::Error> {
    sqlx::query_as::<_, MembershipWithWorkspace>(
        "SELECT wm.workspace_id, w.name AS workspace_name, wm.user_id, wm.role
         FROM workspace_memberships wm
         JOIN workspaces w ON w.id = wm.workspace_id
         WHERE wm.user_id = $1",
    )
    .bind(user_id)
    .fetch_all(pool)
    .await
}

/// The single membership backing an already-established session's
/// `(user_id, workspace_id)` pair — used by `/auth/me` and `/auth/refresh`
/// to confirm the membership backing a session is still valid (e.g.
/// hasn't been removed) and to read the current role. The stateless
/// `AuthContext` extractor never touches the database, so it cannot make
/// this check itself — these two handlers are what actually re-verify it.
pub async fn find_for_user_and_workspace(
    pool: &PgPool,
    user_id: Uuid,
    workspace_id: Uuid,
) -> Result<Option<MembershipWithWorkspace>, sqlx::Error> {
    sqlx::query_as::<_, MembershipWithWorkspace>(
        "SELECT wm.workspace_id, w.name AS workspace_name, wm.user_id, wm.role
         FROM workspace_memberships wm
         JOIN workspaces w ON w.id = wm.workspace_id
         WHERE wm.user_id = $1 AND wm.workspace_id = $2",
    )
    .bind(user_id)
    .bind(workspace_id)
    .fetch_optional(pool)
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{test_pool, unique_email};
    use crate::{users, workspaces};

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn a_fresh_user_has_no_memberships() {
        let pool = test_pool().await;
        let email = unique_email("fresh");
        let (user, _) = users::find_or_create(&pool, &email, &email).await.unwrap();

        let memberships = list_with_workspace_for_user(&pool, user.id).await.unwrap();
        assert!(memberships.is_empty());
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn create_membership_is_visible_with_workspace_name_and_role() {
        let pool = test_pool().await;
        let email = unique_email("owner");
        let (user, _) = users::find_or_create(&pool, &email, &email).await.unwrap();
        let workspace_name = format!("Owner workspace {}", Uuid::new_v4());
        let workspace = workspaces::create(&pool, &workspace_name).await.unwrap();

        create(&pool, workspace.id, user.id, WorkspaceRole::Owner)
            .await
            .unwrap();

        let memberships = list_with_workspace_for_user(&pool, user.id).await.unwrap();
        assert_eq!(memberships.len(), 1);
        assert_eq!(memberships[0].workspace_id, workspace.id);
        assert_eq!(memberships[0].workspace_name, workspace_name);
        assert_eq!(memberships[0].role, "owner");

        let found = find_for_user_and_workspace(&pool, user.id, workspace.id)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(found.workspace_id, workspace.id);
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn create_workspace_with_owner_creates_both_atomically() {
        let pool = test_pool().await;
        let email = unique_email("atomic-owner");
        let (user, _) = users::find_or_create(&pool, &email, &email).await.unwrap();
        let workspace_name = format!("Atomic workspace {}", Uuid::new_v4());

        let (workspace, membership) = create_workspace_with_owner(&pool, &workspace_name, user.id)
            .await
            .unwrap();

        assert_eq!(workspace.name, workspace_name);
        assert_eq!(membership.workspace_id, workspace.id);
        assert_eq!(membership.user_id, user.id);
        assert_eq!(membership.role, "owner");

        let memberships = list_with_workspace_for_user(&pool, user.id).await.unwrap();
        assert_eq!(memberships.len(), 1);
        assert_eq!(memberships[0].workspace_id, workspace.id);
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn find_for_user_and_workspace_returns_none_for_a_mismatched_pair() {
        let pool = test_pool().await;
        let email = unique_email("mismatch");
        let (user, _) = users::find_or_create(&pool, &email, &email).await.unwrap();
        let other_workspace = workspaces::create(&pool, &format!("Other {}", Uuid::new_v4()))
            .await
            .unwrap();

        let found = find_for_user_and_workspace(&pool, user.id, other_workspace.id)
            .await
            .unwrap();
        assert!(found.is_none());
    }
}
