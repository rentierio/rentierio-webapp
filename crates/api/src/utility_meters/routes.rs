//! Utility meter HTTP handlers:
//!
//! ```text
//! POST  /properties/:property_id/meters
//! GET   /properties/:property_id/meters
//! POST  /units/:unit_id/meters
//! GET   /units/:unit_id/meters
//! GET   /meters/:meter_id
//! PATCH /meters/:meter_id
//! POST  /meters/:meter_id/archive
//! ```
//!
//! Every handler here takes [`AuthContext`] and passes its `workspace_id`
//! into every `db` call — see the module doc comment on the parent module.

use axum::extract::State;
use axum::http::StatusCode;
use axum::Json;
use chrono::{DateTime, NaiveDate, Utc};
use domain::utility_meter::MeterStatus;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::auth::context::AuthContext;
use crate::error::{ApiError, AppJson, AppPath};
use crate::state::AppState;

fn map_db_error(context: &'static str, err: db::Error) -> ApiError {
    tracing::error!(error = %err, context, "database error");
    ApiError::ServiceUnavailable
}

fn map_create_error(
    context: &'static str,
    err: db::utility_meters::CreateUtilityMeterError,
) -> ApiError {
    match err {
        db::utility_meters::CreateUtilityMeterError::DuplicateSerialNumber => {
            ApiError::DuplicateMeterSerialNumber
        }
        db::utility_meters::CreateUtilityMeterError::Database(err) => map_db_error(context, err),
    }
}

// ---------------------------------------------------------------------
// Shared request/response payloads
// ---------------------------------------------------------------------

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UtilityMeterInput {
    pub meter_type: String,
    pub name: String,
    pub serial_number: Option<String>,
    pub measurement_unit: String,
    pub decimal_places: i16,
    pub installed_on: NaiveDate,
    pub removed_on: Option<NaiveDate>,
}

