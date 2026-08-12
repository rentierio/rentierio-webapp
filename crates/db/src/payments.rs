//! Workspace-scoped persistence for manual payment records — append-only,
//! mirroring `deposits`'s workspace-isolation and contract-locking
//! conventions, simplified to just a receipt and its optional reversal
//! (see `domain::payment`'s module doc comment for why there is no
//! increase/return/deduction/correction kind here).

use chrono::{DateTime, NaiveDate, Utc};
use domain::payment::{ValidatedPayment, ValidatedPaymentReversal};
use domain::payment_allocation::{allocate_oldest_due_first, ValidatedReallocation};
use domain::validation::FieldError;
use sqlx::FromRow;
use uuid::Uuid;

use crate::PgPool;

#[derive(Debug, Clone, FromRow)]
pub struct Payment {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub contract_id: Uuid,
    pub kind: String,
    pub amount_minor: i64,
    pub currency_code: String,
    pub received_on: NaiveDate,
    pub method: Option<String>,
    pub reference: Option<String>,
    pub source: String,
    pub note: Option<String>,
    pub reverses_payment_id: Option<Uuid>,
    pub created_at: DateTime<Utc>,
}

const PAYMENT_COLUMNS: &str = "id, workspace_id, contract_id, kind, amount_minor, currency_code, \
     received_on, method, reference, source, note, reverses_payment_id, created_at";

/// Locks the parent contract `FOR SHARE` — mirrors `recurring_charges::
/// lock_and_check_contract`'s reasoning: a guard against the row locked
/// inside its own transaction, not a stale read from before it started.
/// [`reverse`] is this function's only caller today — it only needs to
/// serialize against a concurrent contract cancellation (which checks the
/// net received amount), so it discards the returned `(status,
/// currency_code)` entirely. [`create`] and [`confirm_scheduled`] both
/// need the heavier [`lock_contract_for_update`] instead, for their own
/// read-then-decide checks.
async fn lock_contract(
    conn: &mut sqlx::PgConnection,
    contract_id: Uuid,
    workspace_id: Uuid,
) -> Result<Option<(String, String)>, sqlx::Error> {
    sqlx::query_as(
        "SELECT status, currency_code FROM rental_contracts
         WHERE id = $1 AND workspace_id = $2
         FOR SHARE",
    )
    .bind(contract_id)
    .bind(workspace_id)
    .fetch_optional(conn)
    .await
}

/// Locks the parent contract `FOR UPDATE` — used by both [`confirm_scheduled`]
/// and [`create`], each of which reads a balance and then decides whether to
/// insert based on it: two concurrent confirmations for the same period, or
/// two concurrent ad-hoc receipts for the same contract, must never both pass
/// that read-then-decide check. [`reverse`] is the one write path that stays
/// on the lighter `FOR SHARE` in [`lock_contract`] — it only guards against a
/// concurrent contract cancellation, never reads a balance to decide what to
/// write. Mirrors `monthly_obligations::generate_for_period`'s own reasoning
/// for choosing `FOR UPDATE` over `FOR SHARE`.
async fn lock_contract_for_update(
    conn: &mut sqlx::PgConnection,
    contract_id: Uuid,
    workspace_id: Uuid,
) -> Result<Option<(String, String)>, sqlx::Error> {
    sqlx::query_as(
        "SELECT status, currency_code FROM rental_contracts
         WHERE id = $1 AND workspace_id = $2
         FOR UPDATE",
    )
    .bind(contract_id)
    .bind(workspace_id)
    .fetch_optional(conn)
    .await
}

#[derive(Debug, thiserror::Error)]
pub enum CreatePaymentError {
    #[error("contract not found in workspace")]
    ContractNotFound,
    /// A cancelled contract's tenancy never started (see
    /// `rental_contracts::cancel`'s doc comment), so it can never have
    /// received a payment either — the same rule
    /// `recurring_charges::CreateChargeError::ContractCancelled` enforces
    /// for a new charge.
    #[error("contract is cancelled and cannot receive new payments")]
    ContractCancelled,
    /// The payment's `currencyCode` doesn't match its contract's.
    #[error("one or more fields are invalid for this contract")]
    Validation(Vec<FieldError>),
    #[error(transparent)]
    Database(#[from] sqlx::Error),
}

/// Records a manual receipt against a contract, then auto-allocates its
/// amount across the contract's outstanding periods, oldest due date
/// first (`domain::payment_allocation::allocate_oldest_due_first`) —
/// unlike [`confirm_scheduled`], which the landlord points at one specific
/// period, an ad-hoc receipt just says "the tenant paid X" and this
/// figures out what it's for. Locks the contract row `FOR UPDATE`, not
/// [`lock_contract`]'s lighter `FOR SHARE`: two concurrent ad-hoc receipts
/// must never both read the same "outstanding" balance and over-allocate
/// the same period, the same reasoning [`confirm_scheduled`] already
/// documents for its own lock choice. A cancelled contract is rejected
/// outright, and a currency mismatch is rejected as a `Validation` error.
/// `source` is always written as `'manual'` — this function only ever
/// backs the manual-entry endpoint.
///
/// Returns the new allocation rows alongside the payment itself (each
/// already produced by its own `INSERT ... RETURNING`), so a caller never
/// needs a second, post-commit query just to see what this call just
/// wrote.
pub async fn create(
    pool: &PgPool,
    contract_id: Uuid,
    workspace_id: Uuid,
    payment: &ValidatedPayment,
) -> Result<(Payment, Vec<crate::payment_allocations::PaymentAllocation>), CreatePaymentError> {
    let mut tx = pool.begin().await?;

    let contract = lock_contract_for_update(&mut tx, contract_id, workspace_id).await?;
    let Some((status, contract_currency_code)) = contract else {
        return Err(CreatePaymentError::ContractNotFound);
    };
    if status == "cancelled" {
        return Err(CreatePaymentError::ContractCancelled);
    }

    if let Err(errors) = domain::payment::validate_payment_currency_matches_contract(
        &contract_currency_code,
        &payment.currency_code,
    ) {
        return Err(CreatePaymentError::Validation(errors));
    }

    let created = sqlx::query_as::<_, Payment>(&format!(
        "INSERT INTO payments
             (workspace_id, contract_id, kind, amount_minor, currency_code, received_on,
              method, reference, source, note)
         VALUES ($1, $2, 'receipt', $3, $4, $5, $6, $7, 'manual', $8)
         RETURNING {PAYMENT_COLUMNS}"
    ))
    .bind(workspace_id)
    .bind(contract_id)
    .bind(payment.amount_minor)
    .bind(&payment.currency_code)
    .bind(payment.received_on)
    .bind(payment.method.as_str())
    .bind(&payment.reference)
    .bind(&payment.note)
    .fetch_one(&mut *tx)
    .await?;

    let periods = crate::payment_allocations::outstanding_periods_for_contract(
        &mut *tx,
        contract_id,
        workspace_id,
    )
    .await?;
    let mut allocations = Vec::new();
    for allocation in allocate_oldest_due_first(created.amount_minor, &periods) {
        allocations.push(
            crate::payment_allocations::insert(
                &mut *tx,
                workspace_id,
                contract_id,
                created.id,
                allocation.period_start,
                allocation.amount_minor,
            )
            .await?,
        );
    }

    tx.commit().await?;
    Ok((created, allocations))
}

/// Every payment for a contract (receipts and reversals alike), oldest
/// received date first (then `created_at`/`id` as a deterministic
/// tiebreak) — the same ordering `deposits::list_for_contract` uses for
/// its ledger.
pub async fn list_for_contract(
    pool: &PgPool,
    contract_id: Uuid,
    workspace_id: Uuid,
) -> Result<Vec<Payment>, sqlx::Error> {
    sqlx::query_as::<_, Payment>(&format!(
        "SELECT {PAYMENT_COLUMNS} FROM payments
         WHERE contract_id = $1 AND workspace_id = $2
         ORDER BY received_on, created_at, id"
    ))
    .bind(contract_id)
    .bind(workspace_id)
    .fetch_all(pool)
    .await
}

/// A single payment, scoped by `contract_id` as well as `workspace_id` —
/// used by read-only handlers that take a specific `payment_id` in the
/// URL (unlike `reverse`/`reallocate`, which resolve their own target as
/// part of a locked `SELECT` inside their own transaction). Returns `None`
/// for a payment that doesn't exist, or that exists but belongs to a
/// *different* contract or workspace — both must be indistinguishable
/// from "not found" to the caller.
pub async fn find_by_id_and_contract(
    pool: &PgPool,
    payment_id: Uuid,
    contract_id: Uuid,
    workspace_id: Uuid,
) -> Result<Option<Payment>, sqlx::Error> {
    sqlx::query_as::<_, Payment>(&format!(
        "SELECT {PAYMENT_COLUMNS} FROM payments
         WHERE id = $1 AND contract_id = $2 AND workspace_id = $3"
    ))
    .bind(payment_id)
    .bind(contract_id)
    .bind(workspace_id)
    .fetch_optional(pool)
    .await
}

/// The net amount actually received against a contract (every row's
/// signed `amount_minor` summed, so an already-reversed receipt
/// contributes nothing) — used by `rental_contracts::cancel` to block
/// cancelling a contract that still has unaccounted-for money recorded
/// against it, the same "money actually received/held must be dealt with
/// before cancelling" rule `deposit_transactions`'s held-balance check
/// already enforces. Generic over `PgExecutor` (mirroring
/// `unit_has_current_or_future_contract`'s reasoning) so `cancel` can run
/// this inside its own transaction, against the contract row it already
/// locked, instead of a second, separate connection.
pub async fn net_received_amount_minor<'e, E: sqlx::PgExecutor<'e>>(
    executor: E,
    contract_id: Uuid,
    workspace_id: Uuid,
) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT COALESCE(SUM(amount_minor), 0)::BIGINT FROM payments
         WHERE contract_id = $1 AND workspace_id = $2",
    )
    .bind(contract_id)
    .bind(workspace_id)
    .fetch_one(executor)
    .await
}

