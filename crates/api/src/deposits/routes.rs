//! Workspace-scoped security-deposit ledger HTTP handlers.
//!
//! ```text
//! GET  /rental-contracts/:contract_id/deposit-transactions
//! POST /rental-contracts/:contract_id/deposit-transactions
//! POST /rental-contracts/:contract_id/deposit-close
//! ```

use axum::extract::State;
use axum::http::StatusCode;
use axum::Json;
use chrono::{DateTime, NaiveDate, Utc};
use domain::deposit::{
    DepositTransactionKind, NewDepositClosing, NewDepositDeduction, NewDepositTransaction,
};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::auth::context::AuthContext;
use crate::error::{ApiError, AppJson, AppPath};
use crate::state::AppState;

fn db_failure(context: &'static str, error: db::Error) -> ApiError {
    tracing::error!(%error, context, "database error");
    ApiError::ServiceUnavailable
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateDepositTransactionRequest {
    pub kind: DepositTransactionKind,
    pub amount_minor: Option<i64>,
    pub occurred_on: NaiveDate,
    pub reason: Option<String>,
    pub reverses_transaction_id: Option<Uuid>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DepositTransactionResponse {
    pub id: Uuid,
    pub contract_id: Uuid,
    pub kind: DepositTransactionKind,
    /// Display magnitude. Corrections retain their signed input because a
    /// correction's sign is its user-facing meaning.
    pub amount_minor: i64,
    pub balance_effect_minor: i64,
    pub currency_code: String,
    pub occurred_on: NaiveDate,
    pub reason: Option<String>,
    pub reverses_transaction_id: Option<Uuid>,
    pub closing_id: Option<Uuid>,
    pub created_at: DateTime<Utc>,
}

impl From<db::deposits::DepositTransactionRecord> for DepositTransactionResponse {
    fn from(row: db::deposits::DepositTransactionRecord) -> Self {
        let kind: DepositTransactionKind = row
            .kind
            .parse()
            .expect("kind is protected by the database CHECK constraint");
        let amount_minor = if kind == DepositTransactionKind::Correction {
            row.amount_minor
        } else {
            row.amount_minor.abs()
        };
        Self {
            id: row.id,
            contract_id: row.contract_id,
            kind,
            amount_minor,
            balance_effect_minor: row.amount_minor,
            currency_code: row.currency_code,
            occurred_on: row.occurred_on,
            reason: row.reason,
            reverses_transaction_id: (kind == DepositTransactionKind::Reversal)
                .then_some(row.reverses_transaction_id)
                .flatten(),
            closing_id: row.closing_id,
            created_at: row.created_at,
        }
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DepositLedgerResponse {
    pub required_amount_minor: i64,
    pub held_amount_minor: i64,
    pub currency_code: String,
    pub transactions: Vec<DepositTransactionResponse>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CloseDepositRequest {
    pub occurred_on: NaiveDate,
    pub deductions: Vec<CloseDepositDeductionRequest>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CloseDepositDeductionRequest {
    pub amount_minor: i64,
    pub reason: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DepositClosingResponse {
    pub id: Uuid,
    pub contract_id: Uuid,
    pub occurred_on: NaiveDate,
    pub held_amount_before_minor: i64,
    pub deducted_amount_minor: i64,
    pub returned_amount_minor: i64,
    pub transactions: Vec<DepositTransactionResponse>,
    pub created_at: DateTime<Utc>,
}

impl From<db::deposits::DepositClosingResult> for DepositClosingResponse {
    fn from(result: db::deposits::DepositClosingResult) -> Self {
        Self {
            id: result.closing.id,
            contract_id: result.closing.contract_id,
            occurred_on: result.closing.occurred_on,
            held_amount_before_minor: result.held_amount_before_minor,
            deducted_amount_minor: result.deducted_amount_minor,
            returned_amount_minor: result.returned_amount_minor,
            transactions: result
                .transactions
                .into_iter()
                .map(DepositTransactionResponse::from)
                .collect(),
            created_at: result.closing.created_at,
        }
    }
}

fn map_create_error(error: db::deposits::CreateDepositTransactionError) -> ApiError {
    use db::deposits::CreateDepositTransactionError as Error;
    match error {
        Error::ContractNotFound => ApiError::ContractNotFound,
        Error::ContractCancelled => ApiError::ContractCancelled,
        Error::DepositTransactionNotFound => ApiError::DepositTransactionNotFound,
        Error::InvalidReversal => ApiError::InvalidDepositReversal,
        Error::AlreadyReversed => ApiError::DepositTransactionAlreadyReversed,
        Error::ReturnExceedsHeld => ApiError::DepositReturnExceedsHeld,
        Error::WouldMakeHeldBalanceNegative => ApiError::DepositWouldBecomeNegative,
        Error::ClosingTransactionImmutable => ApiError::DepositClosingTransactionImmutable,
        Error::DepositClosed => ApiError::DepositClosed,
        Error::Database(error) => db_failure("creating deposit transaction", error),
    }
}

fn map_close_error(error: db::deposits::CloseDepositError) -> ApiError {
    use db::deposits::CloseDepositError as Error;
    match error {
        Error::ContractNotFound => ApiError::ContractNotFound,
        Error::ContractCancelled => ApiError::ContractCancelled,
        Error::ContractNotEnded => ApiError::DepositClosingNotAvailable,
        Error::NoHeldDeposit => ApiError::DepositClosingNotAvailable,
        Error::DeductionsExceedHeld => ApiError::DepositDeductionsExceedHeld,
        Error::ClosingDateBeforeTransaction => ApiError::DepositClosingDateBeforeTransaction,
        Error::Database(error) => db_failure("closing deposit", error),
    }
}

pub async fn create_transaction(
    State(state): State<AppState>,
    ctx: AuthContext,
    AppPath(contract_id): AppPath<Uuid>,
    AppJson(body): AppJson<CreateDepositTransactionRequest>,
) -> Result<(StatusCode, Json<DepositTransactionResponse>), ApiError> {
    let validated = domain::deposit::validate_new_deposit_transaction(NewDepositTransaction {
        kind: body.kind,
        amount_minor: body.amount_minor,
        occurred_on: body.occurred_on,
        reason: body.reason,
        reverses_transaction_id: body.reverses_transaction_id,
    })
    .map_err(ApiError::ValidationFailed)?;

    let row = db::deposits::create(&state.db_pool, contract_id, ctx.workspace_id, &validated)
        .await
        .map_err(map_create_error)?;

    Ok((StatusCode::CREATED, Json(row.into())))
}

pub async fn get_ledger(
    State(state): State<AppState>,
    ctx: AuthContext,
    AppPath(contract_id): AppPath<Uuid>,
) -> Result<Json<DepositLedgerResponse>, ApiError> {
    let ledger = db::deposits::ledger_for_contract(&state.db_pool, contract_id, ctx.workspace_id)
        .await
        .map_err(|error| db_failure("loading deposit ledger", error))?
        .ok_or(ApiError::ContractNotFound)?;

    Ok(Json(DepositLedgerResponse {
        required_amount_minor: ledger.summary.required_deposit_amount_minor,
        held_amount_minor: ledger.summary.held_amount_minor,
        currency_code: ledger.summary.currency_code,
        transactions: ledger
            .transactions
            .into_iter()
            .map(DepositTransactionResponse::from)
            .collect(),
    }))
}

pub async fn close_deposit(
    State(state): State<AppState>,
    ctx: AuthContext,
    AppPath(contract_id): AppPath<Uuid>,
    AppJson(body): AppJson<CloseDepositRequest>,
) -> Result<(StatusCode, Json<DepositClosingResponse>), ApiError> {
    let validated = domain::deposit::validate_new_deposit_closing(NewDepositClosing {
        occurred_on: body.occurred_on,
        deductions: body
            .deductions
            .into_iter()
            .map(|deduction| NewDepositDeduction {
                amount_minor: deduction.amount_minor,
                reason: deduction.reason,
            })
            .collect(),
    })
    .map_err(ApiError::ValidationFailed)?;
    let result = db::deposits::close(&state.db_pool, contract_id, ctx.workspace_id, &validated)
        .await
        .map_err(map_close_error)?;
    Ok((StatusCode::CREATED, Json(result.into())))
}
