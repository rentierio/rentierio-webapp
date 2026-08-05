//! Rentable unit persistence.
//!
//! Every unit belongs to exactly one property and to that property's
//! workspace. Every function here takes `workspace_id` explicitly and
//! constrains every query on it — a unit is never loaded, updated, or
//! archived using only its `id`. See `.agents/architecture.md`'s
//! workspace-isolation rule and CLAUDE.md's rule that a unit must never
//! reference a tenant.

use chrono::{DateTime, Utc};
use domain::unit::ValidatedUnit;
use sqlx::FromRow;
use uuid::Uuid;

use crate::PgPool;

#[derive(Debug, Clone, FromRow)]
pub struct Unit {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub property_id: Uuid,
    pub name: String,
    pub unit_number: Option<String>,
    pub unit_type: String,
    pub floor_number: Option<i32>,
    pub floor_label: Option<String>,
    pub disposition: Option<String>,
    pub area_m2: Option<f64>,
    pub note: Option<String>,
    pub status: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

const UNIT_COLUMNS: &str = "id, workspace_id, property_id, name, unit_number, unit_type, \
     floor_number, floor_label, disposition, area_m2, note, status, created_at, updated_at";

/// The name of the partial unique index enforcing "unique active unit name
/// per property" (see the schema migration). Postgres reports this name in
/// a `unique_violation`'s `constraint` field regardless of whether it was
/// declared as a table constraint or a standalone unique index.
const DUPLICATE_ACTIVE_NAME_INDEX: &str = "units_property_id_active_name_normalized_unique";

fn is_duplicate_name_violation(err: &sqlx::Error) -> bool {
    matches!(
        err,
        sqlx::Error::Database(db_err) if db_err.constraint() == Some(DUPLICATE_ACTIVE_NAME_INDEX)
    )
}

#[derive(Debug, thiserror::Error)]
pub enum CreateUnitError {
    #[error("duplicate active unit name in property")]
    DuplicateName,
    #[error(transparent)]
    Database(#[from] sqlx::Error),
}

/// Insert a unit row using any executor (a plain pool or an open
/// transaction) — shared by [`create`] and `properties::create_with_units`'s
/// atomic property-plus-units insert.
pub(crate) async fn insert<'e, E: sqlx::PgExecutor<'e>>(
    executor: E,
    workspace_id: Uuid,
    property_id: Uuid,
    unit: &ValidatedUnit,
) -> Result<Unit, sqlx::Error> {
    sqlx::query_as::<_, Unit>(&format!(
        "INSERT INTO units
             (workspace_id, property_id, name, unit_number, unit_type, floor_number,
              floor_label, disposition, area_m2, note)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)
         RETURNING {UNIT_COLUMNS}"
    ))
    .bind(workspace_id)
    .bind(property_id)
    .bind(&unit.name)
    .bind(&unit.unit_number)
    .bind(unit.unit_type.as_str())
    .bind(unit.floor_number)
    .bind(&unit.floor_label)
    .bind(&unit.disposition)
    .bind(unit.area_m2)
    .bind(&unit.note)
    .fetch_one(executor)
    .await
}

pub(crate) fn map_insert_error(err: sqlx::Error) -> CreateUnitError {
    if is_duplicate_name_violation(&err) {
        CreateUnitError::DuplicateName
    } else {
        CreateUnitError::Database(err)
    }
}

/// Create a single unit under an existing property. The caller must have
/// already resolved `property_id` through a workspace-scoped property
/// lookup (e.g. `properties::find_by_id_and_workspace`) so that a
/// cross-workspace attempt is rejected as "not found" before ever reaching
/// this function — the composite foreign key on `units` is the database's
/// own backstop if that lookup is ever skipped.
pub async fn create(
    pool: &PgPool,
    workspace_id: Uuid,
    property_id: Uuid,
    unit: &ValidatedUnit,
) -> Result<Unit, CreateUnitError> {
    insert(pool, workspace_id, property_id, unit)
        .await
        .map_err(map_insert_error)
}

/// Active units for a property, ordered by floor and then name — the order
/// the property detail page displays them in. `NULLS LAST` so units
/// without a floor number sort after every floor rather than before the
/// basement.
pub async fn list_active_for_property(
    pool: &PgPool,
    property_id: Uuid,
    workspace_id: Uuid,
) -> Result<Vec<Unit>, sqlx::Error> {
    sqlx::query_as::<_, Unit>(&format!(
        "SELECT {UNIT_COLUMNS} FROM units
         WHERE property_id = $1 AND workspace_id = $2 AND status = 'active'
         ORDER BY floor_number NULLS LAST, floor_label NULLS LAST, name"
    ))
    .bind(property_id)
    .bind(workspace_id)
    .fetch_all(pool)
    .await
}

pub async fn find_by_id_and_workspace(
    pool: &PgPool,
    id: Uuid,
    workspace_id: Uuid,
) -> Result<Option<Unit>, sqlx::Error> {
    sqlx::query_as::<_, Unit>(&format!(
        "SELECT {UNIT_COLUMNS} FROM units WHERE id = $1 AND workspace_id = $2"
    ))
    .bind(id)
    .bind(workspace_id)
    .fetch_optional(pool)
    .await
}

pub async fn count_active_for_property(
    pool: &PgPool,
    property_id: Uuid,
) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar::<_, i64>(
        "SELECT COUNT(*) FROM units WHERE property_id = $1 AND status = 'active'",
    )
    .bind(property_id)
    .fetch_one(pool)
    .await
}

