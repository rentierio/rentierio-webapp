//! Recurring charge HTTP handlers:
//!
//! ```text
//! GET    /rental-contracts/:contract_id/recurring-charges
//! POST   /rental-contracts/:contract_id/recurring-charges
//! POST   /rental-contracts/:contract_id/recurring-charges/:charge_id/supersede
//! POST   /rental-contracts/:contract_id/recurring-charges/:charge_id/end
//! PATCH  /rental-contracts/:contract_id/recurring-charges/:charge_id
//! DELETE /rental-contracts/:contract_id/recurring-charges/:charge_id
//! ```
//!
//! There is no general `PATCH`/`PUT`/`DELETE` on an *effective* charge: the
//! roadmap's "update" operation never overwrites an effective version's
//! terms in place (see `domain::recurring_charge`'s module doc comment), so
//! it is exposed as the explicit `/supersede` action instead — the same
//! "action verb" convention `/rental-contracts/:contract_id/cancel` and
//! `/terminate` already use for a state transition that isn't a plain
//! in-place edit.
//!
//! The `PATCH`/`DELETE` above are the one narrow, explicit exception (see
//! the domain module's "Update PR Y" doc section): a version whose
//! `valid_from` is still in the future has never been effective, so
//! [`edit_planned_recurring_charge`]/[`delete_planned_recurring_charge`]
//! genuinely mutate/remove that row in place rather than versioning it —
//! this codebase's first real `DELETE` route (every other "removal"
//! elsewhere is an archive/end-style `POST`, deliberately, since those
//! target rows *were* real history; a never-effective planned version has
//! none to preserve).

use axum::extract::State;
use axum::http::StatusCode;
use axum::Json;
use chrono::{DateTime, NaiveDate, Utc};
use domain::recurring_charge::{
    ChargeCategory, NewRecurringCharge, NewRecurringChargeVersion, ValidatedRecurringCharge,
};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::auth::context::AuthContext;
use crate::error::{ApiError, AppJson, AppPath};
use crate::state::AppState;

fn map_db_error(context: &'static str, err: db::Error) -> ApiError {
    tracing::error!(error = %err, context, "database error");
    ApiError::ServiceUnavailable
}

/// Resolves the parent contract through a workspace-scoped lookup before
/// any charge operation — the same pattern
/// `rental_contracts::routes::list_contracts_for_unit` uses for its parent
/// unit, so a contract id from another workspace can never be used to
/// probe for (or act on) that workspace's charges.
async fn require_contract(
    state: &AppState,
    contract_id: Uuid,
    workspace_id: Uuid,
) -> Result<(), ApiError> {
    db::rental_contracts::find_by_id_and_workspace(&state.db_pool, contract_id, workspace_id)
        .await
        .map_err(|err| map_db_error("loading rental contract for recurring charges", err))?
        .ok_or(ApiError::ContractNotFound)?;
    Ok(())
}

