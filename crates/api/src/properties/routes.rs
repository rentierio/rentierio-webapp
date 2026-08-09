//! Property and unit HTTP handlers:
//!
//! ```text
//! GET    /properties
//! POST   /properties
//! GET    /properties/:property_id
//! PATCH  /properties/:property_id
//! POST   /properties/:property_id/archive
//! GET    /properties/:property_id/units
//! POST   /properties/:property_id/units
//! GET    /units/:unit_id
//! PATCH  /units/:unit_id
//! POST   /units/:unit_id/archive
//! ```
//!
//! Every handler here takes [`AuthContext`] and passes its `workspace_id`
//! into every `db` call — see the module doc comment on the parent module.

use axum::extract::State;
use axum::http::StatusCode;
use axum::Json;
use chrono::{DateTime, Utc};
use domain::property::PropertyStatus;
use domain::unit::UnitStatus;
use domain::validation::FieldError;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::auth::context::AuthContext;
use crate::error::{ApiError, AppJson, AppPath};
use crate::state::AppState;

fn map_db_error(context: &'static str, err: db::Error) -> ApiError {
    tracing::error!(error = %err, context, "database error");
    ApiError::ServiceUnavailable
}

fn map_create_unit_error(context: &'static str, err: db::units::CreateUnitError) -> ApiError {
    match err {
        db::units::CreateUnitError::DuplicateName => ApiError::DuplicateUnitName,
        db::units::CreateUnitError::Database(err) => map_db_error(context, err),
    }
}

// ---------------------------------------------------------------------
// Shared request/response payloads
// ---------------------------------------------------------------------

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PropertyInput {
    pub name: String,
    pub street: String,
    pub house_number: String,
    pub address_line_2: Option<String>,
    pub city: String,
    pub postal_code: String,
    pub country_code: String,
    pub note: Option<String>,
}