pub async fn count_archived_for_property(
    pool: &PgPool,
    property_id: Uuid,
) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar::<_, i64>(
        "SELECT COUNT(*) FROM units WHERE property_id = $1 AND status = 'archived'",
    )
    .bind(property_id)
    .fetch_one(pool)
    .await
}

/// Partial update of a unit's own fields — never `workspace_id`,
/// `property_id`, `id`, timestamps, or `status` (status changes only go
/// through [`archive`]). Returns `Ok(None)` if the unit does not exist in
/// this workspace.
pub async fn update(
    pool: &PgPool,
    id: Uuid,
    workspace_id: Uuid,
    unit: &ValidatedUnit,
) -> Result<Option<Unit>, CreateUnitError> {
    sqlx::query_as::<_, Unit>(&format!(
        "UPDATE units
         SET name = $1, unit_number = $2, unit_type = $3, floor_number = $4,
             floor_label = $5, disposition = $6, area_m2 = $7, note = $8,
             updated_at = now()
         WHERE id = $9 AND workspace_id = $10
         RETURNING {UNIT_COLUMNS}"
    ))
    .bind(&unit.name)
    .bind(&unit.unit_number)
    .bind(unit.unit_type.as_str())
    .bind(unit.floor_number)
    .bind(&unit.floor_label)
    .bind(&unit.disposition)
    .bind(unit.area_m2)
    .bind(&unit.note)
    .bind(id)
    .bind(workspace_id)
    .fetch_optional(pool)
    .await
    .map_err(map_insert_error)
}

