//! One-off contract adjustment HTTP handlers:
//!
//! ```text
//! GET  /rental-contracts/:contract_id/adjustments
//! POST /rental-contracts/:contract_id/adjustments
//! ```
//!
//! There is no `PATCH`/`DELETE` — an adjustment is immutable, append-only
//! history (see `domain::adjustment`'s module doc comment); a mistake is
//! corrected by recording a new, opposite adjustment with a reason
//! explaining the correction, not by editing or removing the original row.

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
