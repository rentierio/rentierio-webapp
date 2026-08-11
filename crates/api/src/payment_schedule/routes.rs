//! Payment schedule HTTP handlers:
//!
//! ```text
//! GET  /payment-schedule
//! POST /rental-contracts/:contract_id/payment-schedule/:period_start/confirm
//! ```
//!
//! `GET /payment-schedule` is workspace-wide, not contract-nested — it is
//! the backend for the "Platby" sidebar page (previously a planned-only
//! placeholder), which shows every current contract's expected monthly
//! total across the whole workspace, not the ledger of a single contract
//! (that remains `payments::routes`, unchanged, still shown on each
//! contract's own "Předpisy a platby" tab). Every currently-occupied
//! contract's schedule is refreshed (`db::monthly_obligations::
//! generate_current_and_next_period`) before being read, so opening this
//! page always reflects the latest charge terms immediately — the daily
//! background sweep (`crate::scheduler`) is what keeps it fresh even when
//! nobody opens the page at all.
//!
//! `POST .../confirm` is the one-click "Přišlo dnes"/"Přišlo…" action: it
//! creates an ordinary receipt (`domain::payment`) for the period's
//! already-computed expected total, tagged with `coversPeriodStart` — see
//! `db::payments::confirm_scheduled`. Reversing that receipt (the existing
//! `POST /rental-contracts/:contract_id/payments/:payment_id/reverse`
//! endpoint, unchanged) is how a mistaken confirmation is undone; there is
//! no separate "unconfirm" action.

use axum::extract::State;
use axum::http::StatusCode;
use axum::Json;
use chrono::{NaiveDate, Utc};
use domain::payment_schedule::{derive_schedule_status, ScheduleStatus};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::auth::context::AuthContext;
use crate::error::{ApiError, AppJson, AppPath};
use crate::payments::routes::PaymentResponse;
use crate::state::AppState;

fn map_db_error(context: &'static str, err: db::Error) -> ApiError {
    tracing::error!(error = %err, context, "database error");
    ApiError::ServiceUnavailable
}

/// `generate_current_and_next_period` can only fail with `Database` here:
/// the contracts this handler calls it for were just loaded as `Current`
/// (never cancelled), and the periods it computes internally are always
/// valid — `ContractNotFound`/`ContractCancelled`/`Validation` are
/// unreachable in practice, so they're logged as unexpected rather than
/// panicking on an assumption that could theoretically still be wrong.
fn map_generate_error(err: db::monthly_obligations::GenerateObligationsError) -> ApiError {
    use db::monthly_obligations::GenerateObligationsError;
    match err {
        GenerateObligationsError::Database(err) => map_db_error("refreshing payment schedule", err),
        other => {
            tracing::error!(error = ?other, "unexpected error refreshing payment schedule for a current contract");
            ApiError::ServiceUnavailable
        }
    }
}

