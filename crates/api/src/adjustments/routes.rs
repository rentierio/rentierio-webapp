//! One-off contract adjustment HTTP handlers:
//!
//! ```text
//! GET    /rental-contracts/:contract_id/adjustments
//! POST   /rental-contracts/:contract_id/adjustments
//! PATCH  /rental-contracts/:contract_id/adjustments/:adjustment_id
//! DELETE /rental-contracts/:contract_id/adjustments/:adjustment_id
//! ```
//!
//! An already-effective adjustment is immutable, append-only history (see
//! `domain::adjustment`'s module doc comment); a mistake against one is
//! corrected by recording a new, opposite adjustment with a reason
//! explaining the correction, not by editing or removing the original row.
//! A not-yet-effective one (`effectiveOn` still in the future) is the
//! narrow exception the module doc comment describes: `PATCH`/`DELETE` are
//! only ever valid against one of those, and reject an already-effective
//! target with [`ApiError::AdjustmentAlreadyEffective`].

use axum::extract::State;
use axum::http::StatusCode;
use axum::Json;
use chrono::{DateTime, NaiveDate, Utc};
use domain::adjustment::{AdjustmentKind, NewAdjustment, ValidatedAdjustment};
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
/// any adjustment operation — the same pattern
/// `recurring_charges::routes::require_contract` uses, so a contract id
/// from another workspace can never be used to probe for (or act on) that
/// workspace's adjustments.
async fn require_contract(
    state: &AppState,
    contract_id: Uuid,
    workspace_id: Uuid,
) -> Result<(), ApiError> {
    db::rental_contracts::find_by_id_and_workspace(&state.db_pool, contract_id, workspace_id)
        .await
        .map_err(|err| map_db_error("loading rental contract for adjustments", err))?
        .ok_or(ApiError::ContractNotFound)?;
    Ok(())
}

// ---------------------------------------------------------------------
// Shared response payload
// ---------------------------------------------------------------------

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AdjustmentResponse {
    pub id: Uuid,
    pub contract_id: Uuid,
    pub kind: AdjustmentKind,
    pub amount_minor: i64,
    pub currency_code: String,
    pub effective_on: NaiveDate,
    pub reason: String,
    pub created_at: DateTime<Utc>,
}

impl From<db::adjustments::Adjustment> for AdjustmentResponse {
    fn from(row: db::adjustments::Adjustment) -> Self {
        AdjustmentResponse {
            id: row.id,
            contract_id: row.contract_id,
            kind: row
                .kind
                .parse()
                .expect("kind column always holds a value the CHECK constraint allows"),
            amount_minor: row.amount_minor,
            currency_code: row.currency_code,
            effective_on: row.effective_on,
            reason: row.reason,
            created_at: row.created_at,
        }
    }
}

// ---------------------------------------------------------------------
// GET /rental-contracts/:contract_id/adjustments
// ---------------------------------------------------------------------

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AdjustmentListResponse {
    pub adjustments: Vec<AdjustmentResponse>,
}

pub async fn list_adjustments(
    State(state): State<AppState>,
    ctx: AuthContext,
    AppPath(contract_id): AppPath<Uuid>,
) -> Result<Json<AdjustmentListResponse>, ApiError> {
    require_contract(&state, contract_id, ctx.workspace_id).await?;

    let rows = db::adjustments::list_for_contract(&state.db_pool, contract_id, ctx.workspace_id)
        .await
        .map_err(|err| map_db_error("listing adjustments", err))?;

    Ok(Json(AdjustmentListResponse {
        adjustments: rows.into_iter().map(AdjustmentResponse::from).collect(),
    }))
}

// ---------------------------------------------------------------------
// POST /rental-contracts/:contract_id/adjustments
// ---------------------------------------------------------------------

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateAdjustmentRequest {
    pub kind: AdjustmentKind,
    pub amount_minor: i64,
    pub currency_code: String,
    pub effective_on: NaiveDate,
    pub reason: String,
}

pub async fn create_adjustment(
    State(state): State<AppState>,
    ctx: AuthContext,
    AppPath(contract_id): AppPath<Uuid>,
    AppJson(body): AppJson<CreateAdjustmentRequest>,
) -> Result<(StatusCode, Json<AdjustmentResponse>), ApiError> {
    require_contract(&state, contract_id, ctx.workspace_id).await?;

    let validated: ValidatedAdjustment =
        domain::adjustment::validate_new_adjustment(NewAdjustment {
            kind: body.kind,
            amount_minor: body.amount_minor,
            currency_code: body.currency_code,
            effective_on: body.effective_on,
            reason: body.reason,
        })
        .map_err(ApiError::ValidationFailed)?;

    let created =
        db::adjustments::create(&state.db_pool, contract_id, ctx.workspace_id, &validated)
            .await
            .map_err(map_create_error)?;

    Ok((StatusCode::CREATED, Json(AdjustmentResponse::from(created))))
}

