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

/// Create a single unit under an existing, still-active property in this
/// workspace. Returns `Ok(None)` if no such property exists (wrong
/// workspace, unknown id, or the property is archived — archived
/// properties are read-only and never gain new units).
///
/// The property lookup and the insert run in one transaction, with the
/// property row locked `FOR SHARE`. `properties::archive` locks the same
/// row `FOR UPDATE`, so the two block each other rather than racing:
/// either this insert commits first (and a concurrent archive then sees
/// the new unit in its active-unit count), or the archive commits first
/// (and this insert then sees a non-active property and returns `None`).
/// Without this lock, a unit could otherwise be created under a property
/// that a concurrent request archives at the same moment.
pub async fn create(
    pool: &PgPool,
    workspace_id: Uuid,
    property_id: Uuid,
    unit: &ValidatedUnit,
) -> Result<Option<Unit>, CreateUnitError> {
    let mut tx = pool.begin().await?;

    let is_active_property: Option<bool> = sqlx::query_scalar(
        "SELECT status = 'active' FROM properties WHERE id = $1 AND workspace_id = $2 FOR SHARE",
    )
    .bind(property_id)
    .bind(workspace_id)
    .fetch_optional(&mut *tx)
    .await?;

    if is_active_property != Some(true) {
        return Ok(None);
    }

    let created = insert(&mut *tx, workspace_id, property_id, unit)
        .await
        .map_err(map_insert_error)?;
    tx.commit().await?;
    Ok(Some(created))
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

/// Replaces a unit's own fields — every field is required by the caller,
/// never `workspace_id`, `property_id`, `id`, timestamps, or `status`
/// (status changes only go through [`archive`]). Returns `Ok(None)` if
/// the unit does not exist in this workspace, or if it is archived —
/// archived units are read-only history and cannot be edited back to
/// life.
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
         WHERE id = $9 AND workspace_id = $10 AND status = 'active'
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

#[derive(Debug, thiserror::Error)]
pub enum ArchiveUnitError {
    /// The unit has a rental contract that occupies it now or will in the
    /// future (a confirmed contract, or a terminated one whose effective
    /// end is still in the future) — archiving a unit must never silently
    /// strand (or worse, hide) a current/upcoming tenancy. See
    /// `rental_contracts::unit_has_current_or_future_contract`.
    #[error("unit has a current or future rental contract")]
    HasCurrentOrFutureContract,
    #[error(transparent)]
    Database(#[from] sqlx::Error),
}

/// Archive a unit. Idempotent: archiving an already-archived unit is a
/// successful no-op that returns its current (already archived) row,
/// rather than an error or a second `updated_at` bump. Also archives every
/// active sub-meter of this unit in the same transaction — an archived
/// unit never leaves an active meter behind, the same invariant
/// `utility_meters::create_for_unit` relies on to reject creating a new
/// one under an archived unit.
///
/// The unit row is locked `FOR UPDATE` for the whole check-then-archive
/// sequence, which is what closes the race against a concurrent rental
/// contract creation: `rental_contracts::create_with_parties` locks the
/// same row `FOR SHARE` before it ever inserts a contract, so the two
/// transactions serialize against each other rather than racing — either
/// this archive commits first (and the contract-creation attempt then
/// sees an inactive unit), or the contract commits first (and this
/// archive attempt then sees it and rejects with
/// [`ArchiveUnitError::HasCurrentOrFutureContract`]).
pub async fn archive(
    pool: &PgPool,
    id: Uuid,
    workspace_id: Uuid,
) -> Result<Option<Unit>, ArchiveUnitError> {
    let mut tx = pool.begin().await?;

    let existing = sqlx::query_as::<_, Unit>(&format!(
        "SELECT {UNIT_COLUMNS} FROM units WHERE id = $1 AND workspace_id = $2 FOR UPDATE"
    ))
    .bind(id)
    .bind(workspace_id)
    .fetch_optional(&mut *tx)
    .await?;

    let Some(existing) = existing else {
        return Ok(None);
    };

    if existing.status != "active" {
        // Idempotent no-op: nothing more to check for an already-archived
        // unit.
        tx.commit().await?;
        return Ok(Some(existing));
    }

    if crate::rental_contracts::unit_has_current_or_future_contract(
        &mut *tx,
        existing.id,
        workspace_id,
    )
    .await?
    {
        return Err(ArchiveUnitError::HasCurrentOrFutureContract);
    }

    let archived = sqlx::query_as::<_, Unit>(&format!(
        "UPDATE units SET status = 'archived', updated_at = now()
         WHERE id = $1 AND workspace_id = $2
         RETURNING {UNIT_COLUMNS}"
    ))
    .bind(id)
    .bind(workspace_id)
    .fetch_one(&mut *tx)
    .await?;

    sqlx::query(
        "UPDATE utility_meters SET status = 'archived', updated_at = now()
         WHERE unit_id = $1 AND workspace_id = $2 AND status = 'active'",
    )
    .bind(id)
    .bind(workspace_id)
    .execute(&mut *tx)
    .await?;

    tx.commit().await?;
    Ok(Some(archived))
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

    /// Thin wrapper around [`create`] for tests that always expect the
    /// target property to be active — fails loudly (rather than silently
    /// matching `None`) if that assumption is ever violated.
    async fn create_ok(
        pool: &PgPool,
        workspace_id: Uuid,
        property_id: Uuid,
        unit: &ValidatedUnit,
    ) -> Unit {
        create(pool, workspace_id, property_id, unit)
            .await
            .unwrap()
            .expect("property must exist and be active for this test's setup")
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn create_and_find_round_trip() {
        let pool = test_pool().await;
        let (workspace_id, property) = create_test_property(&pool).await;

        let unit = create_ok(&pool, workspace_id, property.id, &sample_unit("Byt 1")).await;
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

        create_ok(&pool, workspace_id, property.id, &sample_unit("Byt 1")).await;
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

        create_ok(&pool, workspace_id, property_a.id, &sample_unit("Byt 1")).await;
        let in_other_property =
            create(&pool, workspace_id, property_b.id, &sample_unit("Byt 1")).await;
        assert!(in_other_property.is_ok());
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn archived_unit_name_no_longer_reserved() {
        let pool = test_pool().await;
        let (workspace_id, property) = create_test_property(&pool).await;

        let unit = create_ok(&pool, workspace_id, property.id, &sample_unit("Byt 1")).await;
        archive(&pool, unit.id, workspace_id).await.unwrap();

        let recreated = create(&pool, workspace_id, property.id, &sample_unit("Byt 1")).await;
        assert!(recreated.is_ok(), "an archived unit's name may be reused");
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn create_rejects_a_unit_under_an_archived_property() {
        let pool = test_pool().await;
        let (workspace_id, property) = create_test_property(&pool).await;
        properties::archive(&pool, property.id, workspace_id, false)
            .await
            .unwrap();

        let result = create(&pool, workspace_id, property.id, &sample_unit("Byt 1"))
            .await
            .unwrap();
        assert!(
            result.is_none(),
            "an archived property must never gain new units"
        );

        let units = list_active_for_property(&pool, property.id, workspace_id)
            .await
            .unwrap();
        assert!(units.is_empty());
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn create_returns_none_for_an_unknown_property() {
        let pool = test_pool().await;
        let (workspace_id, _property) = create_test_property(&pool).await;

        let result = create(&pool, workspace_id, Uuid::new_v4(), &sample_unit("Byt 1"))
            .await
            .unwrap();
        assert!(result.is_none());
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn update_is_isolated_by_workspace() {
        let pool = test_pool().await;
        let (workspace_id, property) = create_test_property(&pool).await;
        let unit = create_ok(&pool, workspace_id, property.id, &sample_unit("Byt 1")).await;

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
    async fn update_rejects_an_archived_unit() {
        let pool = test_pool().await;
        let (workspace_id, property) = create_test_property(&pool).await;
        let unit = create_ok(&pool, workspace_id, property.id, &sample_unit("Byt 1")).await;
        archive(&pool, unit.id, workspace_id).await.unwrap();

        let result = update(&pool, unit.id, workspace_id, &sample_unit("Renamed"))
            .await
            .unwrap();
        assert!(
            result.is_none(),
            "an archived unit is read-only history and must not be editable"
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
        let unit = create_ok(&pool, workspace_id, property.id, &sample_unit("Byt 1")).await;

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
        let unit = create_ok(&pool, workspace_id, property.id, &sample_unit("Byt 1")).await;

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
    async fn archive_also_archives_the_units_own_sub_meters() {
        let pool = test_pool().await;
        let (workspace_id, property) = create_test_property(&pool).await;
        let unit = create_ok(&pool, workspace_id, property.id, &sample_unit("Byt 1")).await;

        let meter = crate::utility_meters::create_for_unit(
            &pool,
            workspace_id,
            unit.id,
            &domain::utility_meter::validate_new_utility_meter(
                domain::utility_meter::NewUtilityMeter {
                    meter_type: "electricity".to_string(),
                    name: "Elektroměr".to_string(),
                    serial_number: None,
                    measurement_unit: "kWh".to_string(),
                    decimal_places: 0,
                    installed_on: chrono::NaiveDate::from_ymd_opt(2020, 1, 1).unwrap(),
                    removed_on: None,
                },
            )
            .unwrap(),
        )
        .await
        .unwrap()
        .unwrap();

        archive(&pool, unit.id, workspace_id).await.unwrap();

        let archived_meter =
            crate::utility_meters::find_by_id_and_workspace(&pool, meter.id, workspace_id)
                .await
                .unwrap()
                .unwrap();
        assert_eq!(archived_meter.status, "archived");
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

        create_ok(&pool, workspace_id, property.id, &first_floor).await;
        create_ok(&pool, workspace_id, property.id, &ground_floor_a).await;
        create_ok(&pool, workspace_id, property.id, &ground_floor_b).await;
        let to_archive = create_ok(&pool, workspace_id, property.id, &archived_unit).await;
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