#[derive(Debug, thiserror::Error)]
pub enum ReversePaymentError {
    /// A reversal was requested against a row that is itself a reversal —
    /// mirrors `deposits::CreateDepositTransactionError::InvalidReversal`:
    /// reversing a reversal would make the accounting history ambiguous.
    #[error("cannot reverse a reversal")]
    InvalidReversal,
    /// A reversal already exists for the requested original payment (the
    /// database's `payments_one_reversal_per_payment` partial unique
    /// index rejected the insert).
    #[error("this payment has already been reversed")]
    AlreadyReversed,
    #[error(transparent)]
    Database(#[from] sqlx::Error),
}

/// Reverses an existing receipt: locks the parent contract `FOR SHARE`
/// then the target payment `FOR UPDATE`, and inserts a new row with the
/// exact opposite amount, linked back via `reverses_payment_id`. The
/// original row is never edited — see `domain::payment`'s module doc
/// comment.
///
/// Every allocation row the target payment had is mirrored onto the
/// reversal with the exact opposite amount, targeting the same periods —
/// this is what makes `SUM(amount_minor)` over `payment_allocations` for a
/// period self-netting, the same trick `payments.amount_minor` itself
/// already uses. No new "unconfirm" logic needed: a period a reversed
/// receipt was fully or partially allocated to simply drops back to its
/// pre-reversal outstanding balance.
///
/// Returns the reversal's own new allocation rows alongside it, the same
/// reasoning [`create`]'s doc comment gives for avoiding a second,
/// post-commit query.
pub async fn reverse(
    pool: &PgPool,
    payment_id: Uuid,
    workspace_id: Uuid,
    contract_id: Uuid,
    reversal: &ValidatedPaymentReversal,
) -> Result<
    Option<(Payment, Vec<crate::payment_allocations::PaymentAllocation>)>,
    ReversePaymentError,
> {
    let mut tx = pool.begin().await?;

    // Locked only to serialize against a concurrent contract cancellation
    // (which checks the net received amount) — its own fields aren't
    // needed here.
    lock_contract(&mut tx, contract_id, workspace_id).await?;

    let target = sqlx::query_as::<_, Payment>(&format!(
        "SELECT {PAYMENT_COLUMNS} FROM payments
         WHERE id = $1 AND contract_id = $2 AND workspace_id = $3
         FOR UPDATE"
    ))
    .bind(payment_id)
    .bind(contract_id)
    .bind(workspace_id)
    .fetch_optional(&mut *tx)
    .await?;

    let Some(target) = target else {
        return Ok(None);
    };
    if target.kind != "receipt" {
        return Err(ReversePaymentError::InvalidReversal);
    }

    let already_reversed: bool =
        sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM payments WHERE reverses_payment_id = $1)")
            .bind(target.id)
            .fetch_one(&mut *tx)
            .await?;
    if already_reversed {
        return Err(ReversePaymentError::AlreadyReversed);
    }

    let created = sqlx::query_as::<_, Payment>(&format!(
        "INSERT INTO payments
             (workspace_id, contract_id, kind, amount_minor, currency_code, received_on,
              method, reference, source, note, reverses_payment_id)
         VALUES ($1, $2, 'reversal', $3, $4, $5, NULL, $6, 'manual', $7, $8)
         RETURNING {PAYMENT_COLUMNS}"
    ))
    .bind(workspace_id)
    .bind(contract_id)
    .bind(-target.amount_minor)
    .bind(&target.currency_code)
    .bind(Utc::now().date_naive())
    .bind(&target.reference)
    .bind(&reversal.reason)
    .bind(target.id)
    .fetch_one(&mut *tx)
    .await?;

    let target_allocations =
        crate::payment_allocations::list_for_payment(&mut *tx, target.id, workspace_id).await?;
    let mut mirrored_allocations = Vec::with_capacity(target_allocations.len());
    for allocation in target_allocations {
        mirrored_allocations.push(
            crate::payment_allocations::insert(
                &mut *tx,
                workspace_id,
                contract_id,
                created.id,
                allocation.period_start,
                -allocation.amount_minor,
            )
            .await?,
        );
    }

    tx.commit().await?;
    Ok(Some((created, mirrored_allocations)))
}

#[derive(Debug, thiserror::Error)]
pub enum ReallocatePaymentError {
    #[error("payment not found in workspace/contract")]
    PaymentNotFound,
    #[error("contract not found in workspace")]
    ContractNotFound,
    /// Same rule as [`CreatePaymentError::ContractCancelled`].
    #[error("contract is cancelled and cannot have its payments reallocated")]
    ContractCancelled,
    /// The target is itself a reversal (nothing of its own to
    /// redistribute — it only ever mirrors another payment's allocation),
    /// or it's a receipt that has already been reversed (reallocating it
    /// now would desync from the reversal's own already-mirrored rows).
    #[error("only an unreversed receipt can be reallocated")]
    InvalidReallocation,
    /// A proposed period isn't one this contract has generated
    /// `monthly_obligations` for.
    #[error("one or more fields are invalid for this reallocation")]
    Validation(Vec<FieldError>),
    /// The proposed distribution is identical to what's already live —
    /// nothing would actually change, so nothing should be logged (the
    /// same "a proposal that changes nothing is meaningless" rule
    /// `rental_contracts::validate_proposed_ends_on_change` already
    /// applies to a contract's own pending-change proposals).
    #[error("this reallocation would not change anything")]
    Unchanged,
    #[error(transparent)]
    Database(#[from] sqlx::Error),
}

/// Replaces a receipt's *entire* current allocation with a landlord-chosen
/// distribution across the contract's own periods, in one transaction that
/// also records an immutable before/after audit row via
/// `db::payment_reallocations::create` (see that module's doc comment for
/// why this is a separate table from `payment_allocations` itself).
/// Deliberately scoped to one payment's own money: moving an amount
/// between two *different* payments isn't supported — a landlord who wants
/// that reallocates each payment separately, since each is independently
/// bounded by its own `amountMinor`.
///
/// Locks the contract row `FOR UPDATE` (the same read-then-decide
/// reasoning [`create`]/`confirm_scheduled` already document), then the
/// target payment `FOR UPDATE`. Only an unreversed receipt is eligible —
/// see [`ReallocatePaymentError::InvalidReallocation`]. Rejects a period
/// the contract has no generated `monthly_obligations` for, and a total
/// exceeding the payment's own `amountMinor` (both DB-dependent checks
/// `domain::payment_allocation::validate_new_reallocation` itself can't
/// make — the latter calls back into
/// `validate_reallocation_total_within_payment_amount` against the row
/// locked here, mirroring `validate_payment_currency_matches_contract`'s
/// split), and a proposal identical to the payment's current live
/// allocation.
///
/// Returns the payment row itself (unchanged, but already locked and read
/// here) alongside its new allocation rows and the reallocation event that
/// was just recorded, the same reasoning [`create`]'s doc comment gives
/// for avoiding a second, post-commit query.
pub async fn reallocate(
    pool: &PgPool,
    payment_id: Uuid,
    workspace_id: Uuid,
    contract_id: Uuid,
    reallocation: &ValidatedReallocation,
) -> Result<
    (
        Payment,
        Vec<crate::payment_allocations::PaymentAllocation>,
        crate::payment_reallocations::PaymentReallocation,
    ),
    ReallocatePaymentError,
> {
    let mut tx = pool.begin().await?;

    let contract = lock_contract_for_update(&mut tx, contract_id, workspace_id).await?;
    let Some((status, _currency_code)) = contract else {
        return Err(ReallocatePaymentError::ContractNotFound);
    };
    if status == "cancelled" {
        return Err(ReallocatePaymentError::ContractCancelled);
    }

    let target = sqlx::query_as::<_, Payment>(&format!(
        "SELECT {PAYMENT_COLUMNS} FROM payments
         WHERE id = $1 AND contract_id = $2 AND workspace_id = $3
         FOR UPDATE"
    ))
    .bind(payment_id)
    .bind(contract_id)
    .bind(workspace_id)
    .fetch_optional(&mut *tx)
    .await?;
    let Some(target) = target else {
        return Err(ReallocatePaymentError::PaymentNotFound);
    };
    if target.kind != "receipt" {
        return Err(ReallocatePaymentError::InvalidReallocation);
    }
    let already_reversed: bool =
        sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM payments WHERE reverses_payment_id = $1)")
            .bind(target.id)
            .fetch_one(&mut *tx)
            .await?;
    if already_reversed {
        return Err(ReallocatePaymentError::InvalidReallocation);
    }

    let known_periods: std::collections::HashSet<NaiveDate> =
        crate::payment_allocations::outstanding_periods_for_contract(
            &mut *tx,
            contract_id,
            workspace_id,
        )
        .await?
        .into_iter()
        .map(|period| period.period_start)
        .collect();
    let mut errors = Vec::new();
    for (index, entry) in reallocation.allocations.iter().enumerate() {
        if !known_periods.contains(&entry.period_start) {
            errors.push(FieldError::new(
                format!("allocations[{index}].periodStart"),
                "unknown_period",
                "This contract has no generated obligations for this period.",
            ));
        }
    }
    if let Err(total_errors) =
        domain::payment_allocation::validate_reallocation_total_within_payment_amount(
            &reallocation.allocations,
            target.amount_minor,
        )
    {
        errors.extend(total_errors);
    }
    if !errors.is_empty() {
        return Err(ReallocatePaymentError::Validation(errors));
    }

