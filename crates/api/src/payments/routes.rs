//! Manual payment record HTTP handlers:
//!
//! ```text
//! GET  /rental-contracts/:contract_id/payments
//! POST /rental-contracts/:contract_id/payments
//! POST /rental-contracts/:contract_id/payments/:payment_id/reverse
//! POST /rental-contracts/:contract_id/payments/:payment_id/reallocate
//! GET  /rental-contracts/:contract_id/payments/:payment_id/reallocations
//! GET  /rental-contracts/:contract_id/payment-allocation-periods
//! ```
//!
//! A payment is a plain, append-only fact: money was received. There is no
//! `PATCH`/`DELETE` here at all — a mistaken receipt is corrected only by
//! reversing it (see `domain::payment`'s module doc comment), which adds a
//! second row with the exact opposite amount rather than editing or
//! removing the original. Which *period(s)* a receipt's amount counts
//! toward is a separate, later concern (Phase 3, PR 3.3's automatic
//! allocation, PR 3.4's manual reallocation below) — never edited by
//! rewriting the payment row itself.

use std::collections::HashMap;

use axum::extract::{Query, State};
use axum::http::StatusCode;
use axum::Json;
use chrono::{DateTime, NaiveDate, Utc};
use domain::payment::{NewPayment, NewPaymentReversal, PaymentMethod, ValidatedPayment};
use domain::payment_allocation::{Allocation, NewReallocation};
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
pub struct PaymentAllocationResponse {
    pub period_start: NaiveDate,
    pub amount_minor: i64,
}

impl From<db::payment_allocations::PaymentAllocation> for PaymentAllocationResponse {
    fn from(row: db::payment_allocations::PaymentAllocation) -> Self {
        PaymentAllocationResponse {
            period_start: row.period_start,
            amount_minor: row.amount_minor,
        }
    }
}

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
    /// Which calendar-month period(s) this payment's amount has been
    /// allocated to (Phase 3, PR 3.3) — empty for a payment not yet
    /// allocated to anything (e.g. an ad-hoc receipt that arrived before
    /// any period had generated obligations). See
    /// `domain::payment_allocation`'s module doc comment.
    pub allocations: Vec<PaymentAllocationResponse>,
    pub created_at: DateTime<Utc>,
}

