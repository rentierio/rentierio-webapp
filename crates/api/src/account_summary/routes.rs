//! Account summary HTTP handler:
//!
//! ```text
//! GET /rental-contracts/:contract_id/account-summary
//! ```
//!
//! Read-only: a contract's arrears/account balance as of a selected date
//! (`?asOf=YYYY-MM-DD`, defaulting to today) — the expected/paid/overdue/
//! prepaid/unallocated headline figures plus the full period ledger
//! behind them. See `domain::account_summary`/`db::account_summary`'s own
//! module doc comments for the computation itself; this handler only
//! resolves the contract (404 if it doesn't belong to the caller's
//! workspace), defaults `asOf`, and maps the result onto the wire shape.

use axum::extract::{Query, State};
use axum::Json;
use chrono::{NaiveDate, Utc};
use domain::account_summary::PeriodLedgerEntry;
use domain::payment_schedule::ScheduleStatus;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::auth::context::AuthContext;
use crate::error::{ApiError, AppPath};
use crate::state::AppState;

fn map_db_error(context: &'static str, err: db::Error) -> ApiError {
    tracing::error!(error = %err, context, "database error");
    ApiError::ServiceUnavailable
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountSummaryQuery {
    #[serde(default)]
    pub as_of: Option<NaiveDate>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountSummaryPeriodResponse {
    pub period_start: NaiveDate,
    pub due_on: NaiveDate,
    pub currency_code: String,
    pub expected_amount_minor: i64,
    pub paid_amount_minor: i64,
    pub status: ScheduleStatus,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountSummaryResponse {
    pub as_of: NaiveDate,
    pub expected_amount_minor: i64,
    pub paid_amount_minor: i64,
    pub overdue_amount_minor: i64,
    pub prepaid_amount_minor: i64,
    pub unallocated_amount_minor: i64,
    pub periods: Vec<AccountSummaryPeriodResponse>,
}

pub async fn get_account_summary(
    State(state): State<AppState>,
    ctx: AuthContext,
    AppPath(contract_id): AppPath<Uuid>,
    Query(query): Query<AccountSummaryQuery>,
) -> Result<Json<AccountSummaryResponse>, ApiError> {
    db::rental_contracts::find_by_id_and_workspace(&state.db_pool, contract_id, ctx.workspace_id)
        .await
        .map_err(|err| map_db_error("loading rental contract for account summary", err))?
        .ok_or(ApiError::ContractNotFound)?;

    let as_of = query.as_of.unwrap_or_else(|| Utc::now().date_naive());
    if let Err(errors) = domain::account_summary::validate_as_of(as_of) {
        return Err(ApiError::ValidationFailed(errors));
    }

    let data = db::account_summary::build(&state.db_pool, contract_id, ctx.workspace_id, as_of)
        .await
        .map_err(|err| map_db_error("building account summary", err))?;

    let periods = data
        .periods
        .into_iter()
        .map(|period| {
            let status = PeriodLedgerEntry {
                period_start: period.period_start,
                due_on: period.due_on,
                expected_amount_minor: period.expected_amount_minor,
                paid_amount_minor: period.paid_amount_minor,
            }
            .status(as_of);
            AccountSummaryPeriodResponse {
                period_start: period.period_start,
                due_on: period.due_on,
                currency_code: period.currency_code,
                expected_amount_minor: period.expected_amount_minor,
                paid_amount_minor: period.paid_amount_minor,
                status,
            }
        })
        .collect();

    Ok(Json(AccountSummaryResponse {
        as_of: data.summary.as_of,
        expected_amount_minor: data.summary.expected_amount_minor,
        paid_amount_minor: data.summary.paid_amount_minor,
        overdue_amount_minor: data.summary.overdue_amount_minor,
        prepaid_amount_minor: data.summary.prepaid_amount_minor,
        unallocated_amount_minor: data.summary.unallocated_amount_minor,
        periods,
    }))
}
