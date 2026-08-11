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
//! already-computed expected total, with one `payment_allocations` row
//! targeting that period — see `db::payments::confirm_scheduled` and
//! `domain::payment_allocation`. Reversing that receipt (the existing
//! `POST /rental-contracts/:contract_id/payments/:payment_id/reverse`
//! endpoint, unchanged) is how a mistaken confirmation is undone; there is
//! no separate "unconfirm" action.

use axum::extract::State;
use axum::http::StatusCode;
use axum::Json;
use chrono::{Datelike, NaiveDate, Utc};
use domain::payment_schedule::{derive_schedule_status, ScheduleStatus};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::auth::context::AuthContext;
use crate::error::{ApiError, AppJson, AppPath};
use crate::payments::routes::{to_payment_response, PaymentResponse};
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

/// The first of the calendar month `date` falls in.
fn first_of_month(date: NaiveDate) -> NaiveDate {
    NaiveDate::from_ymd_opt(date.year(), date.month(), 1)
        .expect("every valid date has a first-of-its-month")
}

/// The first of the calendar month right after `period_start` (which must
/// itself already be the first of a month) — the same pair of helpers
/// `db::monthly_obligations` uses internally, duplicated here (rather than
/// exposed from that module) since this is the only other place that needs
/// to name "this month" and "next month" rather than just generate them.
fn first_of_next_month(period_start: NaiveDate) -> NaiveDate {
    let (year, month) = if period_start.month() == 12 {
        (period_start.year() + 1, 1)
    } else {
        (period_start.year(), period_start.month() + 1)
    };
    NaiveDate::from_ymd_opt(year, month, 1).expect("adding one month stays in range")
}

pub async fn list_payment_schedule(
    State(state): State<AppState>,
    ctx: AuthContext,
) -> Result<Json<PaymentScheduleListResponse>, ApiError> {
    let today = Utc::now().date_naive();
    let current_period = first_of_month(today);
    let next_period = first_of_next_month(current_period);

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

    // Generation stays one call per contract — each one needs its own
    // `FOR UPDATE` lock on that contract row (see `generate_for_period`'s
    // doc comment), so it can't be batched into a single query. The
    // listing that follows can be, though: one grouped join across every
    // contract instead of one query per contract in this loop.
    for contract in &contracts {
        db::monthly_obligations::generate_current_and_next_period(
            &state.db_pool,
            contract.id,
            ctx.workspace_id,
            today,
        )
        .await
        .map_err(map_generate_error)?;
    }

    let schedule =
        db::payment_schedule::list_for_workspace(&state.db_pool, ctx.workspace_id, &contract_ids)
            .await
            .map_err(|err| map_db_error("listing payment schedule", err))?;

    let contracts_by_id: std::collections::HashMap<
        Uuid,
        &db::rental_contracts::ContractWithLocation,
    > = contracts
        .iter()
        .map(|contract| (contract.id, contract))
        .collect();

    let mut entries = Vec::new();
    // `list_for_workspace` returns every period each contract has ever had
    // obligations generated for; the "Platby" page only ever shows "this
    // month" and "next month" (see CLAUDE.md's "Payment schedule"
    // section) — without this filter the list would grow by one row per
    // contract per month, forever.
    for row in schedule
        .into_iter()
        .filter(|row| row.period_start == current_period || row.period_start == next_period)
    {
        let Some(contract) = contracts_by_id.get(&row.contract_id) else {
            continue;
        };
        let status = derive_schedule_status(
            row.expected_amount_minor,
            row.paid_amount_minor,
            row.due_on,
            today,
        );
        entries.push(PaymentScheduleEntryResponse {
            contract_id: row.contract_id,
            property_name: contract.property_name.clone(),
            unit_name: contract.unit_name.clone(),
            tenant_name: primary_tenant_name(&parties, row.contract_id),
            period_start: row.period_start,
            due_on: row.due_on,
            expected_amount_minor: row.expected_amount_minor,
            paid_amount_minor: row.paid_amount_minor,
            currency_code: row.currency_code,
            status,
        });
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
    let allocations =
        db::payment_allocations::list_for_payment(&state.db_pool, created.id, ctx.workspace_id)
            .await
            .map_err(|err| map_db_error("listing payment allocations", err))?;

    Ok((
        StatusCode::CREATED,
        Json(to_payment_response(created, allocations)),
    ))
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
