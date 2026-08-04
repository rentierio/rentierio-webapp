//! Workspace membership persistence.
//!
//! No permission system beyond the `owner`/`member` role lives here — see
//! `domain::workspace::WorkspaceRole` and CLAUDE.md's workspace-boundary
//! rule. This PR requires exactly one active membership per user (see
//! `list_with_workspace_for_user`'s doc comment); workspace switching is
//! deferred.

use chrono::{DateTime, Utc};
use domain::workspace::WorkspaceRole;
use sqlx::FromRow;
use uuid::Uuid;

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

/// All memberships for a user. Provisioning and login both need to know
/// how many a user has — a fresh user has zero, and this MVP requires
/// exactly one active membership per user to log in (see CLAUDE.md's
/// workspace-boundary section: workspace switching is deferred, so more
/// than one membership has no way to be selected between yet).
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
/// `(user_id, workspace_id)` pair — used by `/auth/me` and the auth
/// extractor to confirm the membership backing a session is still valid
/// (e.g. hasn't been removed) and to read the current role.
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