impl From<UtilityMeterInput> for domain::utility_meter::NewUtilityMeter {
    fn from(input: UtilityMeterInput) -> Self {
        domain::utility_meter::NewUtilityMeter {
            meter_type: input.meter_type,
            name: input.name,
            serial_number: input.serial_number,
            measurement_unit: input.measurement_unit,
            decimal_places: input.decimal_places,
            installed_on: input.installed_on,
            removed_on: input.removed_on,
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UtilityMeterEditInput {
    pub name: String,
    pub serial_number: Option<String>,
    pub measurement_unit: String,
    pub decimal_places: i16,
    pub installed_on: NaiveDate,
    pub removed_on: Option<NaiveDate>,
}

impl From<UtilityMeterEditInput> for domain::utility_meter::UtilityMeterEdit {
    fn from(input: UtilityMeterEditInput) -> Self {
        domain::utility_meter::UtilityMeterEdit {
            name: input.name,
            serial_number: input.serial_number,
            measurement_unit: input.measurement_unit,
            decimal_places: input.decimal_places,
            installed_on: input.installed_on,
            removed_on: input.removed_on,
        }
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UtilityMeterSummary {
    pub id: Uuid,
    pub property_id: Uuid,
    pub unit_id: Option<Uuid>,
    pub meter_type: String,
    pub name: String,
    pub serial_number: Option<String>,
    pub measurement_unit: String,
    pub decimal_places: i16,
    pub installed_on: NaiveDate,
    pub removed_on: Option<NaiveDate>,
    pub status: MeterStatus,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

impl From<db::utility_meters::UtilityMeter> for UtilityMeterSummary {
    fn from(meter: db::utility_meters::UtilityMeter) -> Self {
        UtilityMeterSummary {
            id: meter.id,
            property_id: meter.property_id,
            unit_id: meter.unit_id,
            meter_type: meter.meter_type,
            name: meter.name,
            serial_number: meter.serial_number,
            measurement_unit: meter.measurement_unit,
            decimal_places: meter.decimal_places,
            installed_on: meter.installed_on,
            removed_on: meter.removed_on,
            status: meter.status.parse().expect(
                "status column always holds a value the MeterStatus CHECK constraint allows",
            ),
            created_at: meter.created_at,
            updated_at: meter.updated_at,
        }
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UtilityMeterListResponse {
    pub meters: Vec<UtilityMeterSummary>,
}

fn validate_input(
    input: UtilityMeterInput,
) -> Result<domain::utility_meter::ValidatedUtilityMeter, ApiError> {
    domain::utility_meter::validate_new_utility_meter(input.into())
        .map_err(ApiError::ValidationFailed)
}

// ---------------------------------------------------------------------
// POST /properties/:property_id/meters
// ---------------------------------------------------------------------

pub async fn create_meter_for_property(
    State(state): State<AppState>,
    ctx: AuthContext,
    AppPath(property_id): AppPath<Uuid>,
    AppJson(body): AppJson<UtilityMeterInput>,
) -> Result<(StatusCode, Json<UtilityMeterSummary>), ApiError> {
    let validated = validate_input(body)?;

    let meter = db::utility_meters::create_for_property(
        &state.db_pool,
        ctx.workspace_id,
        property_id,
        &validated,
    )
    .await
    .map_err(|err| map_create_error("creating main meter", err))?
    .ok_or(ApiError::PropertyNotFound)?;

    Ok((StatusCode::CREATED, Json(UtilityMeterSummary::from(meter))))
}

// ---------------------------------------------------------------------
// GET /properties/:property_id/meters
// ---------------------------------------------------------------------

pub async fn list_meters_for_property(
    State(state): State<AppState>,
    ctx: AuthContext,
    AppPath(property_id): AppPath<Uuid>,
) -> Result<Json<UtilityMeterListResponse>, ApiError> {
    // Resolve the property through a workspace-scoped lookup first, so a
    // property id from another workspace can never be used to enumerate
    // that workspace's meters.
    db::properties::find_by_id_and_workspace(&state.db_pool, property_id, ctx.workspace_id)
        .await
        .map_err(|err| map_db_error("loading property for meter listing", err))?
        .ok_or(ApiError::PropertyNotFound)?;

    let meters = db::utility_meters::list_for_property_and_workspace(
        &state.db_pool,
        property_id,
        ctx.workspace_id,
    )
    .await
    .map_err(|err| map_db_error("listing meters for property", err))?;

    Ok(Json(UtilityMeterListResponse {
        meters: meters.into_iter().map(UtilityMeterSummary::from).collect(),
    }))
}

// ---------------------------------------------------------------------
// POST /units/:unit_id/meters
// ---------------------------------------------------------------------

pub async fn create_meter_for_unit(
    State(state): State<AppState>,
    ctx: AuthContext,
    AppPath(unit_id): AppPath<Uuid>,
    AppJson(body): AppJson<UtilityMeterInput>,
) -> Result<(StatusCode, Json<UtilityMeterSummary>), ApiError> {
    let validated = validate_input(body)?;

    let meter =
        db::utility_meters::create_for_unit(&state.db_pool, ctx.workspace_id, unit_id, &validated)
            .await
            .map_err(|err| map_create_error("creating sub-meter", err))?
            .ok_or(ApiError::UnitNotFound)?;

    Ok((StatusCode::CREATED, Json(UtilityMeterSummary::from(meter))))
}

// ---------------------------------------------------------------------
// GET /units/:unit_id/meters
// ---------------------------------------------------------------------

pub async fn list_meters_for_unit(
    State(state): State<AppState>,
    ctx: AuthContext,
    AppPath(unit_id): AppPath<Uuid>,
) -> Result<Json<UtilityMeterListResponse>, ApiError> {
    db::units::find_by_id_and_workspace(&state.db_pool, unit_id, ctx.workspace_id)
        .await
        .map_err(|err| map_db_error("loading unit for meter listing", err))?
        .ok_or(ApiError::UnitNotFound)?;

    let meters =
        db::utility_meters::list_for_unit_and_workspace(&state.db_pool, unit_id, ctx.workspace_id)
            .await
            .map_err(|err| map_db_error("listing meters for unit", err))?;

    Ok(Json(UtilityMeterListResponse {
        meters: meters.into_iter().map(UtilityMeterSummary::from).collect(),
    }))
}

// ---------------------------------------------------------------------
// GET /meters/:meter_id
// ---------------------------------------------------------------------

pub async fn get_meter(
    State(state): State<AppState>,
    ctx: AuthContext,
    AppPath(meter_id): AppPath<Uuid>,
) -> Result<Json<UtilityMeterSummary>, ApiError> {
    let meter =
        db::utility_meters::find_by_id_and_workspace(&state.db_pool, meter_id, ctx.workspace_id)
            .await
            .map_err(|err| map_db_error("loading meter", err))?
            .ok_or(ApiError::UtilityMeterNotFound)?;

    Ok(Json(UtilityMeterSummary::from(meter)))
}

// ---------------------------------------------------------------------
// PATCH /meters/:meter_id
// ---------------------------------------------------------------------

/// Replaces a meter's own editable fields — every field is required in the
/// body; there is no field-level partial update despite the HTTP method.
/// Workspace, property, unit, id, meter type, timestamps, and status are
/// never accepted here — scope/type are fixed at creation, and status
/// changes only go through `POST /meters/:meter_id/archive`.
pub async fn update_meter(
    State(state): State<AppState>,
    ctx: AuthContext,
    AppPath(meter_id): AppPath<Uuid>,
    AppJson(body): AppJson<UtilityMeterEditInput>,
) -> Result<Json<UtilityMeterSummary>, ApiError> {
    let validated = domain::utility_meter::validate_utility_meter_edit(body.into())
        .map_err(ApiError::ValidationFailed)?;

    let meter = db::utility_meters::update(&state.db_pool, meter_id, ctx.workspace_id, &validated)
        .await
        .map_err(|err| map_create_error("updating meter", err))?
        .ok_or(ApiError::UtilityMeterNotFound)?;

    Ok(Json(UtilityMeterSummary::from(meter)))
}

// ---------------------------------------------------------------------
// POST /meters/:meter_id/archive
// ---------------------------------------------------------------------

/// Idempotent: archiving an already-archived meter returns its current
/// (still archived) state rather than an error.
pub async fn archive_meter(
    State(state): State<AppState>,
    ctx: AuthContext,
    AppPath(meter_id): AppPath<Uuid>,
) -> Result<Json<UtilityMeterSummary>, ApiError> {
    let meter = db::utility_meters::archive(&state.db_pool, meter_id, ctx.workspace_id)
        .await
        .map_err(|err| map_db_error("archiving meter", err))?
        .ok_or(ApiError::UtilityMeterNotFound)?;

    Ok(Json(UtilityMeterSummary::from(meter)))
}
