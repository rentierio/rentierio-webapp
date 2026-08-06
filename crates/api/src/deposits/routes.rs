use axum::extract::State;
use axum::http::StatusCode;
use axum::Json;
use chrono::{DateTime, NaiveDate, Utc};
use domain::deposit::{
    validate_new_deposit_transaction, DepositTransactionKind, NewDepositTransaction,
};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::auth::context::AuthContext;
use crate::error::{ApiError, AppJson, AppPath};
use crate::state::AppState;

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DepositTransactionInput {
    pub kind: DepositTransactionKind,
    pub amount_minor: Option<i64>,
    pub occurred_on: NaiveDate,
    pub reason: Option<String>,
    pub reverses_transaction_id: Option<Uuid>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DepositTransactionResponse {
    id: Uuid,
    contract_id: Uuid,
    kind: String,
    amount_minor: i64,
    balance_effect_minor: i64,
    currency_code: String,
    occurred_on: NaiveDate,
    reason: Option<String>,
    reverses_transaction_id: Option<Uuid>,
    created_at: DateTime<Utc>,
}

impl From<db::deposits::DepositTransaction> for DepositTransactionResponse {
    fn from(row: db::deposits::DepositTransaction) -> Self {
        Self {
            id: row.id,
            contract_id: row.contract_id,
            kind: row.kind,
            amount_minor: row.amount_minor,
            balance_effect_minor: row.balance_effect_minor,
            currency_code: row.currency_code,
            occurred_on: row.occurred_on,
            reason: row.reason,
            reverses_transaction_id: row.reverses_transaction_id,
            created_at: row.created_at,
        }
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DepositLedgerResponse {
    required_amount_minor: i64,
    held_amount_minor: i64,
    currency_code: String,
    transactions: Vec<DepositTransactionResponse>,
}

fn database_error(context: &'static str, error: db::Error) -> ApiError {
    tracing::error!(%error, context, "database error");
    ApiError::ServiceUnavailable
}

pub async fn list(
    State(state): State<AppState>,
    ctx: AuthContext,
    AppPath(contract_id): AppPath<Uuid>,
) -> Result<Json<DepositLedgerResponse>, ApiError> {
    let contract = db::rental_contracts::find_by_id_and_workspace(
        &state.db_pool,
        contract_id,
        ctx.workspace_id,
    )
    .await
    .map_err(|e| database_error("loading deposit contract", e))?
    .ok_or(ApiError::ContractNotFound)?;
    let rows = db::deposits::list_for_contract(&state.db_pool, ctx.workspace_id, contract_id)
        .await
        .map_err(|e| database_error("listing deposit transactions", e))?
        .ok_or(ApiError::ContractNotFound)?;
    let held_amount_minor = rows.iter().map(|row| row.balance_effect_minor).sum();
    Ok(Json(DepositLedgerResponse {
        required_amount_minor: contract.required_deposit_amount_minor,
        held_amount_minor,
        currency_code: contract.currency_code,
        transactions: rows.into_iter().map(Into::into).collect(),
    }))
}

pub async fn create(
    State(state): State<AppState>,
    ctx: AuthContext,
    AppPath(contract_id): AppPath<Uuid>,
    AppJson(body): AppJson<DepositTransactionInput>,
) -> Result<(StatusCode, Json<DepositTransactionResponse>), ApiError> {
    let validated = validate_new_deposit_transaction(NewDepositTransaction {
        contract_id,
        kind: body.kind,
        amount_minor: body.amount_minor,
        occurred_on: body.occurred_on,
        reason: body.reason,
        reverses_transaction_id: body.reverses_transaction_id,
    })
    .map_err(ApiError::ValidationFailed)?;
    let row = db::deposits::create(&state.db_pool, ctx.workspace_id, validated)
        .await
        .map_err(|error| match error {
            db::deposits::CreateDepositTransactionError::ContractNotFound => {
                ApiError::ContractNotFound
            }
            db::deposits::CreateDepositTransactionError::ReversalTargetNotFound => {
                ApiError::DepositTransactionNotFound
            }
            db::deposits::CreateDepositTransactionError::AlreadyReversed => {
                ApiError::DepositTransactionAlreadyReversed
            }
            db::deposits::CreateDepositTransactionError::Database(error) => {
                database_error("creating deposit transaction", error)
            }
        })?;
    Ok((StatusCode::CREATED, Json(row.into())))
}
