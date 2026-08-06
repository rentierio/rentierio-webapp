//! Workspace-scoped security-deposit ledger HTTP handlers.

use axum::extract::State;
use axum::http::StatusCode;
use axum::Json;
use chrono::{DateTime, NaiveDate, Utc};
use domain::deposit::{DepositTransactionKind, NewDepositTransaction};
use domain::validation::FieldError;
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
    pub amount_minor: i64,
    pub currency_code: String,
    pub occurred_on: NaiveDate,
    pub related_transaction_id: Option<Uuid>,
    pub note: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DepositTransactionResponse {
    pub id: Uuid,
    pub contract_id: Uuid,
    pub kind: DepositTransactionKind,
    pub amount_minor: i64,
    pub currency_code: String,
    pub occurred_on: NaiveDate,
    pub related_transaction_id: Option<Uuid>,
    pub note: Option<String>,
    pub created_at: DateTime<Utc>,
}

impl From<db::deposits::DepositTransactionRecord> for DepositTransactionResponse {
    fn from(row: db::deposits::DepositTransactionRecord) -> Self {
        Self {
            id: row.id,
            contract_id: row.contract_id,
            kind: row
                .kind
                .parse()
                .expect("kind is protected by the database CHECK constraint"),
            amount_minor: row.amount_minor,
            currency_code: row.currency_code,
            occurred_on: row.occurred_on,
            related_transaction_id: row.related_transaction_id,
            note: row.note,
            created_at: row.created_at,
        }
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DepositLedgerResponse {
    pub required_deposit_amount_minor: i64,
    pub held_amount_minor: i64,
    pub currency_code: String,
    pub transactions: Vec<DepositTransactionResponse>,
}

fn field_error(field: &str, code: &'static str, message: &str) -> ApiError {
    ApiError::ValidationFailed(vec![FieldError::new(field, code, message)])
}

fn map_create_error(error: db::deposits::CreateDepositTransactionError) -> ApiError {
    use db::deposits::CreateDepositTransactionError as Error;
    match error {
        Error::ContractNotFound => ApiError::ContractNotFound,
        Error::RelatedTransactionNotFound => field_error(
            "relatedTransactionId",
            "not_found",
            "The related deposit transaction was not found.",
        ),
        Error::CurrencyMismatch => field_error(
            "currencyCode",
            "currency_mismatch",
            "The currency must match the rental contract and related transaction.",
        ),
        Error::InvalidReversal => field_error(
            "amountMinor",
            "invalid_reversal",
            "A reversal must exactly negate a non-reversal transaction.",
        ),
        Error::AlreadyReversed => field_error(
            "relatedTransactionId",
            "already_reversed",
            "The related transaction has already been reversed.",
        ),
        Error::InsufficientHeldAmount => field_error(
            "amountMinor",
            "insufficient_held_amount",
            "The transaction would make the held deposit negative.",
        ),
        Error::InvalidFinalReturn => field_error(
            "amountMinor",
            "invalid_final_return",
            "A final return must reduce the held deposit to zero.",
        ),
        Error::Database(error) => db_failure("creating deposit transaction", error),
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
        currency_code: body.currency_code,
        occurred_on: body.occurred_on,
        related_transaction_id: body.related_transaction_id,
        note: body.note,
    })
    .map_err(ApiError::ValidationFailed)?;

    let row = db::deposits::create(
        &state.db_pool,
        contract_id,
        ctx.workspace_id,
        &validated,
    )
    .await
    .map_err(map_create_error)?;

    Ok((StatusCode::CREATED, Json(row.into())))
}

pub async fn get_ledger(
    State(state): State<AppState>,
    ctx: AuthContext,
    AppPath(contract_id): AppPath<Uuid>,
) -> Result<Json<DepositLedgerResponse>, ApiError> {
    let summary = db::deposits::summary_for_contract(
        &state.db_pool,
        contract_id,
        ctx.workspace_id,
    )
    .await
    .map_err(|error| db_failure("loading deposit summary", error))?
    .ok_or(ApiError::ContractNotFound)?;

    let transactions = db::deposits::list_for_contract(
        &state.db_pool,
        contract_id,
        ctx.workspace_id,
    )
    .await
    .map_err(|error| db_failure("listing deposit transactions", error))?
    .expect("contract existence was established by the workspace-scoped summary query")
    .into_iter()
    .map(DepositTransactionResponse::from)
    .collect();

    Ok(Json(DepositLedgerResponse {
        required_deposit_amount_minor: summary.required_deposit_amount_minor,
        held_amount_minor: summary.held_amount_minor,
        currency_code: summary.currency_code,
        transactions,
    }))
}