fn map_create_error(err: db::adjustments::CreateAdjustmentError) -> ApiError {
    use db::adjustments::CreateAdjustmentError;
    match err {
        CreateAdjustmentError::ContractNotFound => ApiError::ContractNotFound,
        CreateAdjustmentError::ContractCancelled => ApiError::ContractCancelled,
        CreateAdjustmentError::Validation(errors) => ApiError::ValidationFailed(errors),
        CreateAdjustmentError::Database(err) => map_db_error("creating adjustment", err),
    }
}

// ---------------------------------------------------------------------
// PATCH /rental-contracts/:contract_id/adjustments/:adjustment_id
// ---------------------------------------------------------------------

/// The full editable shape of a not-yet-effective adjustment — unlike a
/// recurring charge's narrower planned-edit (amount/period only), every
/// field may change here: an adjustment has no supersession chain or
/// identity any other row keys off of, so there is nothing a wholesale
/// rewrite could break (see `domain::adjustment`'s module doc comment).
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EditPlannedAdjustmentRequest {
    pub kind: AdjustmentKind,
    pub amount_minor: i64,
    pub currency_code: String,
    pub effective_on: NaiveDate,
    pub reason: String,
}

/// Edits a not-yet-effective adjustment in place. See the module doc
/// comment and `domain::adjustment::validate_planned_edit`.
pub async fn edit_planned_adjustment(
    State(state): State<AppState>,
    ctx: AuthContext,
    AppPath((contract_id, adjustment_id)): AppPath<(Uuid, Uuid)>,
    AppJson(body): AppJson<EditPlannedAdjustmentRequest>,
) -> Result<Json<AdjustmentResponse>, ApiError> {
    require_contract(&state, contract_id, ctx.workspace_id).await?;

    let validated: ValidatedAdjustment =
        domain::adjustment::validate_new_adjustment(NewAdjustment {
            kind: body.kind,
            amount_minor: body.amount_minor,
            currency_code: body.currency_code,
            effective_on: body.effective_on,
            reason: body.reason,
        })
        .map_err(ApiError::ValidationFailed)?;

    let updated = db::adjustments::edit_planned(
        &state.db_pool,
        adjustment_id,
        ctx.workspace_id,
        contract_id,
        &validated,
    )
    .await
    .map_err(map_edit_planned_error)?
    .ok_or(ApiError::AdjustmentNotFound)?;

    Ok(Json(AdjustmentResponse::from(updated)))
}

fn map_edit_planned_error(err: db::adjustments::EditPlannedAdjustmentError) -> ApiError {
    use db::adjustments::EditPlannedAdjustmentError;
    match err {
        EditPlannedAdjustmentError::AlreadyEffective => ApiError::AdjustmentAlreadyEffective,
        EditPlannedAdjustmentError::Validation(errors) => ApiError::ValidationFailed(errors),
        EditPlannedAdjustmentError::Database(err) => {
            map_db_error("editing planned adjustment", err)
        }
    }
}

// ---------------------------------------------------------------------
// DELETE /rental-contracts/:contract_id/adjustments/:adjustment_id
// ---------------------------------------------------------------------

/// Deletes a not-yet-effective adjustment outright — same guard as
/// [`edit_planned_adjustment`]. `204 No Content` on success — a genuine
/// hard delete, so there is no resource left to echo back.
pub async fn delete_planned_adjustment(
    State(state): State<AppState>,
    ctx: AuthContext,
    AppPath((contract_id, adjustment_id)): AppPath<(Uuid, Uuid)>,
) -> Result<StatusCode, ApiError> {
    require_contract(&state, contract_id, ctx.workspace_id).await?;

    db::adjustments::delete_planned(&state.db_pool, adjustment_id, ctx.workspace_id, contract_id)
        .await
        .map_err(map_delete_planned_error)?
        .ok_or(ApiError::AdjustmentNotFound)?;

    Ok(StatusCode::NO_CONTENT)
}

fn map_delete_planned_error(err: db::adjustments::DeletePlannedAdjustmentError) -> ApiError {
    use db::adjustments::DeletePlannedAdjustmentError;
    match err {
        DeletePlannedAdjustmentError::AlreadyEffective => ApiError::AdjustmentAlreadyEffective,
        DeletePlannedAdjustmentError::Database(err) => {
            map_db_error("deleting planned adjustment", err)
        }
    }
}