    let before: Vec<domain::payment_allocation::Allocation> =
        crate::payment_allocations::list_for_payment(&mut *tx, target.id, workspace_id)
            .await?
            .into_iter()
            .map(|row| domain::payment_allocation::Allocation {
                period_start: row.period_start,
                amount_minor: row.amount_minor,
            })
            .collect();

    let mut before_sorted = before.clone();
    before_sorted.sort_by_key(|entry| entry.period_start);
    let mut after_sorted = reallocation.allocations.clone();
    after_sorted.sort_by_key(|entry| entry.period_start);
    if before_sorted == after_sorted {
        return Err(ReallocatePaymentError::Unchanged);
    }

    crate::payment_allocations::delete_for_payment(&mut *tx, target.id, workspace_id).await?;

    let mut new_allocations = Vec::with_capacity(reallocation.allocations.len());
    for entry in &reallocation.allocations {
        new_allocations.push(
            crate::payment_allocations::insert(
                &mut *tx,
                workspace_id,
                contract_id,
                target.id,
                entry.period_start,
                entry.amount_minor,
            )
            .await?,
        );
    }

    let (reallocation_row, _entries) = crate::payment_reallocations::create(
        &mut tx,
        workspace_id,
        contract_id,
        target.id,
        &reallocation.reason,
        &before,
        &reallocation.allocations,
    )
    .await?;

    tx.commit().await?;
    Ok((target, new_allocations, reallocation_row))
}

