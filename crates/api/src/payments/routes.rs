//! Manual payment record HTTP handlers:
//!
//! ```text
//! GET  /rental-contracts/:contract_id/payments
//! POST /rental-contracts/:contract_id/payments
//! POST /rental-contracts/:contract_id/payments/:payment_id/reverse
//! ```
//!
//! A payment is a plain, append-only fact: money was received. There is no
//! `PATCH`/`DELETE` here at all — a mistaken receipt is corrected only by
//! reversing it (see `domain::payment`'s module doc comment), which adds a
//! second row with the exact opposite amount rather than editing or
//! removing the original.

use axum::extract::State;
use axum::http::StatusCode;
use axum::Json;
use chrono::{DateTime, NaiveDate, Utc};
use domain::payment::{NewPayment, NewPaymentReversal, PaymentMethod, ValidatedPayment};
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
/// any payment operation — the same pattern
/// `recurring_charges::routes::require_contract` uses, so a contract id
/// from another workspace can never be used to probe for (or act on) that
/// workspace's payments.
async fn require_contract(
    state: &AppState,
    contract_id: Uuid,
    workspace_id: Uuid,
) -> Result<(), ApiError> {
    db::rental_contracts::find_by_id_and_workspace(&state.db_pool, contract_id, workspace_id)
        .await
        .map_err(|err| map_db_error("loading rental contract for payments", err))?
        .ok_or(ApiError::ContractNotFound)?;
    Ok(())
}

// ---------------------------------------------------------------------
// Shared response payload
// ---------------------------------------------------------------------

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PaymentResponse {
    pub id: Uuid,
    pub contract_id: Uuid,
    pub kind: String,
    pub amount_minor: i64,
    pub currency_code: String,
    pub received_on: NaiveDate,
    pub method: Option<PaymentMethod>,
    pub reference: Option<String>,
    pub source: String,
    pub note: Option<String>,
    pub reverses_payment_id: Option<Uuid>,
    /// The calendar month this receipt confirms from the payment schedule
    /// — `None` for an ad-hoc payment recorded outside the schedule. See
    /// `db::payments::Payment::covers_period_start`.
    pub covers_period_start: Option<NaiveDate>,
    pub created_at: DateTime<Utc>,
}

impl From<db::payments::Payment> for PaymentResponse {
    fn from(row: db::payments::Payment) -> Self {
        PaymentResponse {
            id: row.id,
            contract_id: row.contract_id,
            kind: row.kind,
            amount_minor: row.amount_minor,
            currency_code: row.currency_code,
            received_on: row.received_on,
            method: row.method.map(|value| {
                value
                    .parse()
                    .expect("method is protected by the database CHECK constraint")
            }),
            reference: row.reference,
            source: row.source,
            note: row.note,
            reverses_payment_id: row.reverses_payment_id,
            covers_period_start: row.covers_period_start,
            created_at: row.created_at,
        }
    }
}

// ---------------------------------------------------------------------
// GET /rental-contracts/:contract_id/payments
// ---------------------------------------------------------------------

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PaymentListResponse {
    pub payments: Vec<PaymentResponse>,
}

pub async fn list_payments(
    State(state): State<AppState>,
    ctx: AuthContext,
    AppPath(contract_id): AppPath<Uuid>,
) -> Result<Json<PaymentListResponse>, ApiError> {
    require_contract(&state, contract_id, ctx.workspace_id).await?;

    let rows = db::payments::list_for_contract(&state.db_pool, contract_id, ctx.workspace_id)
        .await
        .map_err(|err| map_db_error("listing payments", err))?;

    Ok(Json(PaymentListResponse {
        payments: rows.into_iter().map(PaymentResponse::from).collect(),
    }))
}

// ---------------------------------------------------------------------
// POST /rental-contracts/:contract_id/payments
// ---------------------------------------------------------------------

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreatePaymentRequest {
    pub amount_minor: i64,
    pub currency_code: String,
    pub received_on: NaiveDate,
    pub method: PaymentMethod,
    pub reference: Option<String>,
    pub note: Option<String>,
}

pub async fn create_payment(
    State(state): State<AppState>,
    ctx: AuthContext,
    AppPath(contract_id): AppPath<Uuid>,
    AppJson(body): AppJson<CreatePaymentRequest>,
) -> Result<(StatusCode, Json<PaymentResponse>), ApiError> {
    require_contract(&state, contract_id, ctx.workspace_id).await?;

    let validated: ValidatedPayment = domain::payment::validate_new_payment(
        NewPayment {
            amount_minor: body.amount_minor,
            currency_code: body.currency_code,
            received_on: body.received_on,
            method: body.method,
            reference: body.reference,
            note: body.note,
        },
        Utc::now().date_naive(),
    )
    .map_err(ApiError::ValidationFailed)?;

    let created = db::payments::create(&state.db_pool, contract_id, ctx.workspace_id, &validated)
        .await
        .map_err(map_create_error)?;

    Ok((StatusCode::CREATED, Json(PaymentResponse::from(created))))
}

fn map_create_error(err: db::payments::CreatePaymentError) -> ApiError {
    use db::payments::CreatePaymentError;
    match err {
        CreatePaymentError::ContractNotFound => ApiError::ContractNotFound,
        CreatePaymentError::ContractCancelled => ApiError::ContractCancelled,
        CreatePaymentError::Validation(errors) => ApiError::ValidationFailed(errors),
        CreatePaymentError::Database(err) => map_db_error("creating payment", err),
    }
}

// ---------------------------------------------------------------------
// POST /rental-contracts/:contract_id/payments/:payment_id/reverse
// ---------------------------------------------------------------------

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReversePaymentRequest {
    pub reason: String,
}

/// Reverses an existing receipt. See the module doc comment and
/// `domain::payment`'s module doc comment for why this adds a new row
/// rather than editing or deleting the original.
pub async fn reverse_payment(
    State(state): State<AppState>,
    ctx: AuthContext,
    AppPath((contract_id, payment_id)): AppPath<(Uuid, Uuid)>,
    AppJson(body): AppJson<ReversePaymentRequest>,
) -> Result<(StatusCode, Json<PaymentResponse>), ApiError> {
    require_contract(&state, contract_id, ctx.workspace_id).await?;

    let validated = domain::payment::validate_new_payment_reversal(NewPaymentReversal {
        reason: body.reason,
    })
    .map_err(ApiError::ValidationFailed)?;

    let reversal = db::payments::reverse(
        &state.db_pool,
        payment_id,
        ctx.workspace_id,
        contract_id,
        &validated,
    )
    .await
    .map_err(map_reverse_error)?
    .ok_or(ApiError::PaymentNotFound)?;

    Ok((StatusCode::CREATED, Json(PaymentResponse::from(reversal))))
}

fn map_reverse_error(err: db::payments::ReversePaymentError) -> ApiError {
    use db::payments::ReversePaymentError;
    match err {
        ReversePaymentError::InvalidReversal => ApiError::InvalidPaymentReversal,
        ReversePaymentError::AlreadyReversed => ApiError::PaymentAlreadyReversed,
        ReversePaymentError::Database(err) => map_db_error("reversing payment", err),
    }
}