/// Builds a `PaymentResponse` from a payment row and its already-fetched
/// allocations — not a plain `From` impl, since hydrating allocations
/// needs its own database round trip the caller has already made (batched
/// across a whole contract for [`list_payments`], or a single lookup for
/// [`create_payment`]/[`reverse_payment`]).
pub(crate) fn to_payment_response(
    row: db::payments::Payment,
    allocations: Vec<db::payment_allocations::PaymentAllocation>,
) -> PaymentResponse {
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
        allocations: allocations
            .into_iter()
            .map(PaymentAllocationResponse::from)
            .collect(),
        created_at: row.created_at,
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

    // One batched query for every payment's allocations, rather than one
    // query per row — the same reasoning `payment_schedule::
    // list_for_workspace` already applies to its own cross-contract read.
    let allocations =
        db::payment_allocations::list_for_contract(&state.db_pool, contract_id, ctx.workspace_id)
            .await
            .map_err(|err| map_db_error("listing payment allocations", err))?;
    let mut allocations_by_payment: HashMap<Uuid, Vec<db::payment_allocations::PaymentAllocation>> =
        HashMap::new();
    for allocation in allocations {
        allocations_by_payment
            .entry(allocation.payment_id)
            .or_default()
            .push(allocation);
    }

    Ok(Json(PaymentListResponse {
        payments: rows
            .into_iter()
            .map(|row| {
                let allocations = allocations_by_payment.remove(&row.id).unwrap_or_default();
                to_payment_response(row, allocations)
            })
            .collect(),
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

    let (created, allocations) =
        db::payments::create(&state.db_pool, contract_id, ctx.workspace_id, &validated)
            .await
            .map_err(map_create_error)?;

    Ok((
        StatusCode::CREATED,
        Json(to_payment_response(created, allocations)),
    ))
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

    let (reversal, allocations) = db::payments::reverse(
        &state.db_pool,
        payment_id,
        ctx.workspace_id,
        contract_id,
        &validated,
    )
    .await
    .map_err(map_reverse_error)?
    .ok_or(ApiError::PaymentNotFound)?;

    Ok((
        StatusCode::CREATED,
        Json(to_payment_response(reversal, allocations)),
    ))
}

fn map_reverse_error(err: db::payments::ReversePaymentError) -> ApiError {
    use db::payments::ReversePaymentError;
    match err {
        ReversePaymentError::InvalidReversal => ApiError::InvalidPaymentReversal,
        ReversePaymentError::AlreadyReversed => ApiError::PaymentAlreadyReversed,
        ReversePaymentError::Database(err) => map_db_error("reversing payment", err),
    }
}

// ---------------------------------------------------------------------
// POST /rental-contracts/:contract_id/payments/:payment_id/reallocate
// ---------------------------------------------------------------------

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReallocationEntryRequest {
    pub period_start: NaiveDate,
    pub amount_minor: i64,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReallocatePaymentRequest {
    pub reason: String,
    pub allocations: Vec<ReallocationEntryRequest>,
}

/// Replaces a receipt's entire current allocation with a landlord-chosen
/// distribution. See `db::payments::reallocate`'s doc comment for the
/// eligibility rules (only an unreversed receipt, only periods the
/// contract has generated obligations for, total bounded by the payment's
/// own amount) and `domain::payment_allocation`'s module doc comment for
/// why this stays scoped to one payment's own money.
pub async fn reallocate_payment(
    State(state): State<AppState>,
    ctx: AuthContext,
    AppPath((contract_id, payment_id)): AppPath<(Uuid, Uuid)>,
    AppJson(body): AppJson<ReallocatePaymentRequest>,
) -> Result<Json<PaymentResponse>, ApiError> {
    require_contract(&state, contract_id, ctx.workspace_id).await?;

    let validated = domain::payment_allocation::validate_new_reallocation(NewReallocation {
        reason: body.reason,
        allocations: body
            .allocations
            .into_iter()
            .map(|entry| Allocation {
                period_start: entry.period_start,
                amount_minor: entry.amount_minor,
            })
            .collect(),
    })
    .map_err(ApiError::ValidationFailed)?;

    let (payment, allocations, _reallocation) = db::payments::reallocate(
        &state.db_pool,
        payment_id,
        ctx.workspace_id,
        contract_id,
        &validated,
    )
    .await
    .map_err(map_reallocate_error)?;

    Ok(Json(to_payment_response(payment, allocations)))
}

fn map_reallocate_error(err: db::payments::ReallocatePaymentError) -> ApiError {
    use db::payments::ReallocatePaymentError;
    match err {
        ReallocatePaymentError::PaymentNotFound => ApiError::PaymentNotFound,
        ReallocatePaymentError::ContractNotFound => ApiError::ContractNotFound,
        ReallocatePaymentError::ContractCancelled => ApiError::ContractCancelled,
        ReallocatePaymentError::InvalidReallocation => ApiError::InvalidPaymentReallocation,
        ReallocatePaymentError::Unchanged => ApiError::PaymentReallocationUnchanged,
        ReallocatePaymentError::Validation(errors) => ApiError::ValidationFailed(errors),
        ReallocatePaymentError::Database(err) => map_db_error("reallocating payment", err),
    }
}

// ---------------------------------------------------------------------
// GET /rental-contracts/:contract_id/payments/:payment_id/reallocations
// ---------------------------------------------------------------------

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReallocationEntryResponse {
    pub period_start: NaiveDate,
    pub amount_minor: i64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PaymentReallocationResponse {
    pub id: Uuid,
    pub reason: String,
    pub before: Vec<ReallocationEntryResponse>,
    pub after: Vec<ReallocationEntryResponse>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PaymentReallocationListResponse {
    pub reallocations: Vec<PaymentReallocationResponse>,
}

/// The audit trail behind a payment's current allocation — every manual
/// reallocation ever performed against it, newest first, each with its own
/// before/after snapshot. See `db::payment_reallocations`'s module doc
/// comment for why this is a separate, append-only history rather than a
/// view over `payment_allocations` itself.
pub async fn list_payment_reallocations(
    State(state): State<AppState>,
    ctx: AuthContext,
    AppPath((contract_id, payment_id)): AppPath<(Uuid, Uuid)>,
) -> Result<Json<PaymentReallocationListResponse>, ApiError> {
    require_contract(&state, contract_id, ctx.workspace_id).await?;
    db::payments::find_by_id_and_contract(
        &state.db_pool,
        payment_id,
        contract_id,
        ctx.workspace_id,
    )
    .await
    .map_err(|err| map_db_error("loading payment for reallocation history", err))?
    .ok_or(ApiError::PaymentNotFound)?;

    let events = db::payment_reallocations::list_for_payment(
        &state.db_pool,
        payment_id,
        contract_id,
        ctx.workspace_id,
    )
    .await
    .map_err(|err| map_db_error("listing payment reallocations", err))?;

    let event_ids: Vec<Uuid> = events.iter().map(|event| event.id).collect();
    let entries = db::payment_reallocations::list_entries_for_reallocations(
        &state.db_pool,
        &event_ids,
        ctx.workspace_id,
    )
    .await
    .map_err(|err| map_db_error("listing payment reallocation entries", err))?;

    let mut entries_by_reallocation: HashMap<
        Uuid,
        (
            Vec<ReallocationEntryResponse>,
            Vec<ReallocationEntryResponse>,
        ),
    > = HashMap::new();
    for (side, entry) in entries {
        let bucket = entries_by_reallocation
            .entry(entry.reallocation_id)
            .or_default();
        let response = ReallocationEntryResponse {
            period_start: entry.period_start,
            amount_minor: entry.amount_minor,
        };
        if side == "before" {
            bucket.0.push(response);
        } else {
            bucket.1.push(response);
        }
    }

    Ok(Json(PaymentReallocationListResponse {
        reallocations: events
            .into_iter()
            .map(|event| {
                let (before, after) = entries_by_reallocation
                    .remove(&event.id)
                    .unwrap_or_default();
                PaymentReallocationResponse {
                    id: event.id,
                    reason: event.reason,
                    before,
                    after,
                    created_at: event.created_at,
                }
            })
            .collect(),
    }))
}

// ---------------------------------------------------------------------
// GET /rental-contracts/:contract_id/payment-allocation-periods
// ---------------------------------------------------------------------

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AllocationPeriodResponse {
    pub period_start: NaiveDate,
    pub expected_amount_minor: i64,
    pub allocated_amount_minor: i64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AllocationPeriodListResponse {
    pub periods: Vec<AllocationPeriodResponse>,
}

#[derive(Debug, Deserialize)]
pub struct ListAllocationPeriodsQuery {
    #[serde(default, rename = "paymentId")]
    pub payment_id: Option<Uuid>,
}

/// The candidate periods a reallocation dialog offers the landlord, so the
/// frontend never has to guess which `periodStart` values `db::payments::
/// reallocate` would actually accept — deliberately bounded (see
/// `db::payment_allocations::relevant_periods_for_reallocation`'s doc
/// comment), not every period this contract has ever generated
/// `monthly_obligations` for. Pass `?paymentId=` (the payment the dialog
/// is currently reallocating) so a period that payment already fully
/// covers, but nothing else is still outstanding for, still appears —
/// without it, only genuinely outstanding periods are returned.
pub async fn list_allocation_periods(
    State(state): State<AppState>,
    ctx: AuthContext,
    AppPath(contract_id): AppPath<Uuid>,
    Query(query): Query<ListAllocationPeriodsQuery>,
) -> Result<Json<AllocationPeriodListResponse>, ApiError> {
    require_contract(&state, contract_id, ctx.workspace_id).await?;

    let periods = db::payment_allocations::relevant_periods_for_reallocation(
        &state.db_pool,
        contract_id,
        ctx.workspace_id,
        query.payment_id,
    )
    .await
    .map_err(|err| map_db_error("listing payment allocation periods", err))?;

    Ok(Json(AllocationPeriodListResponse {
        periods: periods
            .into_iter()
            .map(|period| AllocationPeriodResponse {
                period_start: period.period_start,
                expected_amount_minor: period.expected_amount_minor,
                allocated_amount_minor: period.already_allocated_amount_minor,
            })
            .collect(),
    }))
}