// ---------------------------------------------------------------------
// GET /payment-schedule
// ---------------------------------------------------------------------

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PaymentScheduleEntryResponse {
    pub contract_id: Uuid,
    pub property_name: String,
    pub unit_name: String,
    pub tenant_name: String,
    pub period_start: NaiveDate,
    pub due_on: NaiveDate,
    pub expected_amount_minor: i64,
    pub paid_amount_minor: i64,
    pub currency_code: String,
    pub status: ScheduleStatus,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PaymentScheduleListResponse {
    pub entries: Vec<PaymentScheduleEntryResponse>,
}

/// The primary contact's "First Last" for `contract_id` among `parties`,
/// or a neutral placeholder if somehow none is marked primary (every
/// contract requires exactly one at creation, but this stays defensive
/// rather than panicking on a row this handler doesn't itself validate).
fn primary_tenant_name(
    parties: &[db::rental_contracts::PartyWithPerson],
    contract_id: Uuid,
) -> String {
    parties
        .iter()
        .find(|party| party.contract_id == contract_id && party.is_primary_contact)
        .map(|party| format!("{} {}", party.first_name, party.last_name))
        .unwrap_or_else(|| "—".to_string())
}

pub async fn list_payment_schedule(
    State(state): State<AppState>,
    ctx: AuthContext,
) -> Result<Json<PaymentScheduleListResponse>, ApiError> {
    let today = Utc::now().date_naive();

    let contracts = db::rental_contracts::list_for_workspace(
        &state.db_pool,
        ctx.workspace_id,
        db::rental_contracts::ContractListFilter::Current,
    )
    .await
    .map_err(|err| map_db_error("listing contracts for payment schedule", err))?;

    let contract_ids: Vec<Uuid> = contracts.iter().map(|contract| contract.id).collect();
    let parties = db::rental_contracts::list_parties_with_person_for_contracts(
        &state.db_pool,
        &contract_ids,
        ctx.workspace_id,
    )
    .await
    .map_err(|err| map_db_error("listing contract parties for payment schedule", err))?;

    let mut entries = Vec::new();
    for contract in &contracts {
        db::monthly_obligations::generate_current_and_next_period(
            &state.db_pool,
            contract.id,
            ctx.workspace_id,
            today,
        )
        .await
        .map_err(map_generate_error)?;

        let schedule =
            db::payment_schedule::list_for_contract(&state.db_pool, contract.id, ctx.workspace_id)
                .await
                .map_err(|err| map_db_error("listing payment schedule", err))?;

        let tenant_name = primary_tenant_name(&parties, contract.id);
        for row in schedule {
            let status = derive_schedule_status(
                row.expected_amount_minor,
                row.paid_amount_minor,
                row.due_on,
                today,
            );
            entries.push(PaymentScheduleEntryResponse {
                contract_id: contract.id,
                property_name: contract.property_name.clone(),
                unit_name: contract.unit_name.clone(),
                tenant_name: tenant_name.clone(),
                period_start: row.period_start,
                due_on: row.due_on,
                expected_amount_minor: row.expected_amount_minor,
                paid_amount_minor: row.paid_amount_minor,
                currency_code: row.currency_code,
                status,
            });
        }
    }

    entries.sort_by(|a, b| {
        a.due_on
            .cmp(&b.due_on)
            .then_with(|| a.property_name.cmp(&b.property_name))
            .then_with(|| a.unit_name.cmp(&b.unit_name))
    });

    Ok(Json(PaymentScheduleListResponse { entries }))
}

// ---------------------------------------------------------------------
// POST /rental-contracts/:contract_id/payment-schedule/:period_start/confirm
// ---------------------------------------------------------------------

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConfirmScheduledPaymentRequest {
    pub received_on: NaiveDate,
}

pub async fn confirm_scheduled_payment(
    State(state): State<AppState>,
    ctx: AuthContext,
    AppPath((contract_id, period_start)): AppPath<(Uuid, NaiveDate)>,
    AppJson(body): AppJson<ConfirmScheduledPaymentRequest>,
) -> Result<(StatusCode, Json<PaymentResponse>), ApiError> {
    let created = db::payments::confirm_scheduled(
        &state.db_pool,
        contract_id,
        ctx.workspace_id,
        period_start,
        body.received_on,
    )
    .await
    .map_err(map_confirm_error)?;

    Ok((StatusCode::CREATED, Json(PaymentResponse::from(created))))
}

fn map_confirm_error(err: db::payments::ConfirmScheduledPaymentError) -> ApiError {
    use db::payments::ConfirmScheduledPaymentError;
    match err {
        ConfirmScheduledPaymentError::ContractNotFound => ApiError::ContractNotFound,
        ConfirmScheduledPaymentError::ContractCancelled => ApiError::ContractCancelled,
        ConfirmScheduledPaymentError::PeriodNotScheduled => ApiError::PaymentSchedulePeriodNotFound,
        ConfirmScheduledPaymentError::AlreadyPaid => ApiError::PaymentSchedulePeriodAlreadyPaid,
        ConfirmScheduledPaymentError::Validation(errors) => ApiError::ValidationFailed(errors),
        ConfirmScheduledPaymentError::Database(err) => {
            map_db_error("confirming scheduled payment", err)
        }
    }
}