// ---------------------------------------------------------------------
// Shared response payload
// ---------------------------------------------------------------------

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecurringChargeSummary {
    pub id: Uuid,
    pub contract_id: Uuid,
    pub category: ChargeCategory,
    pub custom_label: Option<String>,
    pub amount_minor: i64,
    pub currency_code: String,
    pub valid_from: NaiveDate,
    pub valid_to: Option<NaiveDate>,
    pub due_day: i32,
    pub participates_in_settlement: bool,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

impl From<db::recurring_charges::RecurringCharge> for RecurringChargeSummary {
    fn from(row: db::recurring_charges::RecurringCharge) -> Self {
        RecurringChargeSummary {
            id: row.id,
            contract_id: row.contract_id,
            category: row
                .category
                .parse()
                .expect("category column always holds a value the CHECK constraint allows"),
            custom_label: row.custom_label,
            amount_minor: row.amount_minor,
            currency_code: row.currency_code,
            valid_from: row.valid_from,
            valid_to: row.valid_to,
            due_day: row.due_day,
            participates_in_settlement: row.participates_in_settlement,
            created_at: row.created_at,
            updated_at: row.updated_at,
        }
    }
}

// ---------------------------------------------------------------------
// GET /rental-contracts/:contract_id/recurring-charges
// ---------------------------------------------------------------------

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecurringChargeListResponse {
    pub charges: Vec<RecurringChargeSummary>,
}

pub async fn list_recurring_charges(
    State(state): State<AppState>,
    ctx: AuthContext,
    AppPath(contract_id): AppPath<Uuid>,
) -> Result<Json<RecurringChargeListResponse>, ApiError> {
    require_contract(&state, contract_id, ctx.workspace_id).await?;

    let rows =
        db::recurring_charges::list_for_contract(&state.db_pool, contract_id, ctx.workspace_id)
            .await
            .map_err(|err| map_db_error("listing recurring charges", err))?;

    Ok(Json(RecurringChargeListResponse {
        charges: rows.into_iter().map(RecurringChargeSummary::from).collect(),
    }))
}

// ---------------------------------------------------------------------
// POST /rental-contracts/:contract_id/recurring-charges
// ---------------------------------------------------------------------

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateRecurringChargeRequest {
    pub category: String,
    pub custom_label: Option<String>,
    pub amount_minor: i64,
    pub currency_code: String,
    pub valid_from: NaiveDate,
    pub valid_to: Option<NaiveDate>,
    pub due_day: i32,
    pub participates_in_settlement: bool,
}

pub async fn create_recurring_charge(
    State(state): State<AppState>,
    ctx: AuthContext,
    AppPath(contract_id): AppPath<Uuid>,
    AppJson(body): AppJson<CreateRecurringChargeRequest>,
) -> Result<(StatusCode, Json<RecurringChargeSummary>), ApiError> {
    require_contract(&state, contract_id, ctx.workspace_id).await?;

    let validated: ValidatedRecurringCharge =
        domain::recurring_charge::validate_new_recurring_charge(NewRecurringCharge {
            contract_id,
            category: body.category,
            custom_label: body.custom_label,
            amount_minor: body.amount_minor,
            currency_code: body.currency_code,
            valid_from: body.valid_from,
            valid_to: body.valid_to,
            due_day: body.due_day,
            participates_in_settlement: body.participates_in_settlement,
        })
        .map_err(ApiError::ValidationFailed)?;

    let created = db::recurring_charges::create(&state.db_pool, ctx.workspace_id, &validated)
        .await
        .map_err(map_create_charge_error)?;

    Ok((
        StatusCode::CREATED,
        Json(RecurringChargeSummary::from(created)),
    ))
}

fn map_create_charge_error(err: db::recurring_charges::CreateChargeError) -> ApiError {
    use db::recurring_charges::CreateChargeError;
    match err {
        CreateChargeError::ContractNotFound => ApiError::ContractNotFound,
        CreateChargeError::ContractCancelled => ApiError::ContractCancelled,
        CreateChargeError::Validation(errors) => ApiError::ValidationFailed(errors),
        CreateChargeError::PeriodConflict => ApiError::RecurringChargePeriodConflict,
        CreateChargeError::Database(err) => map_db_error("creating recurring charge", err),
    }
}

// ---------------------------------------------------------------------
// POST /rental-contracts/:contract_id/recurring-charges/:charge_id/supersede
// ---------------------------------------------------------------------

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SupersedeRecurringChargeRequest {
    pub amount_minor: i64,
    pub currency_code: String,
    pub valid_from: NaiveDate,
    pub valid_to: Option<NaiveDate>,
    pub due_day: i32,
    pub participates_in_settlement: bool,
}

/// The response to a supersession: both the now-closed version being
/// replaced and the new, currently open one — so a caller can show what
/// changed without a follow-up list request.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SupersedeRecurringChargeResponse {
    pub previous: RecurringChargeSummary,
    pub current: RecurringChargeSummary,
}

