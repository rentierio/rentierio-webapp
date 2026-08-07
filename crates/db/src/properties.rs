//! Property persistence.
//!
//! Every property row belongs to exactly one workspace. Every function in
//! this module takes `workspace_id` explicitly and constrains every query
//! on it — see `.agents/architecture.md`'s workspace-isolation rule. There
//! is no function here that loads, updates, or archives a property using
//! only its `id`.

use chrono::{DateTime, Utc};
use domain::property::ValidatedProperty;
use domain::unit::ValidatedUnit;
use sqlx::FromRow;
use uuid::Uuid;

use crate::units::{self, Unit};
use crate::PgPool;

#[derive(Debug, Clone, FromRow)]
pub struct Property {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub name: String,
    pub street: String,
    pub house_number: String,
    pub address_line_2: Option<String>,
    pub city: String,
    pub postal_code: String,
    pub country_code: String,
    pub note: Option<String>,
    pub status: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

/// A property row together with an aggregated count of its active units —
/// exactly what the properties list endpoint needs, computed in one query
/// rather than one query per property.
#[derive(Debug, Clone, FromRow)]
pub struct PropertyWithActiveUnitCount {
    pub id: Uuid,
    pub name: String,
    pub street: String,
    pub house_number: String,
    pub address_line_2: Option<String>,
    pub city: String,
    pub postal_code: String,
    pub country_code: String,
    pub status: String,
    pub active_unit_count: i64,
}

const PROPERTY_COLUMNS: &str = "id, workspace_id, name, street, house_number, address_line_2, \
     city, postal_code, country_code, note, status, created_at, updated_at";

#[derive(Debug, thiserror::Error)]
pub enum CreatePropertyError {
    #[error("duplicate active unit name in property")]
    DuplicateUnitName,
    #[error(transparent)]
    Database(#[from] sqlx::Error),
}

async fn insert_property<'e, E: sqlx::PgExecutor<'e>>(
    executor: E,
    workspace_id: Uuid,
    property: &ValidatedProperty,
) -> Result<Property, sqlx::Error> {
    sqlx::query_as::<_, Property>(&format!(
        "INSERT INTO properties
             (workspace_id, name, street, house_number, address_line_2, city,
              postal_code, country_code, note)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)
         RETURNING {PROPERTY_COLUMNS}"
    ))
    .bind(workspace_id)
    .bind(&property.name)
    .bind(&property.street)
    .bind(&property.house_number)
    .bind(&property.address_line_2)
    .bind(&property.city)
    .bind(&property.postal_code)
    .bind(&property.country_code)
    .bind(&property.note)
    .fetch_one(executor)
    .await
}

/// Create a property and its initial units atomically: either every insert
/// succeeds and both the property and all units are committed, or nothing
/// is persisted at all. `initial_units` may be empty — the wizard supports
/// "Jednotky doplním později".
pub async fn create_with_units(
    pool: &PgPool,
    workspace_id: Uuid,
    property: &ValidatedProperty,
    initial_units: &[ValidatedUnit],
) -> Result<(Property, Vec<Unit>), CreatePropertyError> {
    let mut tx = pool.begin().await?;

    let created_property = insert_property(&mut *tx, workspace_id, property).await?;

    let mut created_units = Vec::with_capacity(initial_units.len());
    for unit in initial_units {
        let created_unit = units::insert(&mut *tx, workspace_id, created_property.id, unit)
            .await
            .map_err(|err| match units::map_insert_error(err) {
                units::CreateUnitError::DuplicateName => CreatePropertyError::DuplicateUnitName,
                units::CreateUnitError::Database(err) => CreatePropertyError::Database(err),
            })?;
        created_units.push(created_unit);
    }

    tx.commit().await?;
    Ok((created_property, created_units))
}

/// Active properties for a workspace, most recently created first, each
/// with its active unit count.
pub async fn list_active_for_workspace(
    pool: &PgPool,
    workspace_id: Uuid,
) -> Result<Vec<PropertyWithActiveUnitCount>, sqlx::Error> {
    sqlx::query_as::<_, PropertyWithActiveUnitCount>(
        "SELECT p.id, p.name, p.street, p.house_number, p.address_line_2, p.city,
                p.postal_code, p.country_code, p.status,
                COUNT(u.id) FILTER (WHERE u.status = 'active') AS active_unit_count
         FROM properties p
         LEFT JOIN units u ON u.property_id = p.id AND u.workspace_id = p.workspace_id
         WHERE p.workspace_id = $1 AND p.status = 'active'
         GROUP BY p.id
         ORDER BY p.created_at DESC",
    )
    .bind(workspace_id)
    .fetch_all(pool)
    .await
}

pub async fn find_by_id_and_workspace(
    pool: &PgPool,
    id: Uuid,
    workspace_id: Uuid,
) -> Result<Option<Property>, sqlx::Error> {
    sqlx::query_as::<_, Property>(&format!(
        "SELECT {PROPERTY_COLUMNS} FROM properties WHERE id = $1 AND workspace_id = $2"
    ))
    .bind(id)
    .bind(workspace_id)
    .fetch_optional(pool)
    .await
}

/// Replaces a property's own fields — every field is required by the
/// caller, never `workspace_id`, `id`, timestamps, or `status` (status
/// changes only go through [`archive`]).
/// Returns `Ok(None)` if the property does not exist in this workspace, or
/// if it is archived — archived properties are read-only history and
/// cannot be edited back to life.
pub async fn update(
    pool: &PgPool,
    id: Uuid,
    workspace_id: Uuid,
    property: &ValidatedProperty,
) -> Result<Option<Property>, sqlx::Error> {
    sqlx::query_as::<_, Property>(&format!(
        "UPDATE properties
         SET name = $1, street = $2, house_number = $3, address_line_2 = $4,
             city = $5, postal_code = $6, country_code = $7, note = $8,
             updated_at = now()
         WHERE id = $9 AND workspace_id = $10 AND status = 'active'
         RETURNING {PROPERTY_COLUMNS}"
    ))
    .bind(&property.name)
    .bind(&property.street)
    .bind(&property.house_number)
    .bind(&property.address_line_2)
    .bind(&property.city)
    .bind(&property.postal_code)
    .bind(&property.country_code)
    .bind(&property.note)
    .bind(id)
    .bind(workspace_id)
    .fetch_optional(pool)
    .await
}

#[derive(Debug, thiserror::Error)]
pub enum ArchivePropertyError {
    #[error("property not found in workspace")]
    NotFound,
    #[error("property has {active_unit_count} active units")]
    HasActiveUnits { active_unit_count: i64 },
    /// A unit in this property has a rental contract that occupies it now
    /// or will in the future (a confirmed contract, or a terminated one
    /// whose effective end is still in the future). This blocks archival
    /// even with `cascade_archive_units` — a cascade confirmation
    /// authorizes archiving *units*, not silently ending a live or
    /// upcoming tenancy. See
    /// `rental_contracts::property_has_current_or_future_contract`.
    #[error("property has a unit with a current or future rental contract")]
    HasCurrentOrFutureContract,
    #[error(transparent)]
    Database(#[from] sqlx::Error),
}

/// Archive a property. If `cascade_archive_units` is `false` and the
/// property still has active units, nothing is changed and
/// [`ArchivePropertyError::HasActiveUnits`] is returned; the caller must
/// either archive the units first or retry with the cascade flag. If
/// `cascade_archive_units` is `true`, the property and all of its active
/// units are archived together in one transaction. Either way, if any
/// unit in the property has a current-or-future confirmed rental
/// contract, the whole archival is rejected with
/// [`ArchivePropertyError::HasCurrentOrFutureContract`] — never silently
/// skipped or worked around. Once the property itself is archived, every
/// meter belonging to it (its own main meters and every one of its units'
/// sub-meters) is archived too, in the same transaction.
///
/// The existence check, unit locks, active-unit count, and the archival
/// itself all run inside one transaction (with the property row and every
/// one of its unit rows locked via `FOR UPDATE`) so a concurrent request
/// can't race the active-unit or current/future-contract check — the same
/// pairing as `units::archive` versus `rental_contracts::create_with_parties`'s
/// `FOR SHARE` lock on a unit row.
pub async fn archive(
    pool: &PgPool,
    id: Uuid,
    workspace_id: Uuid,
    cascade_archive_units: bool,
) -> Result<Property, ArchivePropertyError> {
    let mut tx = pool.begin().await?;

    let existing = sqlx::query_as::<_, Property>(&format!(
        "SELECT {PROPERTY_COLUMNS} FROM properties WHERE id = $1 AND workspace_id = $2 FOR UPDATE"
    ))
    .bind(id)
    .bind(workspace_id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(ArchivePropertyError::NotFound)?;

    // Lock every unit row of this property so a concurrent
    // `rental_contracts::create_with_parties` (which locks a unit row
    // `FOR SHARE` before inserting) cannot slip a new contract in between
    // this check and the archival below.
    sqlx::query("SELECT id FROM units WHERE property_id = $1 AND workspace_id = $2 FOR UPDATE")
        .bind(existing.id)
        .bind(workspace_id)
        .fetch_all(&mut *tx)
        .await?;

    if crate::rental_contracts::property_has_current_or_future_contract(
        &mut *tx,
        existing.id,
        workspace_id,
    )
    .await?
    {
        return Err(ArchivePropertyError::HasCurrentOrFutureContract);
    }

    if cascade_archive_units {
        sqlx::query(
            "UPDATE units SET status = 'archived', updated_at = now()
             WHERE property_id = $1 AND workspace_id = $2 AND status = 'active'",
        )
        .bind(existing.id)
        .bind(workspace_id)
        .execute(&mut *tx)
        .await?;
    } else {
        let active_unit_count: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM units
             WHERE property_id = $1 AND workspace_id = $2 AND status = 'active'",
        )
        .bind(existing.id)
        .bind(workspace_id)
        .fetch_one(&mut *tx)
        .await?;

        if active_unit_count > 0 {
            return Err(ArchivePropertyError::HasActiveUnits { active_unit_count });
        }
    }

    // Every unit under this property is now archived (either just above, or
    // it already had none/zero active ones). Archive every meter that
    // belongs to the property directly — its own main meters and, since
    // `utility_meters.property_id` is set regardless of `unit_id`, every
    // unit's sub-meters too — so an archived property never leaves an
    // active meter behind, matching `units::archive`'s own cascade.
    sqlx::query(
        "UPDATE utility_meters SET status = 'archived', updated_at = now()
         WHERE property_id = $1 AND workspace_id = $2 AND status = 'active'",
    )
    .bind(existing.id)
    .bind(workspace_id)
    .execute(&mut *tx)
    .await?;

    let archived = sqlx::query_as::<_, Property>(&format!(
        "UPDATE properties SET status = 'archived', updated_at = now()
         WHERE id = $1 AND workspace_id = $2
         RETURNING {PROPERTY_COLUMNS}"
    ))
    .bind(existing.id)
    .bind(workspace_id)
    .fetch_one(&mut *tx)
    .await?;

    tx.commit().await?;
    Ok(archived)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::test_pool;
    use domain::property::NewProperty;
    use domain::unit::NewUnit;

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

    async fn create_workspace(pool: &PgPool) -> Uuid {
        crate::workspaces::create(pool, &format!("Ws {}", Uuid::new_v4()))
            .await
            .unwrap()
            .id
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn creates_a_property_without_units() {
        let pool = test_pool().await;
        let workspace_id = create_workspace(&pool).await;

        let (property, created_units) =
            create_with_units(&pool, workspace_id, &sample_property(), &[])
                .await
                .unwrap();

        assert_eq!(property.workspace_id, workspace_id);
        assert_eq!(property.status, "active");
        assert!(created_units.is_empty());
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn creates_a_property_with_multiple_units_atomically() {
        let pool = test_pool().await;
        let workspace_id = create_workspace(&pool).await;
        let initial_units = vec![
            sample_unit("Byt 1"),
            sample_unit("Byt 2"),
            sample_unit("Garáž"),
        ];

        let (property, created_units) =
            create_with_units(&pool, workspace_id, &sample_property(), &initial_units)
                .await
                .unwrap();

        assert_eq!(created_units.len(), 3);
        for unit in &created_units {
            assert_eq!(unit.property_id, property.id);
            assert_eq!(unit.workspace_id, workspace_id);
        }

        let active = units::list_active_for_property(&pool, property.id, workspace_id)
            .await
            .unwrap();
        assert_eq!(active.len(), 3);
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn rolls_back_the_whole_property_when_a_unit_insert_fails() {
        let pool = test_pool().await;
        let workspace_id = create_workspace(&pool).await;
        // Two units with the same normalized name: the second insert must
        // violate the unique index and roll back the property along with
        // the first (already-inserted) unit.
        let initial_units = vec![sample_unit("Byt 1"), sample_unit("byt 1")];

        let result =
            create_with_units(&pool, workspace_id, &sample_property(), &initial_units).await;
        assert!(matches!(
            result,
            Err(CreatePropertyError::DuplicateUnitName)
        ));

        let properties = list_active_for_workspace(&pool, workspace_id)
            .await
            .unwrap();
        assert!(
            properties.is_empty(),
            "no property record must remain after a failed atomic creation"
        );
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn lists_only_active_properties_for_the_requesting_workspace() {
        let pool = test_pool().await;
        let workspace_a = create_workspace(&pool).await;
        let workspace_b = create_workspace(&pool).await;

        let (property_a, _) = create_with_units(&pool, workspace_a, &sample_property(), &[])
            .await
            .unwrap();
        create_with_units(&pool, workspace_b, &sample_property(), &[])
            .await
            .unwrap();

        let list_a = list_active_for_workspace(&pool, workspace_a).await.unwrap();
        assert_eq!(list_a.len(), 1);
        assert_eq!(list_a[0].id, property_a.id);

        let list_b = list_active_for_workspace(&pool, workspace_b).await.unwrap();
        assert_eq!(list_b.len(), 1);
        assert_ne!(list_b[0].id, property_a.id);
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn active_property_list_counts_only_active_units() {
        let pool = test_pool().await;
        let workspace_id = create_workspace(&pool).await;
        let (property, created_units) = create_with_units(
            &pool,
            workspace_id,
            &sample_property(),
            &[sample_unit("Byt 1"), sample_unit("Byt 2")],
        )
        .await
        .unwrap();

        units::archive(&pool, created_units[0].id, workspace_id)
            .await
            .unwrap();

        let list = list_active_for_workspace(&pool, workspace_id)
            .await
            .unwrap();
        let listed = list.iter().find(|p| p.id == property.id).unwrap();
        assert_eq!(listed.active_unit_count, 1);
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn archived_properties_are_excluded_from_the_default_active_list() {
        let pool = test_pool().await;
        let workspace_id = create_workspace(&pool).await;
        let (property, _) = create_with_units(&pool, workspace_id, &sample_property(), &[])
            .await
            .unwrap();

        archive(&pool, property.id, workspace_id, false)
            .await
            .unwrap();

        let list = list_active_for_workspace(&pool, workspace_id)
            .await
            .unwrap();
        assert!(list.iter().all(|p| p.id != property.id));
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn property_detail_lookup_is_isolated_by_workspace() {
        let pool = test_pool().await;
        let workspace_a = create_workspace(&pool).await;
        let workspace_b = create_workspace(&pool).await;
        let (property, _) = create_with_units(&pool, workspace_a, &sample_property(), &[])
            .await
            .unwrap();

        let found_in_owning_workspace = find_by_id_and_workspace(&pool, property.id, workspace_a)
            .await
            .unwrap();
        assert!(found_in_owning_workspace.is_some());

        let found_in_other_workspace = find_by_id_and_workspace(&pool, property.id, workspace_b)
            .await
            .unwrap();
        assert!(
            found_in_other_workspace.is_none(),
            "workspace B must not be able to load workspace A's property"
        );
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn update_is_isolated_by_workspace() {
        let pool = test_pool().await;
        let workspace_a = create_workspace(&pool).await;
        let workspace_b = create_workspace(&pool).await;
        let (property, _) = create_with_units(&pool, workspace_a, &sample_property(), &[])
            .await
            .unwrap();

        let mut renamed = sample_property();
        renamed.name = "Renamed by wrong workspace".to_string();
        let result = update(&pool, property.id, workspace_b, &renamed)
            .await
            .unwrap();
        assert!(
            result.is_none(),
            "workspace B must not be able to update workspace A's property"
        );

        let still_original = find_by_id_and_workspace(&pool, property.id, workspace_a)
            .await
            .unwrap()
            .unwrap();
        assert_ne!(still_original.name, "Renamed by wrong workspace");
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn update_rejects_an_archived_property() {
        let pool = test_pool().await;
        let workspace_id = create_workspace(&pool).await;
        let (property, _) = create_with_units(&pool, workspace_id, &sample_property(), &[])
            .await
            .unwrap();
        archive(&pool, property.id, workspace_id, false)
            .await
            .unwrap();

        let mut renamed = sample_property();
        renamed.name = "Renamed after archival".to_string();
        let result = update(&pool, property.id, workspace_id, &renamed)
            .await
            .unwrap();
        assert!(
            result.is_none(),
            "an archived property is read-only history and must not be editable"
        );

        let still_original = find_by_id_and_workspace(&pool, property.id, workspace_id)
            .await
            .unwrap()
            .unwrap();
        assert_ne!(still_original.name, "Renamed after archival");
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn archive_is_isolated_by_workspace() {
        let pool = test_pool().await;
        let workspace_a = create_workspace(&pool).await;
        let workspace_b = create_workspace(&pool).await;
        let (property, _) = create_with_units(&pool, workspace_a, &sample_property(), &[])
            .await
            .unwrap();

        let result = archive(&pool, property.id, workspace_b, false).await;
        assert!(matches!(result, Err(ArchivePropertyError::NotFound)));

        let still_active = find_by_id_and_workspace(&pool, property.id, workspace_a)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(still_active.status, "active");
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn archive_rejects_active_units_without_cascade() {
        let pool = test_pool().await;
        let workspace_id = create_workspace(&pool).await;
        let (property, _) = create_with_units(
            &pool,
            workspace_id,
            &sample_property(),
            &[sample_unit("Byt 1")],
        )
        .await
        .unwrap();

        let result = archive(&pool, property.id, workspace_id, false).await;
        assert!(matches!(
            result,
            Err(ArchivePropertyError::HasActiveUnits {
                active_unit_count: 1
            })
        ));

        let still_active = find_by_id_and_workspace(&pool, property.id, workspace_id)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(still_active.status, "active");
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn archive_with_cascade_archives_property_and_active_units() {
        let pool = test_pool().await;
        let workspace_id = create_workspace(&pool).await;
        let (property, created_units) = create_with_units(
            &pool,
            workspace_id,
            &sample_property(),
            &[sample_unit("Byt 1"), sample_unit("Byt 2")],
        )
        .await
        .unwrap();

        let archived_property = archive(&pool, property.id, workspace_id, true)
            .await
            .unwrap();
        assert_eq!(archived_property.status, "archived");

        for unit in &created_units {
            let unit = units::find_by_id_and_workspace(&pool, unit.id, workspace_id)
                .await
                .unwrap()
                .unwrap();
            assert_eq!(unit.status, "archived");
        }
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn archive_also_archives_the_propertys_own_and_its_units_meters() {
        let pool = test_pool().await;
        let workspace_id = create_workspace(&pool).await;
        let (property, created_units) = create_with_units(
            &pool,
            workspace_id,
            &sample_property(),
            &[sample_unit("Byt 1")],
        )
        .await
        .unwrap();

        let new_meter = |name: &str| {
            domain::utility_meter::validate_new_utility_meter(
                domain::utility_meter::NewUtilityMeter {
                    meter_type: "electricity".to_string(),
                    name: name.to_string(),
                    serial_number: None,
                    measurement_unit: "kWh".to_string(),
                    decimal_places: 0,
                    installed_on: chrono::NaiveDate::from_ymd_opt(2020, 1, 1).unwrap(),
                    removed_on: None,
                },
            )
            .unwrap()
        };

        let main_meter = crate::utility_meters::create_for_property(
            &pool,
            workspace_id,
            property.id,
            &new_meter("Hlavní elektroměr"),
        )
        .await
        .unwrap()
        .unwrap();
        let sub_meter = crate::utility_meters::create_for_unit(
            &pool,
            workspace_id,
            created_units[0].id,
            &new_meter("Elektroměr bytu"),
        )
        .await
        .unwrap()
        .unwrap();

        archive(&pool, property.id, workspace_id, true)
            .await
            .unwrap();

        for meter_id in [main_meter.id, sub_meter.id] {
            let meter =
                crate::utility_meters::find_by_id_and_workspace(&pool, meter_id, workspace_id)
                    .await
                    .unwrap()
                    .unwrap();
            assert_eq!(meter.status, "archived");
        }
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn unit_creation_under_a_property_is_isolated_by_workspace() {
        let pool = test_pool().await;
        let workspace_a = create_workspace(&pool).await;
        let workspace_b = create_workspace(&pool).await;
        let (property, _) = create_with_units(&pool, workspace_a, &sample_property(), &[])
            .await
            .unwrap();

        // Workspace B must not be able to resolve workspace A's property id
        // at all, so it can never reach a point where it could create a
        // unit under it.
        let lookup_from_b = find_by_id_and_workspace(&pool, property.id, workspace_b)
            .await
            .unwrap();
        assert!(lookup_from_b.is_none());
    }
}