/// Archive a unit. Idempotent: archiving an already-archived unit is a
/// successful no-op that returns its current (already archived) row,
/// rather than an error or a second `updated_at` bump.
pub async fn archive(
    pool: &PgPool,
    id: Uuid,
    workspace_id: Uuid,
) -> Result<Option<Unit>, sqlx::Error> {
    let newly_archived = sqlx::query_as::<_, Unit>(&format!(
        "UPDATE units SET status = 'archived', updated_at = now()
         WHERE id = $1 AND workspace_id = $2 AND status = 'active'
         RETURNING {UNIT_COLUMNS}"
    ))
    .bind(id)
    .bind(workspace_id)
    .fetch_optional(pool)
    .await?;

    if newly_archived.is_some() {
        return Ok(newly_archived);
    }

    // Either already archived, or it doesn't exist in this workspace at
    // all — this lookup tells the two apart for the caller.
    find_by_id_and_workspace(pool, id, workspace_id).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::properties;
    use crate::test_support::test_pool;
    use domain::property::{NewProperty, ValidatedProperty};
    use domain::unit::{NewUnit, ValidatedUnit};

    fn sample_property() -> ValidatedProperty {
        domain::property::validate_new_property(NewProperty {
            name: format!("Test property {}", Uuid::new_v4()),
            street: "Testovací".to_string(),
            house_number: "1".to_string(),
            address_line_2: None,
            city: "Praha".to_string(),
            postal_code: "10000".to_string(),
            country_code: "CZ".to_string(),
            note: None,
        })
        .unwrap()
    }

    fn sample_unit(name: &str) -> ValidatedUnit {
        domain::unit::validate_new_unit(NewUnit {
            name: name.to_string(),
            unit_number: None,
            unit_type: "apartment".to_string(),
            floor_number: Some(0),
            floor_label: Some("Přízemí".to_string()),
            disposition: None,
            area_m2: None,
            note: None,
        })
        .unwrap()
    }

    async fn create_test_property(pool: &PgPool) -> (Uuid, properties::Property) {
        let workspace = crate::workspaces::create(pool, &format!("Ws {}", Uuid::new_v4()))
            .await
            .unwrap();
        let property = properties::create_with_units(pool, workspace.id, &sample_property(), &[])
            .await
            .unwrap()
            .0;
        (workspace.id, property)
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn create_and_find_round_trip() {
        let pool = test_pool().await;
        let (workspace_id, property) = create_test_property(&pool).await;

        let unit = create(&pool, workspace_id, property.id, &sample_unit("Byt 1"))
            .await
            .unwrap();
        assert_eq!(unit.name, "Byt 1");
        assert_eq!(unit.status, "active");

        let found = find_by_id_and_workspace(&pool, unit.id, workspace_id)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(found.id, unit.id);
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn duplicate_active_name_in_same_property_is_rejected() {
        let pool = test_pool().await;
        let (workspace_id, property) = create_test_property(&pool).await;

        create(&pool, workspace_id, property.id, &sample_unit("Byt 1"))
            .await
            .unwrap();
        let result = create(&pool, workspace_id, property.id, &sample_unit("byt 1")).await;
        assert!(matches!(result, Err(CreateUnitError::DuplicateName)));
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn same_unit_name_is_allowed_in_different_properties() {
        let pool = test_pool().await;
        let (workspace_id, property_a) = create_test_property(&pool).await;
        let property_b =
            properties::create_with_units(&pool, workspace_id, &sample_property(), &[])
                .await
                .unwrap()
                .0;

        create(&pool, workspace_id, property_a.id, &sample_unit("Byt 1"))
            .await
            .unwrap();
        let in_other_property =
            create(&pool, workspace_id, property_b.id, &sample_unit("Byt 1")).await;
        assert!(in_other_property.is_ok());
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn archived_unit_name_no_longer_reserved() {
        let pool = test_pool().await;
        let (workspace_id, property) = create_test_property(&pool).await;

        let unit = create(&pool, workspace_id, property.id, &sample_unit("Byt 1"))
            .await
            .unwrap();
        archive(&pool, unit.id, workspace_id).await.unwrap();

        let recreated = create(&pool, workspace_id, property.id, &sample_unit("Byt 1")).await;
        assert!(recreated.is_ok(), "an archived unit's name may be reused");
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn update_is_isolated_by_workspace() {
        let pool = test_pool().await;
        let (workspace_id, property) = create_test_property(&pool).await;
        let unit = create(&pool, workspace_id, property.id, &sample_unit("Byt 1"))
            .await
            .unwrap();

        let other_workspace = crate::workspaces::create(&pool, &format!("Ws {}", Uuid::new_v4()))
            .await
            .unwrap();

        let result = update(&pool, unit.id, other_workspace.id, &sample_unit("Renamed"))
            .await
            .unwrap();
        assert!(
            result.is_none(),
            "another workspace must not update this unit"
        );

        let still_named = find_by_id_and_workspace(&pool, unit.id, workspace_id)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(still_named.name, "Byt 1");
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn archive_is_isolated_by_workspace() {
        let pool = test_pool().await;
        let (workspace_id, property) = create_test_property(&pool).await;
        let unit = create(&pool, workspace_id, property.id, &sample_unit("Byt 1"))
            .await
            .unwrap();

        let other_workspace = crate::workspaces::create(&pool, &format!("Ws {}", Uuid::new_v4()))
            .await
            .unwrap();

        let result = archive(&pool, unit.id, other_workspace.id).await.unwrap();
        assert!(
            result.is_none(),
            "another workspace must not archive this unit"
        );

        let still_active = find_by_id_and_workspace(&pool, unit.id, workspace_id)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(still_active.status, "active");
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn archive_is_idempotent() {
        let pool = test_pool().await;
        let (workspace_id, property) = create_test_property(&pool).await;
        let unit = create(&pool, workspace_id, property.id, &sample_unit("Byt 1"))
            .await
            .unwrap();

        let first = archive(&pool, unit.id, workspace_id)
            .await
            .unwrap()
            .unwrap();
        let second = archive(&pool, unit.id, workspace_id)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(first.status, "archived");
        assert_eq!(second.status, "archived");
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn list_active_for_property_excludes_archived_and_orders_by_floor_then_name() {
        let pool = test_pool().await;
        let (workspace_id, property) = create_test_property(&pool).await;

        let mut first_floor = sample_unit("Byt B");
        first_floor.floor_number = Some(1);
        let mut ground_floor_a = sample_unit("Byt A");
        ground_floor_a.floor_number = Some(0);
        let mut ground_floor_b = sample_unit("Byt Z");
        ground_floor_b.floor_number = Some(0);
        let mut archived_unit = sample_unit("Sklep");
        archived_unit.floor_number = Some(-1);

        create(&pool, workspace_id, property.id, &first_floor)
            .await
            .unwrap();
        create(&pool, workspace_id, property.id, &ground_floor_a)
            .await
            .unwrap();
        create(&pool, workspace_id, property.id, &ground_floor_b)
            .await
            .unwrap();
        let to_archive = create(&pool, workspace_id, property.id, &archived_unit)
            .await
            .unwrap();
        archive(&pool, to_archive.id, workspace_id).await.unwrap();

        let active = list_active_for_property(&pool, property.id, workspace_id)
            .await
            .unwrap();
        let names: Vec<&str> = active.iter().map(|u| u.name.as_str()).collect();
        assert_eq!(names, vec!["Byt A", "Byt Z", "Byt B"]);
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn database_rejects_unit_attached_to_property_in_another_workspace() {
        let pool = test_pool().await;
        let (_property_workspace_id, property) = create_test_property(&pool).await;
        let other_workspace = crate::workspaces::create(&pool, &format!("Ws {}", Uuid::new_v4()))
            .await
            .unwrap();

        // Bypass the application layer entirely: attempt to insert a unit
        // whose workspace_id does not match its property's workspace_id.
        // The composite foreign key units(property_id, workspace_id) ->
        // properties(id, workspace_id) must reject this at the database
        // level, independent of any application-side check.
        let result = sqlx::query(
            "INSERT INTO units (workspace_id, property_id, name, unit_type)
             VALUES ($1, $2, 'Cross workspace unit', 'apartment')",
        )
        .bind(other_workspace.id)
        .bind(property.id)
        .execute(&pool)
        .await;

        let err = result.expect_err("cross-workspace unit attachment must be rejected");
        let db_err = err.as_database_error().expect("expected a database error");
        assert_eq!(
            db_err.code().as_deref(),
            Some("23503"),
            "expected a foreign_key_violation"
        );
    }
}