#[derive(Debug, thiserror::Error)]
pub enum ConfirmScheduledPaymentError {
    #[error("contract not found in workspace")]
    ContractNotFound,
    /// Same rule as [`CreatePaymentError::ContractCancelled`].
    #[error("contract is cancelled and cannot receive new payments")]
    ContractCancelled,
    /// No `monthly_obligations` rows exist for this `(contract_id,
    /// period_start)` — there is nothing to confirm. `db::payment_schedule
    /// ::list_for_contract` never surfaces a period without generated
    /// obligations, so in practice this only guards against a stale or
    /// hand-crafted period, not an expected path through the UI.
    #[error("no expected payment is scheduled for this period")]
    PeriodNotScheduled,
    /// Confirmed payments already covering this period meet or exceed the
    /// expected total — confirming again would double-count it. Guards
    /// against a double-submitted click, the same shape
    /// [`ReversePaymentError::AlreadyReversed`] guards against.
    #[error("this period has already been confirmed as paid")]
    AlreadyPaid,
    #[error("one or more fields are invalid for this confirmation")]
    Validation(Vec<FieldError>),
    #[error(transparent)]
    Database(#[from] sqlx::Error),
}

/// A receipt confirming from the automatically-generated payment schedule
/// is always recorded as a bank transfer — the two-button "Přišlo
/// dnes"/"Přišlo…" confirmation flow this backs never asks the landlord to
/// pick a method, since that would defeat the point of a one-click
/// confirmation. A landlord who actually received it by cash/card/other
/// method instead can still record that precisely via the ordinary ad-hoc
/// [`create`] entry point.
const SCHEDULED_PAYMENT_METHOD: &str = "bank_transfer";

/// Confirms a payment-schedule period as received: locks the contract row
/// `FOR UPDATE` (see [`lock_contract_for_update`] — deliberately the
/// exclusive lock, not [`lock_contract`]'s `FOR SHARE`, so two concurrent
/// confirmations for the same period serialize instead of both reading
/// "not yet paid" and both inserting a receipt), computes the period's
/// expected total directly from `monthly_obligations` (never trusted from
/// the caller — the amount is never user-typed for a schedule confirmation,
/// unlike the ad-hoc [`create`] entry point), and inserts a receipt for the
/// outstanding amount (the expected total minus whatever already covers
/// this period), with exactly one `payment_allocations` row targeting that
/// same period. Unlike [`create`]'s oldest-due-first spillover, this never
/// needs to touch a second period: the amount is always defined as exactly
/// this period's remainder, so it can never overpay it. Rejects a period
/// with nothing scheduled, and a period already fully confirmed (see
/// [`ConfirmScheduledPaymentError::AlreadyPaid`]) — both checked against
/// rows locked/read inside this same transaction, not a stale read from
/// before it started.
///
/// Returns the new allocation row alongside the payment itself, the same
/// reasoning [`create`]'s doc comment gives for avoiding a second,
/// post-commit query.
pub async fn confirm_scheduled(
    pool: &PgPool,
    contract_id: Uuid,
    workspace_id: Uuid,
    period_start: NaiveDate,
    received_on: NaiveDate,
) -> Result<(Payment, crate::payment_allocations::PaymentAllocation), ConfirmScheduledPaymentError>
{
    if let Err(errors) =
        domain::payment::validate_received_on_not_in_future(received_on, Utc::now().date_naive())
    {
        return Err(ConfirmScheduledPaymentError::Validation(errors));
    }

    let mut tx = pool.begin().await?;

    let contract = lock_contract_for_update(&mut tx, contract_id, workspace_id).await?;
    let Some((status, currency_code)) = contract else {
        return Err(ConfirmScheduledPaymentError::ContractNotFound);
    };
    if status == "cancelled" {
        return Err(ConfirmScheduledPaymentError::ContractCancelled);
    }

    let expected_amount_minor: i64 = sqlx::query_scalar(
        "SELECT COALESCE(SUM(amount_minor), 0)::BIGINT FROM monthly_obligations
         WHERE contract_id = $1 AND workspace_id = $2 AND period_start = $3",
    )
    .bind(contract_id)
    .bind(workspace_id)
    .bind(period_start)
    .fetch_one(&mut *tx)
    .await?;
    if expected_amount_minor <= 0 {
        return Err(ConfirmScheduledPaymentError::PeriodNotScheduled);
    }

    let paid_amount_minor: i64 = sqlx::query_scalar(
        "SELECT COALESCE(SUM(amount_minor), 0)::BIGINT FROM payment_allocations
         WHERE contract_id = $1 AND workspace_id = $2 AND period_start = $3",
    )
    .bind(contract_id)
    .bind(workspace_id)
    .bind(period_start)
    .fetch_one(&mut *tx)
    .await?;
    if paid_amount_minor >= expected_amount_minor {
        return Err(ConfirmScheduledPaymentError::AlreadyPaid);
    }

    let created = sqlx::query_as::<_, Payment>(&format!(
        "INSERT INTO payments
             (workspace_id, contract_id, kind, amount_minor, currency_code, received_on,
              method, source)
         VALUES ($1, $2, 'receipt', $3, $4, $5, $6, 'manual')
         RETURNING {PAYMENT_COLUMNS}"
    ))
    .bind(workspace_id)
    .bind(contract_id)
    .bind(expected_amount_minor - paid_amount_minor)
    .bind(&currency_code)
    .bind(received_on)
    .bind(SCHEDULED_PAYMENT_METHOD)
    .fetch_one(&mut *tx)
    .await?;

    let allocation = crate::payment_allocations::insert(
        &mut *tx,
        workspace_id,
        contract_id,
        created.id,
        period_start,
        created.amount_minor,
    )
    .await?;

    tx.commit().await?;
    Ok((created, allocation))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::test_pool;
    use chrono::Datelike;
    use domain::payment::{
        validate_new_payment, validate_new_payment_reversal, NewPayment, NewPaymentReversal,
        PaymentMethod,
    };
    use domain::person::{validate_new_person, NewPerson};
    use domain::property::{validate_new_property, NewProperty};
    use domain::rental_contract::{validate_new_rental_contract, NewRentalContract};
    use domain::unit::{validate_new_unit, NewUnit};

    async fn create_workspace(pool: &PgPool) -> Uuid {
        crate::workspaces::create(pool, &format!("Ws {}", Uuid::new_v4()))
            .await
            .unwrap()
            .id
    }

    async fn create_contract(pool: &PgPool, workspace_id: Uuid) -> Uuid {
        create_contract_starting(
            pool,
            workspace_id,
            NaiveDate::from_ymd_opt(2027, 1, 1).unwrap(),
        )
        .await
    }

    /// Like [`create_contract`], but with a caller-chosen `starts_on` —
    /// needed by any test that also cancels the contract, since
    /// cancellation requires `starts_on` to still be in the future
    /// relative to *today*.
    async fn create_contract_starting(
        pool: &PgPool,
        workspace_id: Uuid,
        starts_on: NaiveDate,
    ) -> Uuid {
        let property = validate_new_property(NewProperty {
            name: format!("Prop {}", Uuid::new_v4()),
            street: "Testovaci".to_string(),
            house_number: "1".to_string(),
            address_line_2: None,
            city: "Praha".to_string(),
            postal_code: "10000".to_string(),
            country_code: "CZ".to_string(),
            note: None,
        })
        .unwrap();
        let unit = validate_new_unit(NewUnit {
            name: "Byt 1".to_string(),
            unit_number: None,
            unit_type: "apartment".to_string(),
            floor_number: Some(0),
            floor_label: None,
            disposition: None,
            area_m2: None,
            note: None,
        })
        .unwrap();
        let (_property, units) =
            crate::properties::create_with_units(pool, workspace_id, &property, &[unit])
                .await
                .unwrap();
        let unit_id = units[0].id;

        let person = validate_new_person(NewPerson {
            first_name: "Jan".to_string(),
            last_name: "Novak".to_string(),
            email: Some(format!("jan-{}@example.test", Uuid::new_v4())),
            phone: None,
            date_of_birth: None,
            address: None,
            note: None,
        })
        .unwrap();
        let contract = validate_new_rental_contract(NewRentalContract {
            unit_id,
            contract_number: None,
            starts_on,
            ends_on: None,
            monthly_rent_amount_minor: 1_450_000,
            currency_code: "CZK".to_string(),
            payment_due_day: 15,
            required_deposit_amount_minor: 2_900_000,
            note: None,
        })
        .unwrap();
        let parties = vec![crate::rental_contracts::PartyInput {
            person: crate::rental_contracts::PartyPersonInput::New(Box::new(person)),
            is_primary_contact: true,
        }];
        let (created, _) =
            crate::rental_contracts::create_with_parties(pool, workspace_id, &contract, &parties)
                .await
                .unwrap();
        created.id
    }

    fn sample_payment(amount_minor: i64, received_on: NaiveDate) -> ValidatedPayment {
        validate_new_payment(
            NewPayment {
                amount_minor,
                currency_code: "CZK".to_string(),
                received_on,
                method: PaymentMethod::BankTransfer,
                reference: Some("VS 2027001".to_string()),
                note: None,
            },
            Utc::now().date_naive(),
        )
        .unwrap()
    }

    fn sample_reversal(reason: &str) -> ValidatedPaymentReversal {
        validate_new_payment_reversal(NewPaymentReversal {
            reason: reason.to_string(),
        })
        .unwrap()
    }

    /// A `received_on` a payment test can safely use: `received_on` must
    /// never be in the future relative to the *real* clock
    /// (`domain::payment::validate_new_payment`), unlike a contract's own
    /// `starts_on` elsewhere in this file, which only ever compares
    /// against other fixed dates, not against today.
    fn days_ago(days: i64) -> NaiveDate {
        Utc::now().date_naive() - chrono::Duration::days(days)
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn creates_and_lists_a_payment_for_a_contract() {
        let pool = test_pool().await;
        let workspace_id = create_workspace(&pool).await;
        let contract_id = create_contract(&pool, workspace_id).await;

        let payment = sample_payment(145_000, days_ago(30));
        let (created, _allocations) = create(&pool, contract_id, workspace_id, &payment)
            .await
            .unwrap();
        assert_eq!(created.contract_id, contract_id);
        assert_eq!(created.kind, "receipt");
        assert_eq!(created.amount_minor, 145_000);
        assert_eq!(created.currency_code, "CZK");
        assert_eq!(created.method.as_deref(), Some("bank_transfer"));
        assert_eq!(created.reference.as_deref(), Some("VS 2027001"));
        assert_eq!(created.source, "manual");

        let listed = list_for_contract(&pool, contract_id, workspace_id)
            .await
            .unwrap();
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].id, created.id);
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn create_rejects_a_contract_from_another_workspace() {
        let pool = test_pool().await;
        let workspace_a = create_workspace(&pool).await;
        let workspace_b = create_workspace(&pool).await;
        let contract_id = create_contract(&pool, workspace_a).await;

        let payment = sample_payment(145_000, days_ago(30));
        let result = create(&pool, contract_id, workspace_b, &payment).await;
        assert!(matches!(result, Err(CreatePaymentError::ContractNotFound)));
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn create_rejects_a_cancelled_contract() {
        let pool = test_pool().await;
        let workspace_id = create_workspace(&pool).await;
        let future_start = Utc::now().date_naive() + chrono::Duration::days(60);
        let contract_id = create_contract_starting(&pool, workspace_id, future_start).await;
        crate::rental_contracts::cancel(&pool, contract_id, workspace_id)
            .await
            .unwrap();

        let payment = sample_payment(145_000, Utc::now().date_naive());
        let result = create(&pool, contract_id, workspace_id, &payment).await;
        assert!(matches!(result, Err(CreatePaymentError::ContractCancelled)));
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn create_allows_a_terminated_contract() {
        let pool = test_pool().await;
        let workspace_id = create_workspace(&pool).await;
        let contract_id = create_contract(&pool, workspace_id).await;
        crate::rental_contracts::terminate(
            &pool,
            contract_id,
            workspace_id,
            NaiveDate::from_ymd_opt(2027, 6, 30).unwrap(),
        )
        .await
        .unwrap();

        let payment = sample_payment(145_000, days_ago(30));
        assert!(create(&pool, contract_id, workspace_id, &payment)
            .await
            .is_ok());
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn create_rejects_a_currency_mismatch_with_the_contract() {
        let pool = test_pool().await;
        let workspace_id = create_workspace(&pool).await;
        // create_contract's contract always uses CZK.
        let contract_id = create_contract(&pool, workspace_id).await;

        let payment = validate_new_payment(
            NewPayment {
                amount_minor: 145_000,
                currency_code: "EUR".to_string(),
                received_on: days_ago(30),
                method: PaymentMethod::Cash,
                reference: None,
                note: None,
            },
            Utc::now().date_naive(),
        )
        .unwrap();

        let result = create(&pool, contract_id, workspace_id, &payment).await;
        let Err(CreatePaymentError::Validation(errors)) = result else {
            panic!("expected a Validation error, got {result:?}");
        };
        assert!(errors
            .iter()
            .any(|e| e.field == "currencyCode" && e.code == "must_match_contract_currency"));
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn list_for_contract_is_isolated_by_workspace() {
        let pool = test_pool().await;
        let workspace_a = create_workspace(&pool).await;
        let workspace_b = create_workspace(&pool).await;
        let contract_id = create_contract(&pool, workspace_a).await;
        create(
            &pool,
            contract_id,
            workspace_a,
            &sample_payment(145_000, days_ago(30)),
        )
        .await
        .unwrap();

        let listed = list_for_contract(&pool, contract_id, workspace_b)
            .await
            .unwrap();
        assert!(listed.is_empty());
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn multiple_payments_are_ordered_by_received_date() {
        let pool = test_pool().await;
        let workspace_id = create_workspace(&pool).await;
        let contract_id = create_contract(&pool, workspace_id).await;

        let earlier = days_ago(60);
        let later = days_ago(10);
        create(
            &pool,
            contract_id,
            workspace_id,
            &sample_payment(145_000, later),
        )
        .await
        .unwrap();
        create(
            &pool,
            contract_id,
            workspace_id,
            &sample_payment(145_000, earlier),
        )
        .await
        .unwrap();

        let listed = list_for_contract(&pool, contract_id, workspace_id)
            .await
            .unwrap();
        assert_eq!(listed.len(), 2);
        assert_eq!(listed[0].received_on, earlier);
        assert_eq!(listed[1].received_on, later);
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn reverse_creates_an_opposite_row_linked_to_the_original() {
        let pool = test_pool().await;
        let workspace_id = create_workspace(&pool).await;
        let contract_id = create_contract(&pool, workspace_id).await;

        let (created, _allocations) = create(
            &pool,
            contract_id,
            workspace_id,
            &sample_payment(145_000, days_ago(30)),
        )
        .await
        .unwrap();

        let (reversal, _reversal_allocations) = reverse(
            &pool,
            created.id,
            workspace_id,
            contract_id,
            &sample_reversal("Entered twice by mistake"),
        )
        .await
        .unwrap()
        .unwrap();
        assert_eq!(reversal.kind, "reversal");
        assert_eq!(reversal.amount_minor, -145_000);
        assert_eq!(reversal.reverses_payment_id, Some(created.id));
        assert_eq!(reversal.note.as_deref(), Some("Entered twice by mistake"));

        let listed = list_for_contract(&pool, contract_id, workspace_id)
            .await
            .unwrap();
        assert_eq!(listed.len(), 2);

        let net = net_received_amount_minor(&pool, contract_id, workspace_id)
            .await
            .unwrap();
        assert_eq!(net, 0);
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn reverse_rejects_a_payment_that_was_already_reversed() {
        let pool = test_pool().await;
        let workspace_id = create_workspace(&pool).await;
        let contract_id = create_contract(&pool, workspace_id).await;

        let (created, _allocations) = create(
            &pool,
            contract_id,
            workspace_id,
            &sample_payment(145_000, days_ago(30)),
        )
        .await
        .unwrap();
        reverse(
            &pool,
            created.id,
            workspace_id,
            contract_id,
            &sample_reversal("First reversal"),
        )
        .await
        .unwrap();

        let result = reverse(
            &pool,
            created.id,
            workspace_id,
            contract_id,
            &sample_reversal("Second attempt"),
        )
        .await;
        assert!(matches!(result, Err(ReversePaymentError::AlreadyReversed)));
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn reverse_rejects_reversing_a_reversal() {
        let pool = test_pool().await;
        let workspace_id = create_workspace(&pool).await;
        let contract_id = create_contract(&pool, workspace_id).await;

        let (created, _allocations) = create(
            &pool,
            contract_id,
            workspace_id,
            &sample_payment(145_000, days_ago(30)),
        )
        .await
        .unwrap();
        let (reversal, _reversal_allocations) = reverse(
            &pool,
            created.id,
            workspace_id,
            contract_id,
            &sample_reversal("Entered twice by mistake"),
        )
        .await
        .unwrap()
        .unwrap();

        let result = reverse(
            &pool,
            reversal.id,
            workspace_id,
            contract_id,
            &sample_reversal("Trying to reverse the reversal"),
        )
        .await;
        assert!(matches!(result, Err(ReversePaymentError::InvalidReversal)));
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn reverse_returns_none_for_a_missing_payment() {
        let pool = test_pool().await;
        let workspace_id = create_workspace(&pool).await;
        let contract_id = create_contract(&pool, workspace_id).await;
        let result = reverse(
            &pool,
            Uuid::new_v4(),
            workspace_id,
            contract_id,
            &sample_reversal("Reason"),
        )
        .await
        .unwrap();
        assert!(result.is_none());
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn reverse_is_isolated_by_workspace() {
        let pool = test_pool().await;
        let workspace_a = create_workspace(&pool).await;
        let workspace_b = create_workspace(&pool).await;
        let contract_id = create_contract(&pool, workspace_a).await;

        let (created, _allocations) = create(
            &pool,
            contract_id,
            workspace_a,
            &sample_payment(145_000, days_ago(30)),
        )
        .await
        .unwrap();

        let result = reverse(
            &pool,
            created.id,
            workspace_b,
            contract_id,
            &sample_reversal("Reason"),
        )
        .await
        .unwrap();
        assert!(result.is_none());
    }

    /// Reversing an overpayment (only part of it landed on a generated
    /// period, the rest left unallocated — see
    /// `create_leaves_an_overpayment_beyond_every_generated_period_
    /// unallocated`) mirrors only the allocated portion, not the
    /// reversal's own full `amountMinor` — there is nothing to mirror for
    /// the part that was never allocated in the first place. The period
    /// still nets back to zero once the mirrored row lands.
    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn reverse_mirrors_only_the_allocated_portion_of_an_overpayment() {
        let pool = test_pool().await;
        let workspace_id = create_workspace(&pool).await;
        let contract_id = create_contract(&pool, workspace_id).await;
        let march = NaiveDate::from_ymd_opt(2027, 3, 1).unwrap();
        crate::monthly_obligations::generate_for_period(&pool, contract_id, workspace_id, march)
            .await
            .unwrap();

        let (created, allocations) = create(
            &pool,
            contract_id,
            workspace_id,
            &sample_payment(1_450_000 + 500_000, days_ago(1)),
        )
        .await
        .unwrap();
        assert_eq!(allocations.len(), 1);
        assert_eq!(allocations[0].amount_minor, 1_450_000);

        let (reversal, reversal_allocations) = reverse(
            &pool,
            created.id,
            workspace_id,
            contract_id,
            &sample_reversal("Overpayment recorded by mistake"),
        )
        .await
        .unwrap()
        .unwrap();
        assert_eq!(reversal.amount_minor, -(1_450_000 + 500_000));
        assert_eq!(reversal_allocations.len(), 1);
        assert_eq!(reversal_allocations[0].period_start, march);
        assert_eq!(reversal_allocations[0].amount_minor, -1_450_000);

        let mirrored_total: i64 = reversal_allocations.iter().map(|a| a.amount_minor).sum();
        assert!(mirrored_total.abs() < reversal.amount_minor.abs());

        let periods = crate::payment_allocations::outstanding_periods_for_contract(
            &pool,
            contract_id,
            workspace_id,
        )
        .await
        .unwrap();
        let march_balance = periods.iter().find(|p| p.period_start == march).unwrap();
        assert_eq!(march_balance.already_allocated_amount_minor, 0);
    }

    fn reallocation(
        reason: &str,
        allocations: Vec<domain::payment_allocation::Allocation>,
    ) -> ValidatedReallocation {
        domain::payment_allocation::validate_new_reallocation(
            domain::payment_allocation::NewReallocation {
                reason: reason.to_string(),
                allocations,
            },
        )
        .unwrap()
    }

    fn allocation_entry(
        period_start: NaiveDate,
        amount_minor: i64,
    ) -> domain::payment_allocation::Allocation {
        domain::payment_allocation::Allocation {
            period_start,
            amount_minor,
        }
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn reallocate_moves_a_payments_amount_to_a_different_period() {
        let pool = test_pool().await;
        let workspace_id = create_workspace(&pool).await;
        let contract_id = create_contract(&pool, workspace_id).await;
        let march = NaiveDate::from_ymd_opt(2027, 3, 1).unwrap();
        let april = NaiveDate::from_ymd_opt(2027, 4, 1).unwrap();
        crate::monthly_obligations::generate_for_period(&pool, contract_id, workspace_id, march)
            .await
            .unwrap();
        crate::monthly_obligations::generate_for_period(&pool, contract_id, workspace_id, april)
            .await
            .unwrap();

        let (created, allocations) = create(
            &pool,
            contract_id,
            workspace_id,
            &sample_payment(1_450_000, days_ago(1)),
        )
        .await
        .unwrap();
        assert_eq!(allocations[0].period_start, march);

        let (_payment, new_allocations, event) = reallocate(
            &pool,
            created.id,
            workspace_id,
            contract_id,
            &reallocation(
                "Tenant confirmed this was for April",
                vec![allocation_entry(april, 1_450_000)],
            ),
        )
        .await
        .unwrap();
        assert_eq!(new_allocations.len(), 1);
        assert_eq!(new_allocations[0].period_start, april);
        assert_eq!(new_allocations[0].amount_minor, 1_450_000);
        assert_eq!(event.reason, "Tenant confirmed this was for April");
        assert_eq!(event.payment_id, created.id);

        let periods = crate::payment_allocations::outstanding_periods_for_contract(
            &pool,
            contract_id,
            workspace_id,
        )
        .await
        .unwrap();
        let march_balance = periods.iter().find(|p| p.period_start == march).unwrap();
        assert_eq!(march_balance.already_allocated_amount_minor, 0);
        let april_balance = periods.iter().find(|p| p.period_start == april).unwrap();
        assert_eq!(april_balance.already_allocated_amount_minor, 1_450_000);
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn reallocate_records_a_before_and_after_audit_snapshot() {
        let pool = test_pool().await;
        let workspace_id = create_workspace(&pool).await;
        let contract_id = create_contract(&pool, workspace_id).await;
        let march = NaiveDate::from_ymd_opt(2027, 3, 1).unwrap();
        let april = NaiveDate::from_ymd_opt(2027, 4, 1).unwrap();
        crate::monthly_obligations::generate_for_period(&pool, contract_id, workspace_id, march)
            .await
            .unwrap();
        crate::monthly_obligations::generate_for_period(&pool, contract_id, workspace_id, april)
            .await
            .unwrap();

        let (created, _allocations) = create(
            &pool,
            contract_id,
            workspace_id,
            &sample_payment(1_450_000, days_ago(1)),
        )
        .await
        .unwrap();

        let (_payment, _new_allocations, event) = reallocate(
            &pool,
            created.id,
            workspace_id,
            contract_id,
            &reallocation("Moved to April", vec![allocation_entry(april, 1_450_000)]),
        )
        .await
        .unwrap();

        let history = crate::payment_reallocations::list_for_payment(
            &pool,
            created.id,
            contract_id,
            workspace_id,
        )
        .await
        .unwrap();
        assert_eq!(history.len(), 1);
        assert_eq!(history[0].id, event.id);

        let entries = crate::payment_reallocations::list_entries_for_reallocations(
            &pool,
            &[event.id],
            workspace_id,
        )
        .await
        .unwrap();
        let before: Vec<_> = entries
            .iter()
            .filter(|(side, _)| side == "before")
            .collect();
        let after: Vec<_> = entries.iter().filter(|(side, _)| side == "after").collect();
        assert_eq!(before.len(), 1);
        assert_eq!(before[0].1.period_start, march);
        assert_eq!(before[0].1.amount_minor, 1_450_000);
        assert_eq!(after.len(), 1);
        assert_eq!(after[0].1.period_start, april);
        assert_eq!(after[0].1.amount_minor, 1_450_000);
    }

    /// Reallocating the same payment twice must keep both audit-trail
    /// entries, newest first — a second correction never overwrites or
    /// hides the first one's own history.
    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn reallocate_twice_keeps_both_events_newest_first() {
        let pool = test_pool().await;
        let workspace_id = create_workspace(&pool).await;
        let contract_id = create_contract(&pool, workspace_id).await;
        let march = NaiveDate::from_ymd_opt(2027, 3, 1).unwrap();
        let april = NaiveDate::from_ymd_opt(2027, 4, 1).unwrap();
        let may = NaiveDate::from_ymd_opt(2027, 5, 1).unwrap();
        for period in [march, april, may] {
            crate::monthly_obligations::generate_for_period(
                &pool,
                contract_id,
                workspace_id,
                period,
            )
            .await
            .unwrap();
        }

        let (created, _allocations) = create(
            &pool,
            contract_id,
            workspace_id,
            &sample_payment(1_450_000, days_ago(1)),
        )
        .await
        .unwrap();

        let (_payment, _allocations, first_event) = reallocate(
            &pool,
            created.id,
            workspace_id,
            contract_id,
            &reallocation("Moved to April", vec![allocation_entry(april, 1_450_000)]),
        )
        .await
        .unwrap();
        let (_payment, _allocations, second_event) = reallocate(
            &pool,
            created.id,
            workspace_id,
            contract_id,
            &reallocation(
                "Actually it was May",
                vec![allocation_entry(may, 1_450_000)],
            ),
        )
        .await
        .unwrap();

        let history = crate::payment_reallocations::list_for_payment(
            &pool,
            created.id,
            contract_id,
            workspace_id,
        )
        .await
        .unwrap();
        assert_eq!(history.len(), 2);
        assert_eq!(history[0].id, second_event.id);
        assert_eq!(history[1].id, first_event.id);
    }

    /// The unscoped `DELETE FROM payment_allocations WHERE payment_id =
    /// $1` this function used to run (now routed through
    /// `payment_allocations::delete_for_payment`) must only ever touch the
    /// target payment's own rows — a second payment's allocation on the
    /// very same period it's being moved out of must survive untouched.
    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn reallocate_does_not_touch_a_different_payments_allocations() {
        let pool = test_pool().await;
        let workspace_id = create_workspace(&pool).await;
        let contract_id = create_contract(&pool, workspace_id).await;
        let march = NaiveDate::from_ymd_opt(2027, 3, 1).unwrap();
        let april = NaiveDate::from_ymd_opt(2027, 4, 1).unwrap();
        crate::monthly_obligations::generate_for_period(&pool, contract_id, workspace_id, march)
            .await
            .unwrap();
        crate::monthly_obligations::generate_for_period(&pool, contract_id, workspace_id, april)
            .await
            .unwrap();

        let (first, first_allocations) = create(
            &pool,
            contract_id,
            workspace_id,
            &sample_payment(725_000, days_ago(2)),
        )
        .await
        .unwrap();
        assert_eq!(first_allocations[0].period_start, march);

        let (second, _second_allocations) = create(
            &pool,
            contract_id,
            workspace_id,
            &sample_payment(1_450_000, days_ago(1)),
        )
        .await
        .unwrap();

        // Move the second payment's money to April; the first payment's
        // own 725_000 against March must remain exactly as it was.
        let (_payment, _new_allocations, _event) = reallocate(
            &pool,
            second.id,
            workspace_id,
            contract_id,
            &reallocation("Moved to April", vec![allocation_entry(april, 1_450_000)]),
        )
        .await
        .unwrap();

        let first_payment_allocations =
            crate::payment_allocations::list_for_payment(&pool, first.id, workspace_id)
                .await
                .unwrap();
        assert_eq!(first_payment_allocations.len(), 1);
        assert_eq!(first_payment_allocations[0].period_start, march);
        assert_eq!(first_payment_allocations[0].amount_minor, 725_000);
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn reallocate_can_split_across_two_periods() {
        let pool = test_pool().await;
        let workspace_id = create_workspace(&pool).await;
        let contract_id = create_contract(&pool, workspace_id).await;
        let march = NaiveDate::from_ymd_opt(2027, 3, 1).unwrap();
        let april = NaiveDate::from_ymd_opt(2027, 4, 1).unwrap();
        crate::monthly_obligations::generate_for_period(&pool, contract_id, workspace_id, march)
            .await
            .unwrap();
        crate::monthly_obligations::generate_for_period(&pool, contract_id, workspace_id, april)
            .await
            .unwrap();

        let (created, _allocations) = create(
            &pool,
            contract_id,
            workspace_id,
            &sample_payment(1_450_000, days_ago(1)),
        )
        .await
        .unwrap();

        let (_payment, new_allocations, _event) = reallocate(
            &pool,
            created.id,
            workspace_id,
            contract_id,
            &reallocation(
                "Split evenly across both months",
                vec![
                    allocation_entry(march, 725_000),
                    allocation_entry(april, 725_000),
                ],
            ),
        )
        .await
        .unwrap();
        assert_eq!(new_allocations.len(), 2);
        let total: i64 = new_allocations.iter().map(|a| a.amount_minor).sum();
        assert_eq!(total, 1_450_000);
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn reallocate_can_split_across_three_periods() {
        let pool = test_pool().await;
        let workspace_id = create_workspace(&pool).await;
        let contract_id = create_contract(&pool, workspace_id).await;
        let march = NaiveDate::from_ymd_opt(2027, 3, 1).unwrap();
        let april = NaiveDate::from_ymd_opt(2027, 4, 1).unwrap();
        let may = NaiveDate::from_ymd_opt(2027, 5, 1).unwrap();
        for period in [march, april, may] {
            crate::monthly_obligations::generate_for_period(
                &pool,
                contract_id,
                workspace_id,
                period,
            )
            .await
            .unwrap();
        }

        let (created, _allocations) = create(
            &pool,
            contract_id,
            workspace_id,
            &sample_payment(1_450_000 + 725_000, days_ago(1)),
        )
        .await
        .unwrap();

        let (_payment, new_allocations, _event) = reallocate(
            &pool,
            created.id,
            workspace_id,
            contract_id,
            &reallocation(
                "Split across three months",
                vec![
                    allocation_entry(march, 500_000),
                    allocation_entry(april, 500_000),
                    allocation_entry(may, 1_175_000),
                ],
            ),
        )
        .await
        .unwrap();
        assert_eq!(new_allocations.len(), 3);
        let total: i64 = new_allocations.iter().map(|a| a.amount_minor).sum();
        assert_eq!(total, 1_450_000 + 725_000);
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn reallocate_can_leave_part_of_the_payment_unallocated() {
        let pool = test_pool().await;
        let workspace_id = create_workspace(&pool).await;
        let contract_id = create_contract(&pool, workspace_id).await;
        let march = NaiveDate::from_ymd_opt(2027, 3, 1).unwrap();
        crate::monthly_obligations::generate_for_period(&pool, contract_id, workspace_id, march)
            .await
            .unwrap();

        let (created, _allocations) = create(
            &pool,
            contract_id,
            workspace_id,
            &sample_payment(1_450_000, days_ago(1)),
        )
        .await
        .unwrap();

        let (_payment, new_allocations, _event) = reallocate(
            &pool,
            created.id,
            workspace_id,
            contract_id,
            &reallocation(
                "Only part of this was actually for March",
                vec![allocation_entry(march, 500_000)],
            ),
        )
        .await
        .unwrap();
        assert_eq!(new_allocations.len(), 1);
        assert_eq!(new_allocations[0].amount_minor, 500_000);
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn reallocate_rejects_a_period_with_no_generated_obligations() {
        let pool = test_pool().await;
        let workspace_id = create_workspace(&pool).await;
        let contract_id = create_contract(&pool, workspace_id).await;
        let march = NaiveDate::from_ymd_opt(2027, 3, 1).unwrap();
        crate::monthly_obligations::generate_for_period(&pool, contract_id, workspace_id, march)
            .await
            .unwrap();
        let never_generated = NaiveDate::from_ymd_opt(2028, 1, 1).unwrap();

        let (created, _allocations) = create(
            &pool,
            contract_id,
            workspace_id,
            &sample_payment(1_450_000, days_ago(1)),
        )
        .await
        .unwrap();

        let result = reallocate(
            &pool,
            created.id,
            workspace_id,
            contract_id,
            &reallocation(
                "Bad guess",
                vec![allocation_entry(never_generated, 1_450_000)],
            ),
        )
        .await;
        let Err(ReallocatePaymentError::Validation(errors)) = result else {
            panic!("expected a Validation error, got {result:?}");
        };
        assert!(errors
            .iter()
            .any(|e| e.field == "allocations[0].periodStart" && e.code == "unknown_period"));
    }

    /// End-to-end proof that `reallocate` itself — not just the domain
    /// function in isolation — rejects a proposal whose total exceeds the
    /// payment's own amount, and that the rejection surfaces as a clean
    /// `Validation` error rather than ever reaching the database's own
    /// `payment_allocations` CHECK constraint.
    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn reallocate_rejects_a_total_exceeding_the_payments_own_amount() {
        let pool = test_pool().await;
        let workspace_id = create_workspace(&pool).await;
        let contract_id = create_contract(&pool, workspace_id).await;
        let march = NaiveDate::from_ymd_opt(2027, 3, 1).unwrap();
        let april = NaiveDate::from_ymd_opt(2027, 4, 1).unwrap();
        crate::monthly_obligations::generate_for_period(&pool, contract_id, workspace_id, march)
            .await
            .unwrap();
        crate::monthly_obligations::generate_for_period(&pool, contract_id, workspace_id, april)
            .await
            .unwrap();

        let (created, _allocations) = create(
            &pool,
            contract_id,
            workspace_id,
            &sample_payment(1_450_000, days_ago(1)),
        )
        .await
        .unwrap();

        let result = reallocate(
            &pool,
            created.id,
            workspace_id,
            contract_id,
            &reallocation(
                "Tenant claims they overpaid",
                vec![
                    allocation_entry(march, 1_450_000),
                    allocation_entry(april, 1),
                ],
            ),
        )
        .await;
        let Err(ReallocatePaymentError::Validation(errors)) = result else {
            panic!("expected a Validation error, got {result:?}");
        };
        assert!(errors
            .iter()
            .any(|e| e.field == "allocations" && e.code == "exceeds_payment_amount"));

        // The original allocation must survive untouched — a rejected
        // proposal never partially applies.
        let periods = crate::payment_allocations::outstanding_periods_for_contract(
            &pool,
            contract_id,
            workspace_id,
        )
        .await
        .unwrap();
        let march_balance = periods.iter().find(|p| p.period_start == march).unwrap();
        assert_eq!(march_balance.already_allocated_amount_minor, 1_450_000);
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn reallocate_rejects_a_no_op_proposal() {
        let pool = test_pool().await;
        let workspace_id = create_workspace(&pool).await;
        let contract_id = create_contract(&pool, workspace_id).await;
        let march = NaiveDate::from_ymd_opt(2027, 3, 1).unwrap();
        crate::monthly_obligations::generate_for_period(&pool, contract_id, workspace_id, march)
            .await
            .unwrap();

        let (created, allocations) = create(
            &pool,
            contract_id,
            workspace_id,
            &sample_payment(1_450_000, days_ago(1)),
        )
        .await
        .unwrap();
        assert_eq!(allocations[0].period_start, march);

        let result = reallocate(
            &pool,
            created.id,
            workspace_id,
            contract_id,
            &reallocation("No actual change", vec![allocation_entry(march, 1_450_000)]),
        )
        .await;
        assert!(matches!(result, Err(ReallocatePaymentError::Unchanged)));
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn reallocate_rejects_an_already_reversed_receipt() {
        let pool = test_pool().await;
        let workspace_id = create_workspace(&pool).await;
        let contract_id = create_contract(&pool, workspace_id).await;
        let march = NaiveDate::from_ymd_opt(2027, 3, 1).unwrap();
        let april = NaiveDate::from_ymd_opt(2027, 4, 1).unwrap();
        crate::monthly_obligations::generate_for_period(&pool, contract_id, workspace_id, march)
            .await
            .unwrap();
        crate::monthly_obligations::generate_for_period(&pool, contract_id, workspace_id, april)
            .await
            .unwrap();

        let (created, _allocations) = create(
            &pool,
            contract_id,
            workspace_id,
            &sample_payment(1_450_000, days_ago(1)),
        )
        .await
        .unwrap();
        reverse(
            &pool,
            created.id,
            workspace_id,
            contract_id,
            &sample_reversal("Entered twice by mistake"),
        )
        .await
        .unwrap();

        let result = reallocate(
            &pool,
            created.id,
            workspace_id,
            contract_id,
            &reallocation("Trying anyway", vec![allocation_entry(april, 1_450_000)]),
        )
        .await;
        assert!(matches!(
            result,
            Err(ReallocatePaymentError::InvalidReallocation)
        ));
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn reallocate_rejects_reallocating_a_reversal_itself() {
        let pool = test_pool().await;
        let workspace_id = create_workspace(&pool).await;
        let contract_id = create_contract(&pool, workspace_id).await;
        let march = NaiveDate::from_ymd_opt(2027, 3, 1).unwrap();
        crate::monthly_obligations::generate_for_period(&pool, contract_id, workspace_id, march)
            .await
            .unwrap();

        let (created, _allocations) = create(
            &pool,
            contract_id,
            workspace_id,
            &sample_payment(1_450_000, days_ago(1)),
        )
        .await
        .unwrap();
        let (reversal, _reversal_allocations) = reverse(
            &pool,
            created.id,
            workspace_id,
            contract_id,
            &sample_reversal("Entered twice by mistake"),
        )
        .await
        .unwrap()
        .unwrap();

        let result = reallocate(
            &pool,
            reversal.id,
            workspace_id,
            contract_id,
            &reallocation("Trying anyway", vec![allocation_entry(march, 1_450_000)]),
        )
        .await;
        assert!(matches!(
            result,
            Err(ReallocatePaymentError::InvalidReallocation)
        ));
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn reallocate_rejects_a_cancelled_contract() {
        let pool = test_pool().await;
        let workspace_id = create_workspace(&pool).await;
        let future_start = Utc::now().date_naive() + chrono::Duration::days(60);
        let contract_id = create_contract_starting(&pool, workspace_id, future_start).await;
        crate::rental_contracts::cancel(&pool, contract_id, workspace_id)
            .await
            .unwrap();

        let result = reallocate(
            &pool,
            Uuid::new_v4(),
            workspace_id,
            contract_id,
            &reallocation(
                "Doesn't matter",
                vec![allocation_entry(
                    NaiveDate::from_ymd_opt(2027, 1, 1).unwrap(),
                    1_000,
                )],
            ),
        )
        .await;
        assert!(matches!(
            result,
            Err(ReallocatePaymentError::ContractCancelled)
        ));
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn reallocate_returns_not_found_for_a_missing_payment() {
        let pool = test_pool().await;
        let workspace_id = create_workspace(&pool).await;
        let contract_id = create_contract(&pool, workspace_id).await;
        let march = NaiveDate::from_ymd_opt(2027, 3, 1).unwrap();
        crate::monthly_obligations::generate_for_period(&pool, contract_id, workspace_id, march)
            .await
            .unwrap();

        let result = reallocate(
            &pool,
            Uuid::new_v4(),
            workspace_id,
            contract_id,
            &reallocation("N/A", vec![allocation_entry(march, 1_000)]),
        )
        .await;
        assert!(matches!(
            result,
            Err(ReallocatePaymentError::PaymentNotFound)
        ));
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn reallocate_is_isolated_by_workspace() {
        let pool = test_pool().await;
        let workspace_a = create_workspace(&pool).await;
        let workspace_b = create_workspace(&pool).await;
        let contract_id = create_contract(&pool, workspace_a).await;
        let march = NaiveDate::from_ymd_opt(2027, 3, 1).unwrap();
        crate::monthly_obligations::generate_for_period(&pool, contract_id, workspace_a, march)
            .await
            .unwrap();

        let (created, _allocations) = create(
            &pool,
            contract_id,
            workspace_a,
            &sample_payment(1_450_000, days_ago(1)),
        )
        .await
        .unwrap();

        let result = reallocate(
            &pool,
            created.id,
            workspace_b,
            contract_id,
            &reallocation(
                "Cross-workspace attempt",
                vec![allocation_entry(march, 1_450_000)],
            ),
        )
        .await;
        assert!(matches!(
            result,
            Err(ReallocatePaymentError::ContractNotFound)
        ));
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn net_received_amount_is_zero_with_no_payments() {
        let pool = test_pool().await;
        let workspace_id = create_workspace(&pool).await;
        let contract_id = create_contract(&pool, workspace_id).await;
        let net = net_received_amount_minor(&pool, contract_id, workspace_id)
            .await
            .unwrap();
        assert_eq!(net, 0);
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn confirm_scheduled_creates_a_receipt_for_the_expected_total() {
        let pool = test_pool().await;
        let workspace_id = create_workspace(&pool).await;
        let contract_id = create_contract(&pool, workspace_id).await;
        let period = NaiveDate::from_ymd_opt(2027, 3, 1).unwrap();
        crate::monthly_obligations::generate_for_period(&pool, contract_id, workspace_id, period)
            .await
            .unwrap();

        let today = Utc::now().date_naive();
        let (confirmed, allocation) =
            confirm_scheduled(&pool, contract_id, workspace_id, period, today)
                .await
                .unwrap();
        assert_eq!(confirmed.kind, "receipt");
        assert_eq!(confirmed.amount_minor, 1_450_000);
        assert_eq!(confirmed.currency_code, "CZK");
        assert_eq!(confirmed.method.as_deref(), Some("bank_transfer"));
        assert_eq!(confirmed.received_on, today);
        assert_eq!(allocation.period_start, period);
        assert_eq!(allocation.amount_minor, 1_450_000);
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn confirm_scheduled_rejects_a_period_with_nothing_scheduled() {
        let pool = test_pool().await;
        let workspace_id = create_workspace(&pool).await;
        let contract_id = create_contract(&pool, workspace_id).await;
        let period = NaiveDate::from_ymd_opt(2027, 3, 1).unwrap();

        let result = confirm_scheduled(
            &pool,
            contract_id,
            workspace_id,
            period,
            Utc::now().date_naive(),
        )
        .await;
        assert!(matches!(
            result,
            Err(ConfirmScheduledPaymentError::PeriodNotScheduled)
        ));
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn confirm_scheduled_rejects_a_period_already_fully_paid() {
        let pool = test_pool().await;
        let workspace_id = create_workspace(&pool).await;
        let contract_id = create_contract(&pool, workspace_id).await;
        let period = NaiveDate::from_ymd_opt(2027, 3, 1).unwrap();
        crate::monthly_obligations::generate_for_period(&pool, contract_id, workspace_id, period)
            .await
            .unwrap();
        let today = Utc::now().date_naive();
        confirm_scheduled(&pool, contract_id, workspace_id, period, today)
            .await
            .unwrap();

        let result = confirm_scheduled(&pool, contract_id, workspace_id, period, today).await;
        assert!(matches!(
            result,
            Err(ConfirmScheduledPaymentError::AlreadyPaid)
        ));
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn confirm_scheduled_rejects_a_cancelled_contract() {
        let pool = test_pool().await;
        let workspace_id = create_workspace(&pool).await;
        let future_start = Utc::now().date_naive() + chrono::Duration::days(60);
        let contract_id = create_contract_starting(&pool, workspace_id, future_start).await;
        crate::monthly_obligations::generate_for_period(
            &pool,
            contract_id,
            workspace_id,
            NaiveDate::from_ymd_opt(future_start.year(), future_start.month(), 1).unwrap(),
        )
        .await
        .unwrap();
        crate::rental_contracts::cancel(&pool, contract_id, workspace_id)
            .await
            .unwrap();

        let result = confirm_scheduled(
            &pool,
            contract_id,
            workspace_id,
            NaiveDate::from_ymd_opt(future_start.year(), future_start.month(), 1).unwrap(),
            Utc::now().date_naive(),
        )
        .await;
        assert!(matches!(
            result,
            Err(ConfirmScheduledPaymentError::ContractCancelled)
        ));
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn confirm_scheduled_rejects_a_received_on_in_the_future() {
        let pool = test_pool().await;
        let workspace_id = create_workspace(&pool).await;
        let contract_id = create_contract(&pool, workspace_id).await;
        let period = NaiveDate::from_ymd_opt(2027, 3, 1).unwrap();
        crate::monthly_obligations::generate_for_period(&pool, contract_id, workspace_id, period)
            .await
            .unwrap();

        let far_future = Utc::now().date_naive() + chrono::Duration::days(3650);
        let result = confirm_scheduled(&pool, contract_id, workspace_id, period, far_future).await;
        let Err(ConfirmScheduledPaymentError::Validation(errors)) = result else {
            panic!("expected a Validation error, got {result:?}");
        };
        assert!(errors.iter().any(|e| e.field == "receivedOn"));
    }

    /// Two concurrent confirmations for the same period must never both
    /// succeed — the `FOR UPDATE` lock in [`lock_contract_for_update`]
    /// serializes them, so the second sees the first's receipt and is
    /// rejected as `AlreadyPaid` instead of double-recording the amount.
    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn concurrent_confirmations_for_the_same_period_do_not_double_pay() {
        let pool = test_pool().await;
        let workspace_id = create_workspace(&pool).await;
        let contract_id = create_contract(&pool, workspace_id).await;
        let period = NaiveDate::from_ymd_opt(2027, 3, 1).unwrap();
        crate::monthly_obligations::generate_for_period(&pool, contract_id, workspace_id, period)
            .await
            .unwrap();
        let today = Utc::now().date_naive();

        let (first, second) = tokio::join!(
            confirm_scheduled(&pool, contract_id, workspace_id, period, today),
            confirm_scheduled(&pool, contract_id, workspace_id, period, today),
        );
        let outcomes = [first, second];
        assert_eq!(outcomes.iter().filter(|r| r.is_ok()).count(), 1);
        assert_eq!(
            outcomes
                .iter()
                .filter(|r| matches!(r, Err(ConfirmScheduledPaymentError::AlreadyPaid)))
                .count(),
            1
        );

        let net: i64 = sqlx::query_scalar(
            "SELECT COALESCE(SUM(amount_minor), 0)::BIGINT FROM payment_allocations \
             WHERE contract_id = $1 AND workspace_id = $2 AND period_start = $3",
        )
        .bind(contract_id)
        .bind(workspace_id)
        .bind(period)
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(net, 1_450_000);
    }

    /// Reversing a schedule-confirming receipt must mirror its allocation
    /// onto the reversal row, or the period would still look paid after
    /// the reversal.
    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn reversing_a_scheduled_confirmation_mirrors_its_allocation() {
        let pool = test_pool().await;
        let workspace_id = create_workspace(&pool).await;
        let contract_id = create_contract(&pool, workspace_id).await;
        let period = NaiveDate::from_ymd_opt(2027, 3, 1).unwrap();
        crate::monthly_obligations::generate_for_period(&pool, contract_id, workspace_id, period)
            .await
            .unwrap();
        let (confirmed, _allocation) = confirm_scheduled(
            &pool,
            contract_id,
            workspace_id,
            period,
            Utc::now().date_naive(),
        )
        .await
        .unwrap();

        let (_reversal, reversal_allocations) = reverse(
            &pool,
            confirmed.id,
            workspace_id,
            contract_id,
            &sample_reversal("Recorded against the wrong month"),
        )
        .await
        .unwrap()
        .unwrap();

        assert_eq!(reversal_allocations.len(), 1);
        assert_eq!(reversal_allocations[0].period_start, period);
        assert_eq!(reversal_allocations[0].amount_minor, -1_450_000);

        let net: i64 = sqlx::query_scalar(
            "SELECT COALESCE(SUM(amount_minor), 0)::BIGINT FROM payment_allocations \
             WHERE contract_id = $1 AND workspace_id = $2 AND period_start = $3",
        )
        .bind(contract_id)
        .bind(workspace_id)
        .bind(period)
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(net, 0);
    }

    /// The main scenario PR 3.3 adds: an ad-hoc payment larger than the
    /// oldest outstanding period spills the remainder into the next one.
    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn create_auto_allocates_an_overpayment_across_two_periods() {
        let pool = test_pool().await;
        let workspace_id = create_workspace(&pool).await;
        let contract_id = create_contract(&pool, workspace_id).await;
        let march = NaiveDate::from_ymd_opt(2027, 3, 1).unwrap();
        let april = NaiveDate::from_ymd_opt(2027, 4, 1).unwrap();
        crate::monthly_obligations::generate_for_period(&pool, contract_id, workspace_id, march)
            .await
            .unwrap();
        crate::monthly_obligations::generate_for_period(&pool, contract_id, workspace_id, april)
            .await
            .unwrap();

        // Rent is 1_450_000/month; pay for March in full plus half of April.
        let (_created, allocations) = create(
            &pool,
            contract_id,
            workspace_id,
            &sample_payment(1_450_000 + 725_000, days_ago(1)),
        )
        .await
        .unwrap();

        assert_eq!(allocations.len(), 2);
        assert_eq!(allocations[0].period_start, march);
        assert_eq!(allocations[0].amount_minor, 1_450_000);
        assert_eq!(allocations[1].period_start, april);
        assert_eq!(allocations[1].amount_minor, 725_000);
    }

    /// A payment for less than the oldest outstanding period's balance
    /// allocates only what it can, leaving the rest outstanding — no
    /// allocation row is created for the next period at all.
    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn create_partially_allocates_a_payment_smaller_than_the_oldest_period() {
        let pool = test_pool().await;
        let workspace_id = create_workspace(&pool).await;
        let contract_id = create_contract(&pool, workspace_id).await;
        let march = NaiveDate::from_ymd_opt(2027, 3, 1).unwrap();
        crate::monthly_obligations::generate_for_period(&pool, contract_id, workspace_id, march)
            .await
            .unwrap();

        let (_created, allocations) = create(
            &pool,
            contract_id,
            workspace_id,
            &sample_payment(500_000, days_ago(1)),
        )
        .await
        .unwrap();

        assert_eq!(allocations.len(), 1);
        assert_eq!(allocations[0].period_start, march);
        assert_eq!(allocations[0].amount_minor, 500_000);
    }

    /// An amount exceeding every generated period's outstanding balance
    /// leaves the remainder unallocated — there's nothing further to put
    /// it toward yet.
    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn create_leaves_an_overpayment_beyond_every_generated_period_unallocated() {
        let pool = test_pool().await;
        let workspace_id = create_workspace(&pool).await;
        let contract_id = create_contract(&pool, workspace_id).await;
        let march = NaiveDate::from_ymd_opt(2027, 3, 1).unwrap();
        crate::monthly_obligations::generate_for_period(&pool, contract_id, workspace_id, march)
            .await
            .unwrap();

        let (created, allocations) = create(
            &pool,
            contract_id,
            workspace_id,
            &sample_payment(1_450_000 + 500_000, days_ago(1)),
        )
        .await
        .unwrap();

        assert_eq!(allocations.len(), 1);
        assert_eq!(allocations[0].period_start, march);
        assert_eq!(allocations[0].amount_minor, 1_450_000);
        let allocated_total: i64 = allocations.iter().map(|a| a.amount_minor).sum();
        assert_eq!(created.amount_minor - allocated_total, 500_000);
    }

    /// A payment recorded before any period has been generated allocates
    /// nothing at all — there's nowhere yet to put it.
    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn create_allocates_nothing_when_no_periods_have_been_generated_yet() {
        let pool = test_pool().await;
        let workspace_id = create_workspace(&pool).await;
        let contract_id = create_contract(&pool, workspace_id).await;

        let (_created, allocations) = create(
            &pool,
            contract_id,
            workspace_id,
            &sample_payment(145_000, days_ago(1)),
        )
        .await
        .unwrap();

        assert!(allocations.is_empty());
    }

    /// Two concurrent ad-hoc payments for the same contract must not both
    /// read the same "outstanding" balance and over-allocate a period —
    /// the `FOR UPDATE` lock `create` now takes serializes them, so the
    /// second sees the first's allocation and spills into the next period
    /// instead of double-allocating the first.
    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn concurrent_ad_hoc_payments_do_not_double_allocate_the_same_period() {
        let pool = test_pool().await;
        let workspace_id = create_workspace(&pool).await;
        let contract_id = create_contract(&pool, workspace_id).await;
        let march = NaiveDate::from_ymd_opt(2027, 3, 1).unwrap();
        let april = NaiveDate::from_ymd_opt(2027, 4, 1).unwrap();
        crate::monthly_obligations::generate_for_period(&pool, contract_id, workspace_id, march)
            .await
            .unwrap();
        crate::monthly_obligations::generate_for_period(&pool, contract_id, workspace_id, april)
            .await
            .unwrap();

        let payment_a = sample_payment(1_450_000, days_ago(1));
        let payment_b = sample_payment(1_450_000, days_ago(1));
        let (first, second) = tokio::join!(
            create(&pool, contract_id, workspace_id, &payment_a),
            create(&pool, contract_id, workspace_id, &payment_b),
        );

        let march_total: i64 = sqlx::query_scalar(
            "SELECT COALESCE(SUM(amount_minor), 0)::BIGINT FROM payment_allocations \
             WHERE contract_id = $1 AND workspace_id = $2 AND period_start = $3",
        )
        .bind(contract_id)
        .bind(workspace_id)
        .bind(march)
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(march_total, 1_450_000, "March must not be double-allocated");

        let april_total: i64 = sqlx::query_scalar(
            "SELECT COALESCE(SUM(amount_minor), 0)::BIGINT FROM payment_allocations \
             WHERE contract_id = $1 AND workspace_id = $2 AND period_start = $3",
        )
        .bind(contract_id)
        .bind(workspace_id)
        .bind(april)
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(
            april_total, 1_450_000,
            "second payment must spill into April"
        );

        assert!(first.is_ok());
        assert!(second.is_ok());
    }
}
