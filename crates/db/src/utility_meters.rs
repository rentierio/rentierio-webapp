//! Utility meter persistence.
//!
//! Every meter row belongs to exactly one workspace and to exactly one
//! property (a "main meter") or, optionally, one unit of that property (a
//! "sub-meter" — `unit_id` is set). Every function here takes
//! `workspace_id` explicitly and constrains every query on it — a meter is
//! never loaded, updated, or archived using only its `id`. See
//! `.agents/architecture.md`'s workspace-isolation rule.
//!
//! Meter creation is exposed as two entry points, [`create_for_property`]
//! and [`create_for_unit`], so a caller never supplies a `property_id` that
//! could mismatch a unit's own property — [`create_for_unit`] resolves
//! `property_id` from the unit itself.

use chrono::{DateTime, NaiveDate, Utc};
use domain::utility_meter::{ValidatedUtilityMeter, ValidatedUtilityMeterEdit};
use sqlx::FromRow;
use uuid::Uuid;

use crate::PgPool;

#[derive(Debug, Clone, FromRow)]
pub struct UtilityMeter {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub property_id: Uuid,
    pub unit_id: Option<Uuid>,
    pub meter_type: String,
    pub name: String,
    pub serial_number: Option<String>,
    pub measurement_unit: String,
    pub decimal_places: i16,
    pub installed_on: NaiveDate,
    pub removed_on: Option<NaiveDate>,
    pub status: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

const UTILITY_METER_COLUMNS: &str = "id, workspace_id, property_id, unit_id, meter_type, name, \
     serial_number, measurement_unit, decimal_places, installed_on, removed_on, status, \
     created_at, updated_at";

/// The name of the partial unique index enforcing "unique active serial
/// number per workspace" (see the schema migration). Postgres reports this
/// name in a `unique_violation`'s `constraint` field regardless of whether
/// it was declared as a table constraint or a standalone unique index.
const DUPLICATE_ACTIVE_SERIAL_NUMBER_INDEX: &str = "utility_meters_active_serial_number_unique";

fn is_duplicate_serial_number_violation(err: &sqlx::Error) -> bool {
    matches!(
        err,
        sqlx::Error::Database(db_err)
            if db_err.constraint() == Some(DUPLICATE_ACTIVE_SERIAL_NUMBER_INDEX)
    )
}

#[derive(Debug, thiserror::Error)]
pub enum CreateUtilityMeterError {
    #[error("duplicate active serial number in workspace")]
    DuplicateSerialNumber,
    #[error(transparent)]
    Database(#[from] sqlx::Error),
}

fn map_insert_error(err: sqlx::Error) -> CreateUtilityMeterError {
    if is_duplicate_serial_number_violation(&err) {
        CreateUtilityMeterError::DuplicateSerialNumber
    } else {
        CreateUtilityMeterError::Database(err)
    }
}

async fn insert(
    pool: &PgPool,
    workspace_id: Uuid,
    property_id: Uuid,
    unit_id: Option<Uuid>,
    meter: &ValidatedUtilityMeter,
) -> Result<UtilityMeter, sqlx::Error> {
    sqlx::query_as::<_, UtilityMeter>(&format!(
        "INSERT INTO utility_meters
             (workspace_id, property_id, unit_id, meter_type, name, serial_number,
              measurement_unit, decimal_places, installed_on, removed_on)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)
         RETURNING {UTILITY_METER_COLUMNS}"
    ))
    .bind(workspace_id)
    .bind(property_id)
    .bind(unit_id)
    .bind(meter.meter_type.as_str())
    .bind(&meter.name)
    .bind(&meter.serial_number)
    .bind(&meter.measurement_unit)
    .bind(meter.decimal_places)
    .bind(meter.installed_on)
    .bind(meter.removed_on)
    .fetch_one(pool)
    .await
}

/// Create a main meter under an existing property in this workspace.
/// Returns `Ok(None)` if no such property exists (wrong workspace or
/// unknown id) — a property does not need to be active, since a meter has
/// no bearing on the property's own archival rules.
pub async fn create_for_property(
    pool: &PgPool,
    workspace_id: Uuid,
    property_id: Uuid,
    meter: &ValidatedUtilityMeter,
) -> Result<Option<UtilityMeter>, CreateUtilityMeterError> {
    let exists: Option<bool> =
        sqlx::query_scalar("SELECT true FROM properties WHERE id = $1 AND workspace_id = $2")
            .bind(property_id)
            .bind(workspace_id)
            .fetch_optional(pool)
            .await?;

    if exists != Some(true) {
        return Ok(None);
    }

    let created = insert(pool, workspace_id, property_id, None, meter)
        .await
        .map_err(map_insert_error)?;
    Ok(Some(created))
}

/// Create a sub-meter under an existing unit in this workspace, deriving
/// `property_id` from the unit itself so a sub-meter's property can never
/// mismatch its unit's own property. Returns `Ok(None)` if no such unit
/// exists (wrong workspace or unknown id).
pub async fn create_for_unit(
    pool: &PgPool,
    workspace_id: Uuid,
    unit_id: Uuid,
    meter: &ValidatedUtilityMeter,
) -> Result<Option<UtilityMeter>, CreateUtilityMeterError> {
    let property_id: Option<Uuid> =
        sqlx::query_scalar("SELECT property_id FROM units WHERE id = $1 AND workspace_id = $2")
            .bind(unit_id)
            .bind(workspace_id)
            .fetch_optional(pool)
            .await?;

    let Some(property_id) = property_id else {
        return Ok(None);
    };

    let created = insert(pool, workspace_id, property_id, Some(unit_id), meter)
        .await
        .map_err(map_insert_error)?;
    Ok(Some(created))
}

pub async fn find_by_id_and_workspace(
    pool: &PgPool,
    id: Uuid,
    workspace_id: Uuid,
) -> Result<Option<UtilityMeter>, sqlx::Error> {
    sqlx::query_as::<_, UtilityMeter>(&format!(
        "SELECT {UTILITY_METER_COLUMNS} FROM utility_meters WHERE id = $1 AND workspace_id = $2"
    ))
    .bind(id)
    .bind(workspace_id)
    .fetch_optional(pool)
    .await
}

/// Every meter under a property (main meters and every unit's sub-meters
/// alike), ordered most recently created first.
pub async fn list_for_property_and_workspace(
    pool: &PgPool,
    property_id: Uuid,
    workspace_id: Uuid,
) -> Result<Vec<UtilityMeter>, sqlx::Error> {
    sqlx::query_as::<_, UtilityMeter>(&format!(
        "SELECT {UTILITY_METER_COLUMNS} FROM utility_meters
         WHERE property_id = $1 AND workspace_id = $2
         ORDER BY created_at DESC"
    ))
    .bind(property_id)
    .bind(workspace_id)
    .fetch_all(pool)
    .await
}

/// A single unit's own sub-meters only (never that unit's property's main
/// meters), ordered most recently created first.
pub async fn list_for_unit_and_workspace(
    pool: &PgPool,
    unit_id: Uuid,
    workspace_id: Uuid,
) -> Result<Vec<UtilityMeter>, sqlx::Error> {
    sqlx::query_as::<_, UtilityMeter>(&format!(
        "SELECT {UTILITY_METER_COLUMNS} FROM utility_meters
         WHERE unit_id = $1 AND workspace_id = $2
         ORDER BY created_at DESC"
    ))
    .bind(unit_id)
    .bind(workspace_id)
    .fetch_all(pool)
    .await
}

/// Replaces a meter's own editable fields — never `workspace_id`,
/// `property_id`, `unit_id`, `id`, `meter_type`, timestamps, or `status`
/// (status changes only go through [`archive`]; scope and type are fixed
/// at creation — see this module's doc comment). Returns `Ok(None)` if the
/// meter does not exist in this workspace, or if it is archived — archived
/// meters are read-only history and cannot be edited back to life.
pub async fn update(
    pool: &PgPool,
    id: Uuid,
    workspace_id: Uuid,
    edit: &ValidatedUtilityMeterEdit,
) -> Result<Option<UtilityMeter>, CreateUtilityMeterError> {
    sqlx::query_as::<_, UtilityMeter>(&format!(
        "UPDATE utility_meters
         SET name = $1, serial_number = $2, measurement_unit = $3, decimal_places = $4,
             installed_on = $5, removed_on = $6, updated_at = now()
         WHERE id = $7 AND workspace_id = $8 AND status = 'active'
         RETURNING {UTILITY_METER_COLUMNS}"
    ))
    .bind(&edit.name)
    .bind(&edit.serial_number)
    .bind(&edit.measurement_unit)
    .bind(edit.decimal_places)
    .bind(edit.installed_on)
    .bind(edit.removed_on)
    .bind(id)
    .bind(workspace_id)
    .fetch_optional(pool)
    .await
    .map_err(map_insert_error)
}

/// Archive a meter. Idempotent: archiving an already-archived meter is a
/// successful no-op that returns its current (already archived) row,
/// rather than an error or a second `updated_at` bump. No child table
/// (readings) exists yet, so unlike `units::archive`/`properties::archive`
/// there is no dependency check to perform here.
pub async fn archive(
    pool: &PgPool,
    id: Uuid,
    workspace_id: Uuid,
) -> Result<Option<UtilityMeter>, sqlx::Error> {
    let mut tx = pool.begin().await?;

    let existing = sqlx::query_as::<_, UtilityMeter>(&format!(
        "SELECT {UTILITY_METER_COLUMNS} FROM utility_meters WHERE id = $1 AND workspace_id = $2 FOR UPDATE"
    ))
    .bind(id)
    .bind(workspace_id)
    .fetch_optional(&mut *tx)
    .await?;

    let Some(existing) = existing else {
        return Ok(None);
    };

    if existing.status != "active" {
        tx.commit().await?;
        return Ok(Some(existing));
    }

    let archived = sqlx::query_as::<_, UtilityMeter>(&format!(
        "UPDATE utility_meters SET status = 'archived', updated_at = now()
         WHERE id = $1 AND workspace_id = $2
         RETURNING {UTILITY_METER_COLUMNS}"
    ))
    .bind(id)
    .bind(workspace_id)
    .fetch_one(&mut *tx)
    .await?;

    tx.commit().await?;
    Ok(Some(archived))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::test_pool;
    use domain::property::NewProperty;
    use domain::unit::NewUnit;
    use domain::utility_meter::NewUtilityMeter;

    fn sample_property() -> domain::property::ValidatedProperty {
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

    fn sample_unit(name: &str) -> domain::unit::ValidatedUnit {
        domain::unit::validate_new_unit(NewUnit {
            name: name.to_string(),
            unit_number: None,
            unit_type: "apartment".to_string(),
            floor_number: Some(0),
            floor_label: None,
            disposition: None,
            area_m2: None,
            note: None,
        })
        .unwrap()
    }

    fn sample_meter(serial_number: Option<&str>) -> ValidatedUtilityMeter {
        domain::utility_meter::validate_new_utility_meter(NewUtilityMeter {
            meter_type: "electricity".to_string(),
            name: "Elektroměr".to_string(),
            serial_number: serial_number.map(|s| s.to_string()),
            measurement_unit: "kWh".to_string(),
            decimal_places: 0,
            installed_on: NaiveDate::from_ymd_opt(2020, 1, 1).unwrap(),
            removed_on: None,
        })
        .unwrap()
    }

    async fn setup_workspace_property_and_unit(pool: &PgPool) -> (Uuid, Uuid, Uuid) {
        let workspace = crate::workspaces::create(pool, &format!("Ws {}", Uuid::new_v4()))
            .await
            .unwrap();
        let (property, units) = crate::properties::create_with_units(
            pool,
            workspace.id,
            &sample_property(),
            &[sample_unit("Byt 1")],
        )
        .await
        .unwrap();
        (workspace.id, property.id, units[0].id)
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn creates_a_main_meter_for_a_property() {
        let pool = test_pool().await;
        let (workspace_id, property_id, _unit_id) = setup_workspace_property_and_unit(&pool).await;

        let meter = create_for_property(&pool, workspace_id, property_id, &sample_meter(None))
            .await
            .unwrap()
            .expect("property exists");

        assert_eq!(meter.property_id, property_id);
        assert_eq!(meter.unit_id, None);
        assert_eq!(meter.status, "active");
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn creates_a_sub_meter_for_a_unit_and_derives_its_property() {
        let pool = test_pool().await;
        let (workspace_id, property_id, unit_id) = setup_workspace_property_and_unit(&pool).await;

        let meter = create_for_unit(&pool, workspace_id, unit_id, &sample_meter(None))
            .await
            .unwrap()
            .expect("unit exists");

        assert_eq!(meter.property_id, property_id);
        assert_eq!(meter.unit_id, Some(unit_id));
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn create_for_property_returns_none_for_an_unknown_property() {
        let pool = test_pool().await;
        let (workspace_id, _property_id, _unit_id) = setup_workspace_property_and_unit(&pool).await;

        let result = create_for_property(&pool, workspace_id, Uuid::new_v4(), &sample_meter(None))
            .await
            .unwrap();
        assert!(result.is_none());
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn create_for_unit_returns_none_for_an_unknown_unit() {
        let pool = test_pool().await;
        let (workspace_id, _property_id, _unit_id) = setup_workspace_property_and_unit(&pool).await;

        let result = create_for_unit(&pool, workspace_id, Uuid::new_v4(), &sample_meter(None))
            .await
            .unwrap();
        assert!(result.is_none());
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn create_is_isolated_by_workspace() {
        let pool = test_pool().await;
        let (_workspace_id, property_id, unit_id) = setup_workspace_property_and_unit(&pool).await;
        let other_workspace = crate::workspaces::create(&pool, &format!("Ws {}", Uuid::new_v4()))
            .await
            .unwrap();

        let for_property =
            create_for_property(&pool, other_workspace.id, property_id, &sample_meter(None))
                .await
                .unwrap();
        assert!(for_property.is_none());

        let for_unit = create_for_unit(&pool, other_workspace.id, unit_id, &sample_meter(None))
            .await
            .unwrap();
        assert!(for_unit.is_none());
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn duplicate_active_serial_number_in_workspace_is_rejected() {
        let pool = test_pool().await;
        let (workspace_id, property_id, _unit_id) = setup_workspace_property_and_unit(&pool).await;

        create_for_property(
            &pool,
            workspace_id,
            property_id,
            &sample_meter(Some("SN-1")),
        )
        .await
        .unwrap()
        .unwrap();
        let result = create_for_property(
            &pool,
            workspace_id,
            property_id,
            &sample_meter(Some("sn-1")),
        )
        .await;
        assert!(matches!(
            result,
            Err(CreateUtilityMeterError::DuplicateSerialNumber)
        ));
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn archived_serial_number_no_longer_reserved() {
        let pool = test_pool().await;
        let (workspace_id, property_id, _unit_id) = setup_workspace_property_and_unit(&pool).await;

        let meter = create_for_property(
            &pool,
            workspace_id,
            property_id,
            &sample_meter(Some("SN-1")),
        )
        .await
        .unwrap()
        .unwrap();
        archive(&pool, meter.id, workspace_id).await.unwrap();

        let recreated = create_for_property(
            &pool,
            workspace_id,
            property_id,
            &sample_meter(Some("SN-1")),
        )
        .await;
        assert!(recreated.is_ok());
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn find_by_id_is_isolated_by_workspace() {
        let pool = test_pool().await;
        let (workspace_id, property_id, _unit_id) = setup_workspace_property_and_unit(&pool).await;
        let meter = create_for_property(&pool, workspace_id, property_id, &sample_meter(None))
            .await
            .unwrap()
            .unwrap();
        let other_workspace = crate::workspaces::create(&pool, &format!("Ws {}", Uuid::new_v4()))
            .await
            .unwrap();

        let found = find_by_id_and_workspace(&pool, meter.id, workspace_id)
            .await
            .unwrap();
        assert!(found.is_some());

        let not_found = find_by_id_and_workspace(&pool, meter.id, other_workspace.id)
            .await
            .unwrap();
        assert!(not_found.is_none());
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn list_for_property_includes_main_and_sub_meters() {
        let pool = test_pool().await;
        let (workspace_id, property_id, unit_id) = setup_workspace_property_and_unit(&pool).await;

        create_for_property(
            &pool,
            workspace_id,
            property_id,
            &sample_meter(Some("MAIN-1")),
        )
        .await
        .unwrap()
        .unwrap();
        create_for_unit(&pool, workspace_id, unit_id, &sample_meter(Some("SUB-1")))
            .await
            .unwrap()
            .unwrap();

        let all = list_for_property_and_workspace(&pool, property_id, workspace_id)
            .await
            .unwrap();
        assert_eq!(all.len(), 2);

        let unit_only = list_for_unit_and_workspace(&pool, unit_id, workspace_id)
            .await
            .unwrap();
        assert_eq!(unit_only.len(), 1);
        assert_eq!(unit_only[0].unit_id, Some(unit_id));
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn update_rejects_an_archived_meter() {
        let pool = test_pool().await;
        let (workspace_id, property_id, _unit_id) = setup_workspace_property_and_unit(&pool).await;
        let meter = create_for_property(&pool, workspace_id, property_id, &sample_meter(None))
            .await
            .unwrap()
            .unwrap();
        archive(&pool, meter.id, workspace_id).await.unwrap();

        let edit = domain::utility_meter::validate_utility_meter_edit(
            domain::utility_meter::UtilityMeterEdit {
                name: "Renamed".to_string(),
                serial_number: None,
                measurement_unit: "kWh".to_string(),
                decimal_places: 0,
                installed_on: meter.installed_on,
                removed_on: None,
            },
        )
        .unwrap();

        let result = update(&pool, meter.id, workspace_id, &edit).await.unwrap();
        assert!(result.is_none());
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn update_is_isolated_by_workspace() {
        let pool = test_pool().await;
        let (workspace_id, property_id, _unit_id) = setup_workspace_property_and_unit(&pool).await;
        let meter = create_for_property(&pool, workspace_id, property_id, &sample_meter(None))
            .await
            .unwrap()
            .unwrap();
        let other_workspace = crate::workspaces::create(&pool, &format!("Ws {}", Uuid::new_v4()))
            .await
            .unwrap();

        let edit = domain::utility_meter::validate_utility_meter_edit(
            domain::utility_meter::UtilityMeterEdit {
                name: "Renamed".to_string(),
                serial_number: None,
                measurement_unit: "kWh".to_string(),
                decimal_places: 0,
                installed_on: meter.installed_on,
                removed_on: None,
            },
        )
        .unwrap();

        let result = update(&pool, meter.id, other_workspace.id, &edit)
            .await
            .unwrap();
        assert!(result.is_none());
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn archive_is_idempotent_and_isolated_by_workspace() {
        let pool = test_pool().await;
        let (workspace_id, property_id, _unit_id) = setup_workspace_property_and_unit(&pool).await;
        let meter = create_for_property(&pool, workspace_id, property_id, &sample_meter(None))
            .await
            .unwrap()
            .unwrap();
        let other_workspace = crate::workspaces::create(&pool, &format!("Ws {}", Uuid::new_v4()))
            .await
            .unwrap();

        let cross_workspace = archive(&pool, meter.id, other_workspace.id).await.unwrap();
        assert!(cross_workspace.is_none());

        let first = archive(&pool, meter.id, workspace_id)
            .await
            .unwrap()
            .unwrap();
        let second = archive(&pool, meter.id, workspace_id)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(first.status, "archived");
        assert_eq!(second.status, "archived");
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn database_rejects_sub_meter_whose_unit_belongs_to_a_different_property() {
        let pool = test_pool().await;
        let (workspace_id, _property_id, _unit_id) = setup_workspace_property_and_unit(&pool).await;
        let (other_property, other_units) = crate::properties::create_with_units(
            &pool,
            workspace_id,
            &sample_property(),
            &[sample_unit("Byt 2")],
        )
        .await
        .unwrap();

        // Bypass the application layer entirely: attempt to insert a meter
        // whose unit_id belongs to a different property than the one named
        // in property_id. The composite foreign key utility_meters(unit_id,
        // property_id, workspace_id) -> units(id, property_id, workspace_id)
        // must reject this at the database level.
        let mismatched_property_id = Uuid::new_v4();
        let result = sqlx::query(
            "INSERT INTO utility_meters
                 (workspace_id, property_id, unit_id, meter_type, name, measurement_unit,
                  decimal_places, installed_on)
             VALUES ($1, $2, $3, 'electricity', 'Mismatched', 'kWh', 0, CURRENT_DATE)",
        )
        .bind(workspace_id)
        .bind(mismatched_property_id)
        .bind(other_units[0].id)
        .execute(&pool)
        .await;
        // Silence "unused" warnings for the property created only to own
        // the mismatched unit.
        let _ = other_property.id;

        let err = result.expect_err("mismatched unit/property must be rejected");
        let db_err = err.as_database_error().expect("expected a database error");
        assert_eq!(db_err.code().as_deref(), Some("23503"));
    }
}