impl From<PropertyInput> for domain::property::NewProperty {
    fn from(input: PropertyInput) -> Self {
        domain::property::NewProperty {
            name: input.name,
            street: input.street,
            house_number: input.house_number,
            address_line_2: input.address_line_2,
            city: input.city,
            postal_code: input.postal_code,
            country_code: input.country_code,
            note: input.note,
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UnitInput {
    pub name: String,
    pub unit_number: Option<String>,
    pub unit_type: String,
    pub floor_number: Option<i32>,
    pub floor_label: Option<String>,
    pub disposition: Option<String>,
    pub area_m2: Option<f64>,
    pub note: Option<String>,
}

impl From<UnitInput> for domain::unit::NewUnit {
    fn from(input: UnitInput) -> Self {
        domain::unit::NewUnit {
            name: input.name,
            unit_number: input.unit_number,
            unit_type: input.unit_type,
            floor_number: input.floor_number,
            floor_label: input.floor_label,
            disposition: input.disposition,
            area_m2: input.area_m2,
            note: input.note,
        }
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PropertySummary {
    pub id: Uuid,
    pub name: String,
    pub formatted_address: String,
    pub active_unit_count: i64,
    pub status: PropertyStatus,
}

impl From<db::properties::PropertyWithActiveUnitCount> for PropertySummary {
    fn from(row: db::properties::PropertyWithActiveUnitCount) -> Self {
        let formatted_address = domain::property::format_address_parts(
            &row.street,
            &row.house_number,
            row.address_line_2.as_deref(),
            &row.city,
            &row.postal_code,
            &row.country_code,
        );
        PropertySummary {
            id: row.id,
            name: row.name,
            formatted_address,
            active_unit_count: row.active_unit_count,
            status: row.status.parse().expect(
                "status column always holds a value the PropertyStatus CHECK constraint allows",
            ),
        }
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PropertyListResponse {
    pub properties: Vec<PropertySummary>,
}

/// A unit's currently active tenant, if any — derived on every read from
/// its current rental contract (see `db::rental_contracts::
/// list_current_tenants_for_units`), never stored on the unit itself.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CurrentTenantSummary {
    pub contract_id: Uuid,
    pub first_name: String,
    pub last_name: String,
}

impl From<db::rental_contracts::UnitCurrentTenant> for CurrentTenantSummary {
    fn from(tenant: db::rental_contracts::UnitCurrentTenant) -> Self {
        CurrentTenantSummary {
            contract_id: tenant.contract_id,
            first_name: tenant.first_name,
            last_name: tenant.last_name,
        }
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UnitSummary {
    pub id: Uuid,
    pub property_id: Uuid,
    pub name: String,
    pub unit_number: Option<String>,
    pub unit_type: String,
    pub floor_number: Option<i32>,
    pub floor_label: Option<String>,
    pub disposition: Option<String>,
    pub area_m2: Option<f64>,
    pub note: Option<String>,
    pub status: UnitStatus,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    /// Only ever populated by the property-detail response
    /// (`build_property_detail`) — every other handler that builds a
    /// `UnitSummary` (create/get/update/archive a single unit) has no
    /// occasion to show it and leaves it `None` via this `From` impl's own
    /// default, rather than running the extra lookup for no reason.
    pub current_tenant: Option<CurrentTenantSummary>,
}

impl From<db::units::Unit> for UnitSummary {
    fn from(unit: db::units::Unit) -> Self {
        UnitSummary {
            id: unit.id,
            property_id: unit.property_id,
            name: unit.name,
            unit_number: unit.unit_number,
            unit_type: unit.unit_type,
            floor_number: unit.floor_number,
            floor_label: unit.floor_label,
            disposition: unit.disposition,
            area_m2: unit.area_m2,
            note: unit.note,
            status: unit.status.parse().expect(
                "status column always holds a value the UnitStatus CHECK constraint allows",
            ),
            created_at: unit.created_at,
            updated_at: unit.updated_at,
            current_tenant: None,
        }
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UnitListResponse {
    pub units: Vec<UnitSummary>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PropertyDetailResponse {
    pub id: Uuid,
    pub name: String,
    pub street: String,
    pub house_number: String,
    pub address_line_2: Option<String>,
    pub city: String,
    pub postal_code: String,
    pub country_code: String,
    pub note: Option<String>,
    pub status: PropertyStatus,
    pub formatted_address: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub units: Vec<UnitSummary>,
}

/// Builds the full property-detail response, including each unit's derived
/// `currentTenant` — a single code path used by every handler that returns
/// `PropertyDetailResponse` (create/get/update/archive), so none of them can
/// drift out of sync on how that's computed. For a brand-new property
/// (`create_property`) this lookup always legitimately comes back empty
/// (a unit that didn't exist a moment ago cannot yet have a contract) —
/// there is no special-casing to skip it, just the same real query.
async fn build_property_detail(
    pool: &db::PgPool,
    workspace_id: Uuid,
    property: db::properties::Property,
    units: Vec<db::units::Unit>,
) -> Result<PropertyDetailResponse, ApiError> {
    let unit_ids: Vec<Uuid> = units.iter().map(|unit| unit.id).collect();
    let tenants =
        db::rental_contracts::list_current_tenants_for_units(pool, &unit_ids, workspace_id)
            .await
            .map_err(|err| map_db_error("loading current tenants for units", err))?;
    let mut tenants_by_unit: std::collections::HashMap<
        Uuid,
        db::rental_contracts::UnitCurrentTenant,
    > = tenants
        .into_iter()
        .map(|tenant| (tenant.unit_id, tenant))
        .collect();

    let formatted_address = domain::property::format_address_parts(
        &property.street,
        &property.house_number,
        property.address_line_2.as_deref(),
        &property.city,
        &property.postal_code,
        &property.country_code,
    );
    Ok(PropertyDetailResponse {
        id: property.id,
        name: property.name,
        street: property.street,
        house_number: property.house_number,
        address_line_2: property.address_line_2,
        city: property.city,
        postal_code: property.postal_code,
        country_code: property.country_code,
        note: property.note,
        status: property.status.parse().expect(
            "status column always holds a value the PropertyStatus CHECK constraint allows",
        ),
        formatted_address,
        created_at: property.created_at,
        updated_at: property.updated_at,
        units: units
            .into_iter()
            .map(|unit| {
                let current_tenant = tenants_by_unit
                    .remove(&unit.id)
                    .map(CurrentTenantSummary::from);
                UnitSummary {
                    current_tenant,
                    ..UnitSummary::from(unit)
                }
            })
            .collect(),
    })
}

/// Load a property's active units, ordered by floor then name — every
/// property-detail-shaped response needs this beyond the property row
/// itself.
async fn load_units_for_detail(
    state: &AppState,
    property_id: Uuid,
    workspace_id: Uuid,
) -> Result<Vec<db::units::Unit>, ApiError> {
    db::units::list_active_for_property(&state.db_pool, property_id, workspace_id)
        .await
        .map_err(|err| map_db_error("listing active units for property", err))
}

// ---------------------------------------------------------------------
// GET /properties
// ---------------------------------------------------------------------

pub async fn list_properties(
    State(state): State<AppState>,
    ctx: AuthContext,
) -> Result<Json<PropertyListResponse>, ApiError> {
    let rows = db::properties::list_active_for_workspace(&state.db_pool, ctx.workspace_id)
        .await
        .map_err(|err| map_db_error("listing active properties", err))?;

    Ok(Json(PropertyListResponse {
        properties: rows.into_iter().map(PropertySummary::from).collect(),
    }))
}

// ---------------------------------------------------------------------
// POST /properties
// ---------------------------------------------------------------------

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreatePropertyRequest {
    pub property: PropertyInput,
    #[serde(default)]
    pub units: Vec<UnitInput>,
}

/// Validate the property and every initial unit, then persist all of it in
/// one atomic transaction (see `db::properties::create_with_units`).
/// Nothing is written to the database at any earlier wizard step — this is
/// the only handler that ever inserts a `properties` row.
pub async fn create_property(
    State(state): State<AppState>,
    ctx: AuthContext,
    AppJson(body): AppJson<CreatePropertyRequest>,
) -> Result<(StatusCode, Json<PropertyDetailResponse>), ApiError> {
    let mut errors: Vec<FieldError> = Vec::new();

    if body.units.len() > domain::unit::MAX_UNITS_PER_CREATE_REQUEST {
        errors.push(FieldError::new(
            "units",
            "too_many_units",
            format!(
                "A property may be created with at most {} units at a time.",
                domain::unit::MAX_UNITS_PER_CREATE_REQUEST
            ),
        ));
        return Err(ApiError::ValidationFailed(errors));
    }

    let validated_property = match domain::property::validate_new_property(body.property.into()) {
        Ok(property) => Some(property),
        Err(field_errors) => {
            errors.extend(field_errors);
            None
        }
    };

    let mut validated_units = Vec::with_capacity(body.units.len());
    for (index, unit_input) in body.units.into_iter().enumerate() {
        match domain::unit::validate_new_unit(unit_input.into()) {
            Ok(unit) => validated_units.push(unit),
            Err(field_errors) => {
                errors.extend(field_errors.into_iter().map(|field_error| {
                    FieldError::new(
                        format!("units[{index}].{}", field_error.field),
                        field_error.code,
                        field_error.message,
                    )
                }));
            }
        }
    }

    // Only meaningful once every unit validated individually — otherwise
    // `validated_units`'s indices no longer line up with the request's.
    if errors.is_empty() {
        for index in domain::unit::duplicate_active_name_indices(&validated_units) {
            errors.push(FieldError::new(
                format!("units[{index}].name"),
                "duplicate_name",
                "A unit with this name is already listed for this property.",
            ));
        }
    }

    if !errors.is_empty() {
        return Err(ApiError::ValidationFailed(errors));
    }

    let validated_property = validated_property.expect("validated above: errors is empty");

    let (property, units) = db::properties::create_with_units(
        &state.db_pool,
        ctx.workspace_id,
        &validated_property,
        &validated_units,
    )
    .await
    .map_err(|err| match err {
        db::properties::CreatePropertyError::DuplicateUnitName => ApiError::DuplicateUnitName,
        db::properties::CreatePropertyError::Database(err) => {
            map_db_error("creating property with units", err)
        }
    })?;

    let detail = build_property_detail(&state.db_pool, ctx.workspace_id, property, units).await?;
    Ok((StatusCode::CREATED, Json(detail)))
}

// ---------------------------------------------------------------------
// GET /properties/:property_id
// ---------------------------------------------------------------------

pub async fn get_property(
    State(state): State<AppState>,
    ctx: AuthContext,
    AppPath(property_id): AppPath<Uuid>,
) -> Result<Json<PropertyDetailResponse>, ApiError> {
    let property =
        db::properties::find_by_id_and_workspace(&state.db_pool, property_id, ctx.workspace_id)
            .await
            .map_err(|err| map_db_error("loading property", err))?
            .ok_or(ApiError::PropertyNotFound)?;

    let units = load_units_for_detail(&state, property.id, ctx.workspace_id).await?;

    let detail = build_property_detail(&state.db_pool, ctx.workspace_id, property, units).await?;
    Ok(Json(detail))
}

// ---------------------------------------------------------------------
// PATCH /properties/:property_id
// ---------------------------------------------------------------------

/// Replaces a property's own editable fields (name, address, note) —
/// every field is required in the body, same as `POST /properties`; there
/// is no field-level partial update despite the HTTP method. Workspace,
/// id, timestamps, and status are never accepted here — status changes
/// only go through `POST /properties/:property_id/archive`.
pub async fn update_property(
    State(state): State<AppState>,
    ctx: AuthContext,
    AppPath(property_id): AppPath<Uuid>,
    AppJson(body): AppJson<PropertyInput>,
) -> Result<Json<PropertyDetailResponse>, ApiError> {
    let validated =
        domain::property::validate_new_property(body.into()).map_err(ApiError::ValidationFailed)?;

    let property =
        db::properties::update(&state.db_pool, property_id, ctx.workspace_id, &validated)
            .await
            .map_err(|err| map_db_error("updating property", err))?
            .ok_or(ApiError::PropertyNotFound)?;

    let units = load_units_for_detail(&state, property.id, ctx.workspace_id).await?;

    let detail = build_property_detail(&state.db_pool, ctx.workspace_id, property, units).await?;
    Ok(Json(detail))
}

// ---------------------------------------------------------------------
// POST /properties/:property_id/archive
// ---------------------------------------------------------------------

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ArchivePropertyRequest {
    /// If `false` (the default) and the property still has active units,
    /// the request is rejected with `property_has_active_units` instead of
    /// silently archiving them.
    #[serde(default)]
    pub cascade_archive_units: bool,
}

pub async fn archive_property(
    State(state): State<AppState>,
    ctx: AuthContext,
    AppPath(property_id): AppPath<Uuid>,
    // Every field defaults, so a client that sends no body at all (or an
    // empty one) is treated the same as an explicit `{"cascadeArchiveUnits":
    // false}` — only a malformed non-empty body should be rejected, not a
    // merely absent one.
    body: Option<AppJson<ArchivePropertyRequest>>,
) -> Result<Json<PropertyDetailResponse>, ApiError> {
    let cascade_archive_units = body
        .map(|AppJson(b)| b.cascade_archive_units)
        .unwrap_or_default();

    let property = db::properties::archive(
        &state.db_pool,
        property_id,
        ctx.workspace_id,
        cascade_archive_units,
    )
    .await
    .map_err(|err| match err {
        db::properties::ArchivePropertyError::NotFound => ApiError::PropertyNotFound,
        db::properties::ArchivePropertyError::HasActiveUnits { active_unit_count } => {
            ApiError::PropertyHasActiveUnits { active_unit_count }
        }
        db::properties::ArchivePropertyError::HasCurrentOrFutureContract => {
            ApiError::PropertyHasCurrentOrFutureContract
        }
        db::properties::ArchivePropertyError::Database(err) => {
            map_db_error("archiving property", err)
        }
    })?;

    let units = load_units_for_detail(&state, property.id, ctx.workspace_id).await?;

    let detail = build_property_detail(&state.db_pool, ctx.workspace_id, property, units).await?;
    Ok(Json(detail))
}

// ---------------------------------------------------------------------
// GET /properties/:property_id/units
// ---------------------------------------------------------------------

pub async fn list_units(
    State(state): State<AppState>,
    ctx: AuthContext,
    AppPath(property_id): AppPath<Uuid>,
) -> Result<Json<UnitListResponse>, ApiError> {
    // Resolve the property through a workspace-scoped lookup first, so a
    // property id from another workspace can never be used to enumerate
    // that workspace's units.
    db::properties::find_by_id_and_workspace(&state.db_pool, property_id, ctx.workspace_id)
        .await
        .map_err(|err| map_db_error("loading property for unit listing", err))?
        .ok_or(ApiError::PropertyNotFound)?;

    let units = db::units::list_active_for_property(&state.db_pool, property_id, ctx.workspace_id)
        .await
        .map_err(|err| map_db_error("listing units for property", err))?;

    Ok(Json(UnitListResponse {
        units: units.into_iter().map(UnitSummary::from).collect(),
    }))
}

// ---------------------------------------------------------------------
// POST /properties/:property_id/units
// ---------------------------------------------------------------------

/// The property lookup, its active-status check, and the unit insert all
/// happen inside `db::units::create`'s own transaction (with the property
/// row locked) — see that function's doc comment for why: it closes a race
/// against a concurrent archive that a separate pre-check here could not.
/// A property that doesn't exist in this workspace or is archived both
/// surface the same `PropertyNotFound` — archived properties are read-only
/// and never gain new units.
pub async fn create_unit(
    State(state): State<AppState>,
    ctx: AuthContext,
    AppPath(property_id): AppPath<Uuid>,
    AppJson(body): AppJson<UnitInput>,
) -> Result<(StatusCode, Json<UnitSummary>), ApiError> {
    let validated =
        domain::unit::validate_new_unit(body.into()).map_err(ApiError::ValidationFailed)?;

    let unit = db::units::create(&state.db_pool, ctx.workspace_id, property_id, &validated)
        .await
        .map_err(|err| map_create_unit_error("creating unit", err))?
        .ok_or(ApiError::PropertyNotFound)?;

    Ok((StatusCode::CREATED, Json(UnitSummary::from(unit))))
}

// ---------------------------------------------------------------------
// GET /units/:unit_id
// ---------------------------------------------------------------------

pub async fn get_unit(
    State(state): State<AppState>,
    ctx: AuthContext,
    AppPath(unit_id): AppPath<Uuid>,
) -> Result<Json<UnitSummary>, ApiError> {
    let unit = db::units::find_by_id_and_workspace(&state.db_pool, unit_id, ctx.workspace_id)
        .await
        .map_err(|err| map_db_error("loading unit", err))?
        .ok_or(ApiError::UnitNotFound)?;

    Ok(Json(UnitSummary::from(unit)))
}

// ---------------------------------------------------------------------
// PATCH /units/:unit_id
// ---------------------------------------------------------------------

/// Replaces a unit's own editable fields — every field is required in the
/// body, same as `POST /properties/:property_id/units`; there is no
/// field-level partial update despite the HTTP method. Workspace,
/// property, id, timestamps, and status are never accepted here — status
/// changes only go through `POST /units/:unit_id/archive`.
pub async fn update_unit(
    State(state): State<AppState>,
    ctx: AuthContext,
    AppPath(unit_id): AppPath<Uuid>,
    AppJson(body): AppJson<UnitInput>,
) -> Result<Json<UnitSummary>, ApiError> {
    let validated =
        domain::unit::validate_new_unit(body.into()).map_err(ApiError::ValidationFailed)?;

    let unit = db::units::update(&state.db_pool, unit_id, ctx.workspace_id, &validated)
        .await
        .map_err(|err| map_create_unit_error("updating unit", err))?
        .ok_or(ApiError::UnitNotFound)?;

    Ok(Json(UnitSummary::from(unit)))
}

// ---------------------------------------------------------------------
// POST /units/:unit_id/archive
// ---------------------------------------------------------------------

/// Idempotent: archiving an already-archived unit returns its current
/// (still archived) state rather than an error.
pub async fn archive_unit(
    State(state): State<AppState>,
    ctx: AuthContext,
    AppPath(unit_id): AppPath<Uuid>,
) -> Result<Json<UnitSummary>, ApiError> {
    let unit = db::units::archive(&state.db_pool, unit_id, ctx.workspace_id)
        .await
        .map_err(|err| match err {
            db::units::ArchiveUnitError::HasCurrentOrFutureContract => {
                ApiError::UnitHasCurrentOrFutureContract
            }
            db::units::ArchiveUnitError::Database(err) => map_db_error("archiving unit", err),
        })?
        .ok_or(ApiError::UnitNotFound)?;

    Ok(Json(UnitSummary::from(unit)))
}
