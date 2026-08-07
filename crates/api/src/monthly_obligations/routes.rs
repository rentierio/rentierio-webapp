//! Monthly obligation HTTP handlers:
//!
//! ```text
//! GET  /rental-contracts/:contract_id/obligations
//! POST /rental-contracts/:contract_id/obligations/generate
//! ```
//!
//! Generation is on-demand, never automatic — a caller decides which
//! period to (re)compute and gets back the full, replaced set of rows for
//! it, the same "action verb" shape `/rental-contracts/:contract_id/cancel`
//! and `/terminate` already use.

use axum::extract::State;
use axum::Json;
use chrono::{DateTime, NaiveDate, Utc};
use domain::recurring_charge::ChargeCategory;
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
/// any obligation operation — the same pattern
/// `recurring_charges::routes::require_contract` uses, so a contract id
/// from another workspace can never be used to probe for (or act on) that
/// workspace's obligations.
async fn require_contract(
    state: &AppState,
    contract_id: Uuid,
    workspace_id: Uuid,
) -> Result<(), ApiError> {
    db::rental_contracts::find_by_id_and_workspace(&state.db_pool, contract_id, workspace_id)
        .await
        .map_err(|err| map_db_error("loading rental contract for monthly obligations", err))?
        .ok_or(ApiError::ContractNotFound)?;
    Ok(())
}

// ---------------------------------------------------------------------
// Shared response payload
// ---------------------------------------------------------------------

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MonthlyObligationSummary {
    pub id: Uuid,
    pub contract_id: Uuid,
    /// `None` for a contractual-rent-fallback row — see
    /// `domain::monthly_obligation`'s module doc comment.
    pub recurring_charge_id: Option<Uuid>,
    pub category: ChargeCategory,
    pub custom_label: Option<String>,
    pub period_start: NaiveDate,
    pub amount_minor: i64,
    pub currency_code: String,
    pub due_on: NaiveDate,
    pub participates_in_settlement: bool,
    pub is_prorated: bool,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

impl From<db::monthly_obligations::MonthlyObligation> for MonthlyObligationSummary {
    fn from(row: db::monthly_obligations::MonthlyObligation) -> Self {
        MonthlyObligationSummary {
            id: row.id,
            contract_id: row.contract_id,
            recurring_charge_id: row.recurring_charge_id,
            category: row
                .category
                .parse()
                .expect("category column always holds a value the CHECK constraint allows"),
            custom_label: row.custom_label,
            period_start: row.period_start,
            amount_minor: row.amount_minor,
            currency_code: row.currency_code,
            due_on: row.due_on,
            participates_in_settlement: row.participates_in_settlement,
            is_prorated: row.is_prorated,
            created_at: row.created_at,
            updated_at: row.updated_at,
        }
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MonthlyObligationListResponse {
    pub obligations: Vec<MonthlyObligationSummary>,
}

// ---------------------------------------------------------------------
// GET /rental-contracts/:contract_id/obligations
// ---------------------------------------------------------------------

/// Every obligation ever generated for this contract, across every
/// period. There is no per-period filter: the obligation timeline UI
/// (`ObligationTimelineSection`) fetches the full list and filters to the
/// selected month client-side, the same "small system" reasoning
/// `.agents/architecture.md` documents elsewhere — a per-period filter can
/// be added if this list ever grows large enough to need one.
pub async fn list_monthly_obligations(
    State(state): State<AppState>,
    ctx: AuthContext,
    AppPath(contract_id): AppPath<Uuid>,
) -> Result<Json<MonthlyObligationListResponse>, ApiError> {
    require_contract(&state, contract_id, ctx.workspace_id).await?;

    let rows =
        db::monthly_obligations::list_for_contract(&state.db_pool, contract_id, ctx.workspace_id)
            .await
            .map_err(|err| map_db_error("listing monthly obligations", err))?;

    Ok(Json(MonthlyObligationListResponse {
        obligations: rows
            .into_iter()
            .map(MonthlyObligationSummary::from)
            .collect(),
    }))
}

// ---------------------------------------------------------------------
// POST /rental-contracts/:contract_id/obligations/generate
// ---------------------------------------------------------------------

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GenerateMonthlyObligationsRequest {
    pub period: NaiveDate,
}

/// (Re)generates every obligation row this contract owes for the
/// requested calendar month and returns the full, replaced set —
/// idempotent and safe to call again for the same period (see
/// `db::monthly_obligations::generate_for_period`'s doc comment).
pub async fn generate_monthly_obligations(
    State(state): State<AppState>,
    ctx: AuthContext,
    AppPath(contract_id): AppPath<Uuid>,
    AppJson(body): AppJson<GenerateMonthlyObligationsRequest>,
) -> Result<Json<MonthlyObligationListResponse>, ApiError> {
    require_contract(&state, contract_id, ctx.workspace_id).await?;

    let generated = db::monthly_obligations::generate_for_period(
        &state.db_pool,
        contract_id,
        ctx.workspace_id,
        body.period,
    )
    .await
    .map_err(map_generate_error)?;

    Ok(Json(MonthlyObligationListResponse {
        obligations: generated
            .into_iter()
            .map(MonthlyObligationSummary::from)
            .collect(),
    }))
}

fn map_generate_error(err: db::monthly_obligations::GenerateObligationsError) -> ApiError {
    use db::monthly_obligations::GenerateObligationsError;
    match err {
        GenerateObligationsError::ContractNotFound => ApiError::ContractNotFound,
        GenerateObligationsError::ContractCancelled => ApiError::ContractCancelled,
        GenerateObligationsError::Validation(errors) => ApiError::ValidationFailed(errors),
        GenerateObligationsError::Database(err) => {
            map_db_error("generating monthly obligations", err)
        }
    }
}