pub async fn supersede_recurring_charge(
    State(state): State<AppState>,
    ctx: AuthContext,
    AppPath((contract_id, charge_id)): AppPath<(Uuid, Uuid)>,
    AppJson(body): AppJson<SupersedeRecurringChargeRequest>,
) -> Result<Json<SupersedeRecurringChargeResponse>, ApiError> {
    require_contract(&state, contract_id, ctx.workspace_id).await?;

    let validated = domain::recurring_charge::validate_new_recurring_charge_version(
        NewRecurringChargeVersion {
            amount_minor: body.amount_minor,
            currency_code: body.currency_code,
            valid_from: body.valid_from,
            valid_to: body.valid_to,
            due_day: body.due_day,
            participates_in_settlement: body.participates_in_settlement,
        },
    )
    .map_err(ApiError::ValidationFailed)?;

    let (previous, current) = db::recurring_charges::supersede(
        &state.db_pool,
        charge_id,
        ctx.workspace_id,
        contract_id,
        &validated,
    )
    .await
    .map_err(map_supersede_error)?
    .ok_or(ApiError::RecurringChargeNotFound)?;

    Ok(Json(SupersedeRecurringChargeResponse {
        previous: previous.into(),
        current: current.into(),
    }))
}

fn map_supersede_error(err: db::recurring_charges::SupersedeChargeError) -> ApiError {
    use db::recurring_charges::SupersedeChargeError;
    match err {
        SupersedeChargeError::ContractCancelled => ApiError::ContractCancelled,
        SupersedeChargeError::InvalidTransition => ApiError::InvalidRecurringChargeTransition,
        SupersedeChargeError::Validation(errors) => ApiError::ValidationFailed(errors),
        SupersedeChargeError::PeriodConflict => ApiError::RecurringChargePeriodConflict,
        SupersedeChargeError::Database(err) => map_db_error("superseding recurring charge", err),
    }
}

// ---------------------------------------------------------------------
// POST /rental-contracts/:contract_id/recurring-charges/:charge_id/end
// ---------------------------------------------------------------------

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EndRecurringChargeRequest {
    pub valid_to: NaiveDate,
}

/// Ends a charge definition's currently open version with no replacement.
/// Only the currently open version can be ended; an already-closed one
/// returns [`ApiError::InvalidRecurringChargeTransition`].
pub async fn end_recurring_charge(
    State(state): State<AppState>,
    ctx: AuthContext,
    AppPath((contract_id, charge_id)): AppPath<(Uuid, Uuid)>,
    AppJson(body): AppJson<EndRecurringChargeRequest>,
) -> Result<Json<RecurringChargeSummary>, ApiError> {
    require_contract(&state, contract_id, ctx.workspace_id).await?;

    let updated = db::recurring_charges::end(
        &state.db_pool,
        charge_id,
        ctx.workspace_id,
        contract_id,
        body.valid_to,
    )
    .await
    .map_err(map_end_error)?
    .ok_or(ApiError::RecurringChargeNotFound)?;

    Ok(Json(RecurringChargeSummary::from(updated)))
}

fn map_end_error(err: db::recurring_charges::EndChargeError) -> ApiError {
    use db::recurring_charges::EndChargeError;
    match err {
        EndChargeError::InvalidTransition => ApiError::InvalidRecurringChargeTransition,
        EndChargeError::Validation(errors) => ApiError::ValidationFailed(errors),
        EndChargeError::Database(err) => map_db_error("ending recurring charge", err),
    }
}

// ---------------------------------------------------------------------
// PATCH /rental-contracts/:contract_id/recurring-charges/:charge_id
// ---------------------------------------------------------------------

