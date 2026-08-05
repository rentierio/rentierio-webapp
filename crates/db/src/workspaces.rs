//! Workspace persistence.
//!
//! A workspace is one landlord's isolated application area. This crate
//! only provides creation and lookup — the workspace-scoping rule itself
//! (every business query must constrain `workspace_id`) applies to future
//! business tables, not to this table.

use chrono::{DateTime, Utc};
use sqlx::FromRow;
use uuid::Uuid;

use crate::PgPool;

#[derive(Debug, Clone, FromRow)]
pub struct Workspace {
    pub id: Uuid,
    pub name: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

pub async fn create(pool: &PgPool, name: &str) -> Result<Workspace, sqlx::Error> {
    sqlx::query_as::<_, Workspace>(
        "INSERT INTO workspaces (name) VALUES ($1)
         RETURNING id, name, created_at, updated_at",
    )
    .bind(name)
    .fetch_one(pool)
    .await
}

pub async fn find_by_id(pool: &PgPool, id: Uuid) -> Result<Option<Workspace>, sqlx::Error> {
    sqlx::query_as::<_, Workspace>(
        "SELECT id, name, created_at, updated_at FROM workspaces WHERE id = $1",
    )
    .bind(id)
    .fetch_optional(pool)
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::test_pool;

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn create_and_find_round_trip() {
        let pool = test_pool().await;
        let name = format!("Test workspace {}", Uuid::new_v4());

        let created = create(&pool, &name).await.unwrap();
        assert_eq!(created.name, name);

        let found = find_by_id(&pool, created.id).await.unwrap().unwrap();
        assert_eq!(found.id, created.id);
        assert_eq!(found.name, name);
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn find_by_id_returns_none_for_unknown_workspace() {
        let pool = test_pool().await;
        let result = find_by_id(&pool, Uuid::new_v4()).await.unwrap();
        assert!(result.is_none());
    }
}