/// Only `amountMinor`/`validFrom` are accepted — every other field
/// (category, `customLabel`, currency, `dueDay`,
/// `participatesInSettlement`) stays whatever the targeted version already
/// has, since none of those are exposed on the planned-edit dialog this
/// endpoint serves.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EditPlannedRecurringChargeRequest {
    pub amount_minor: i64,
    pub valid_from: NaiveDate,
}

/// Edits a charge definition's currently open version in place — but only
/// while it hasn't started yet. See the module doc comment and
/// `domain::recurring_charge::validate_planned_edit`.
pub async fn edit_planned_recurring_charge(
    State(state): State<AppState>,
    ctx: AuthContext,
    AppPath((contract_id, charge_id)): AppPath<(Uuid, Uuid)>,
    AppJson(body): AppJson<EditPlannedRecurringChargeRequest>,
) -> Result<Json<RecurringChargeSummary>, ApiError> {
    require_contract(&state, contract_id, ctx.workspace_id).await?;

    let edit = db::recurring_charges::PlannedChargeEdit {
        amount_minor: body.amount_minor,
        valid_from: body.valid_from,
    };

    let updated = db::recurring_charges::edit_planned(
        &state.db_pool,
        charge_id,
        ctx.workspace_id,
        contract_id,
        &edit,
    )
    .await
    .map_err(map_edit_planned_error)?
    .ok_or(ApiError::RecurringChargeNotFound)?;

    Ok(Json(RecurringChargeSummary::from(updated)))
}

fn map_edit_planned_error(err: db::recurring_charges::EditPlannedChargeError) -> ApiError {
    use db::recurring_charges::EditPlannedChargeError;
    match err {
        EditPlannedChargeError::InvalidTransition => ApiError::InvalidRecurringChargeTransition,
        EditPlannedChargeError::AlreadyEffective => {
            ApiError::RecurringChargeVersionAlreadyEffective
        }
        EditPlannedChargeError::Validation(errors) => ApiError::ValidationFailed(errors),
        EditPlannedChargeError::PeriodConflict => ApiError::RecurringChargePeriodConflict,
        EditPlannedChargeError::Database(err) => {
            map_db_error("editing planned recurring charge", err)
        }
    }
}

// ---------------------------------------------------------------------
// DELETE /rental-contracts/:contract_id/recurring-charges/:charge_id
// ---------------------------------------------------------------------

/// Deletes a charge definition's currently open version outright — but
/// only while it hasn't started yet, same guard as
/// [`edit_planned_recurring_charge`]. If an earlier version of the same
/// definition exists, it is reopened so the definition keeps covering the
/// tenancy exactly as if the planned change had never been scheduled (see
/// `db::recurring_charges::delete_planned`'s doc comment). `204 No
/// Content` on success — a genuine hard delete, so there is no resource
/// left to echo back.
pub async fn delete_planned_recurring_charge(
    State(state): State<AppState>,
    ctx: AuthContext,
    AppPath((contract_id, charge_id)): AppPath<(Uuid, Uuid)>,
) -> Result<StatusCode, ApiError> {
    require_contract(&state, contract_id, ctx.workspace_id).await?;

    db::recurring_charges::delete_planned(&state.db_pool, charge_id, ctx.workspace_id, contract_id)
        .await
        .map_err(map_delete_planned_error)?
        .ok_or(ApiError::RecurringChargeNotFound)?;

    Ok(StatusCode::NO_CONTENT)
}

fn map_delete_planned_error(err: db::recurring_charges::DeletePlannedChargeError) -> ApiError {
    use db::recurring_charges::DeletePlannedChargeError;
    match err {
        DeletePlannedChargeError::InvalidTransition => ApiError::InvalidRecurringChargeTransition,
        DeletePlannedChargeError::AlreadyEffective => {
            ApiError::RecurringChargeVersionAlreadyEffective
        }
        DeletePlannedChargeError::Database(err) => {
            map_db_error("deleting planned recurring charge", err)
        }
    }
}
