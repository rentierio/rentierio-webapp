//! Workspace-scoped persistence for the immutable security-deposit ledger.

use chrono::{DateTime, NaiveDate, Utc};
use domain::deposit::{
    DepositTransactionKind, ValidatedDepositClosing, ValidatedDepositTransaction,
};
use domain::rental_contract::MAX_AMOUNT_MINOR;
use sqlx::{FromRow, Postgres, Transaction};
use uuid::Uuid;

use crate::PgPool;

#[derive(Debug, Clone, FromRow)]
pub struct DepositTransactionRecord {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub contract_id: Uuid,
    pub kind: String,
    /// Signed effect on the money actually held.
    pub amount_minor: i64,
    pub currency_code: String,
    pub occurred_on: NaiveDate,
    pub reverses_transaction_id: Option<Uuid>,
    /// Present for movements created together by the guided closing workflow.
    /// The closing ID is a stable future foreign-key target for handover and
    /// settlement documents, which are intentionally outside this milestone.
    pub closing_id: Option<Uuid>,
    pub reason: Option<String>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, FromRow)]
pub struct DepositClosingRecord {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub contract_id: Uuid,
    pub occurred_on: NaiveDate,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, FromRow)]
pub struct DepositSummary {
    pub currency_code: String,
    pub required_deposit_amount_minor: i64,
    pub held_amount_minor: i64,
}

/// The ledger is read from one repeatable-read snapshot so its list and
/// balance can never describe different points in time.
#[derive(Debug, Clone)]
pub struct DepositLedger {
    pub summary: DepositSummary,
    pub transactions: Vec<DepositTransactionRecord>,
}

#[derive(Debug, Clone)]
pub struct DepositClosingResult {
    pub closing: DepositClosingRecord,
    pub held_amount_before_minor: i64,
    pub deducted_amount_minor: i64,
    pub returned_amount_minor: i64,
    pub transactions: Vec<DepositTransactionRecord>,
}

#[derive(Debug, thiserror::Error)]
pub enum CreateDepositTransactionError {
    #[error("rental contract not found")]
    ContractNotFound,
    #[error("cancelled contracts cannot receive deposit movements")]
    ContractCancelled,
    #[error("deposit transaction not found on this contract")]
    DepositTransactionNotFound,
    #[error("a reversal cannot reverse this transaction")]
    InvalidReversal,
    #[error("the transaction was already reversed")]
    AlreadyReversed,
    #[error("a return cannot exceed the currently held deposit")]
    ReturnExceedsHeld,
    #[error("this movement would make the held deposit negative")]
    WouldMakeHeldBalanceNegative,
    #[error("a movement belonging to a deposit closing cannot be reversed")]
    ClosingTransactionImmutable,
    #[error("a closed deposit cannot receive additional movements")]
    DepositClosed,
    #[error(transparent)]
    Database(#[from] sqlx::Error),
}

#[derive(Debug, thiserror::Error)]
pub enum CloseDepositError {
    #[error("rental contract not found")]
    ContractNotFound,
    #[error("cancelled contracts cannot receive deposit movements")]
    ContractCancelled,
    #[error("a deposit can be closed only after the contract ends")]
    ContractNotEnded,
    #[error("there is no positive held deposit to close")]
    NoHeldDeposit,
    #[error("deductions cannot exceed the held deposit")]
    DeductionsExceedHeld,
    #[error("a deposit cannot be closed before existing later movements")]
    ClosingDateBeforeTransaction,
    #[error(transparent)]
    Database(#[from] sqlx::Error),
}

async fn lock_contract(
    tx: &mut Transaction<'_, Postgres>,
    contract_id: Uuid,
    workspace_id: Uuid,
) -> Result<Option<(String, String, Option<NaiveDate>, Option<NaiveDate>)>, sqlx::Error> {
    sqlx::query_as(
        "SELECT status, currency_code, ends_on, terminated_on FROM rental_contracts\n         WHERE id = $1 AND workspace_id = $2 FOR UPDATE",
    )
    .bind(contract_id)
    .bind(workspace_id)
    .fetch_optional(&mut **tx)
    .await
}

async fn held_amount_for_contract(
    tx: &mut Transaction<'_, Postgres>,
    contract_id: Uuid,
    workspace_id: Uuid,
) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT COALESCE(SUM(amount_minor), 0)::BIGINT FROM deposit_transactions\n         WHERE contract_id = $1 AND workspace_id = $2",
    )
    .bind(contract_id)
    .bind(workspace_id)
    .fetch_one(&mut **tx)
    .await
}

async fn has_closing_for_contract(
    tx: &mut Transaction<'_, Postgres>,
    contract_id: Uuid,
    workspace_id: Uuid,
) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM deposit_closings\n         WHERE contract_id = $1 AND workspace_id = $2)",
    )
    .bind(contract_id)
    .bind(workspace_id)
    .fetch_one(&mut **tx)
    .await
}

async fn has_transactions_after(
    tx: &mut Transaction<'_, Postgres>,
    contract_id: Uuid,
    workspace_id: Uuid,
    occurred_on: NaiveDate,
) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM deposit_transactions\n         WHERE contract_id = $1 AND workspace_id = $2 AND occurred_on > $3)",
    )
    .bind(contract_id)
    .bind(workspace_id)
    .bind(occurred_on)
    .fetch_one(&mut **tx)
    .await
}

struct TransactionInsert<'a> {
    workspace_id: Uuid,
    contract_id: Uuid,
    kind: DepositTransactionKind,
    amount_minor: i64,
    currency_code: &'a str,
    occurred_on: NaiveDate,
    reverses_transaction_id: Option<Uuid>,
    closing_id: Option<Uuid>,
    reason: Option<&'a str>,
}

async fn insert_transaction(
    tx: &mut Transaction<'_, Postgres>,
    input: TransactionInsert<'_>,
) -> Result<DepositTransactionRecord, sqlx::Error> {
    sqlx::query_as::<_, DepositTransactionRecord>(
        "INSERT INTO deposit_transactions\n         (workspace_id, contract_id, kind, amount_minor, currency_code, occurred_on, reverses_transaction_id, closing_id, reason)\n         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)\n         RETURNING id, workspace_id, contract_id, kind, amount_minor, currency_code,\n                   occurred_on, reverses_transaction_id, closing_id, reason, created_at",
    )
    .bind(input.workspace_id)
    .bind(input.contract_id)
    .bind(input.kind.as_str())
    .bind(input.amount_minor)
    .bind(input.currency_code)
    .bind(input.occurred_on)
    .bind(input.reverses_transaction_id)
    .bind(input.closing_id)
    .bind(input.reason)
    .fetch_one(&mut **tx)
    .await
}

pub async fn create(
    pool: &PgPool,
    contract_id: Uuid,
    workspace_id: Uuid,
    input: &ValidatedDepositTransaction,
) -> Result<DepositTransactionRecord, CreateDepositTransactionError> {
    let mut tx = pool.begin().await?;
    let Some((status, currency_code, _, _)) =
        lock_contract(&mut tx, contract_id, workspace_id).await?
    else {
        return Err(CreateDepositTransactionError::ContractNotFound);
    };
    if status == "cancelled" {
        return Err(CreateDepositTransactionError::ContractCancelled);
    }
    let amount_minor = match input.kind {
        DepositTransactionKind::Receipt | DepositTransactionKind::Increase => input
            .amount_minor
            .expect("domain validation requires an amount"),
        DepositTransactionKind::PartialReturn
        | DepositTransactionKind::FinalReturn
        | DepositTransactionKind::Deduction => -input
            .amount_minor
            .expect("domain validation requires an amount"),
        DepositTransactionKind::Correction => input
            .amount_minor
            .expect("domain validation requires an amount"),
        DepositTransactionKind::Reversal => {
            let target_id = input
                .reverses_transaction_id
                .expect("domain validation requires a target");
            let target: Option<(String, i64, Option<Uuid>)> = sqlx::query_as(
                "SELECT kind, amount_minor, closing_id FROM deposit_transactions\n                 WHERE id = $1 AND contract_id = $2 AND workspace_id = $3 FOR UPDATE",
            )
            .bind(target_id)
            .bind(contract_id)
            .bind(workspace_id)
            .fetch_optional(&mut *tx)
            .await?;
            let Some((target_kind, target_amount, target_closing_id)) = target else {
                return Err(CreateDepositTransactionError::DepositTransactionNotFound);
            };
            if target_kind == DepositTransactionKind::Reversal.as_str() {
                return Err(CreateDepositTransactionError::InvalidReversal);
            }
            if target_closing_id.is_some() {
                return Err(CreateDepositTransactionError::ClosingTransactionImmutable);
            }
            let already_reversed: bool = sqlx::query_scalar(
                "SELECT EXISTS(SELECT 1 FROM deposit_transactions\n                 WHERE workspace_id = $1 AND contract_id = $2\n                   AND kind = 'reversal' AND reverses_transaction_id = $3)",
            )
            .bind(workspace_id)
            .bind(contract_id)
            .bind(target_id)
            .fetch_one(&mut *tx)
            .await?;
            if already_reversed {
                return Err(CreateDepositTransactionError::AlreadyReversed);
            }
            -target_amount
        }
    };

    // The contract lock serializes this check with `close`. Keep it after
    // reversal-target validation so a reversal of a closing row retains its
    // more specific immutable-closing error.
    if has_closing_for_contract(&mut tx, contract_id, workspace_id).await? {
        return Err(CreateDepositTransactionError::DepositClosed);
    }

    if amount_minor < 0 {
        let held_amount_minor =
            held_amount_for_contract(&mut tx, contract_id, workspace_id).await?;
        if held_amount_minor < -amount_minor {
            return Err(match input.kind {
                DepositTransactionKind::PartialReturn | DepositTransactionKind::FinalReturn => {
                    CreateDepositTransactionError::ReturnExceedsHeld
                }
                _ => CreateDepositTransactionError::WouldMakeHeldBalanceNegative,
            });
        }
    }

    let row = insert_transaction(
        &mut tx,
        TransactionInsert {
            workspace_id,
            contract_id,
            kind: input.kind,
            amount_minor,
            currency_code: &currency_code,
            occurred_on: input.occurred_on,
            reverses_transaction_id: input.reverses_transaction_id,
            closing_id: None,
            reason: input.reason.as_deref(),
        },
    )
    .await
    .map_err(|error| {
        if matches!(
            error.as_database_error().and_then(|db| db.constraint()),
            Some("deposit_transactions_one_reversal_per_transaction")
        ) {
            CreateDepositTransactionError::AlreadyReversed
        } else {
            CreateDepositTransactionError::Database(error)
        }
    })?;

    tx.commit().await?;
    Ok(row)
}

/// Atomically records all deductions and final-return movements needed to
/// settle a positive held balance to zero. A return is split when necessary
/// to stay within the per-movement amount limit. Every generated row carries
/// the same closing ID, preserving their relationship for future document
/// features.
pub async fn close(
    pool: &PgPool,
    contract_id: Uuid,
    workspace_id: Uuid,
    input: &ValidatedDepositClosing,
) -> Result<DepositClosingResult, CloseDepositError> {
    let mut tx = pool.begin().await?;
    let Some((status, currency_code, ends_on, terminated_on)) =
        lock_contract(&mut tx, contract_id, workspace_id).await?
    else {
        return Err(CloseDepositError::ContractNotFound);
    };
    if status == "cancelled" {
        return Err(CloseDepositError::ContractCancelled);
    }
    if has_closing_for_contract(&mut tx, contract_id, workspace_id).await? {
        return Err(CloseDepositError::NoHeldDeposit);
    }
    let effective_end = if status == "terminated" {
        terminated_on
    } else {
        ends_on
    };
    let Some(effective_end) = effective_end else {
        return Err(CloseDepositError::ContractNotEnded);
    };
    let today = Utc::now().date_naive();
    if effective_end >= today || input.occurred_on < effective_end || input.occurred_on > today {
        return Err(CloseDepositError::ContractNotEnded);
    }
    // A historical closing cannot consume money recorded later than its own
    // date. Otherwise the ledger would show a return before its receipt.
    if has_transactions_after(&mut tx, contract_id, workspace_id, input.occurred_on).await? {
        return Err(CloseDepositError::ClosingDateBeforeTransaction);
    }

    let held_amount_before_minor =
        held_amount_for_contract(&mut tx, contract_id, workspace_id).await?;
    if held_amount_before_minor <= 0 {
        return Err(CloseDepositError::NoHeldDeposit);
    }
    let deducted_amount_minor = input
        .deductions
        .iter()
        .try_fold(0_i64, |sum, deduction| {
            sum.checked_add(deduction.amount_minor)
        })
        .expect("domain validation limits every deduction and their count");
    if deducted_amount_minor > held_amount_before_minor {
        return Err(CloseDepositError::DeductionsExceedHeld);
    }

    let closing = sqlx::query_as::<_, DepositClosingRecord>(
        "INSERT INTO deposit_closings (workspace_id, contract_id, occurred_on)\n         VALUES ($1, $2, $3)\n         RETURNING id, workspace_id, contract_id, occurred_on, created_at",
    )
    .bind(workspace_id)
    .bind(contract_id)
    .bind(input.occurred_on)
    .fetch_one(&mut *tx)
    .await?;

    let mut transactions = Vec::with_capacity(input.deductions.len() + 1);
    for deduction in &input.deductions {
        transactions.push(
            insert_transaction(
                &mut tx,
                TransactionInsert {
                    workspace_id,
                    contract_id,
                    kind: DepositTransactionKind::Deduction,
                    amount_minor: -deduction.amount_minor,
                    currency_code: &currency_code,
                    occurred_on: input.occurred_on,
                    reverses_transaction_id: None,
                    closing_id: Some(closing.id),
                    reason: Some(&deduction.reason),
                },
            )
            .await?,
        );
    }
    let returned_amount_minor = held_amount_before_minor - deducted_amount_minor;
    let mut remaining_return_minor = returned_amount_minor;
    while remaining_return_minor > 0 {
        let amount_minor = remaining_return_minor.min(MAX_AMOUNT_MINOR);
        transactions.push(
            insert_transaction(
                &mut tx,
                TransactionInsert {
                    workspace_id,
                    contract_id,
                    kind: DepositTransactionKind::FinalReturn,
                    amount_minor: -amount_minor,
                    currency_code: &currency_code,
                    occurred_on: input.occurred_on,
                    reverses_transaction_id: None,
                    closing_id: Some(closing.id),
                    reason: None,
                },
            )
            .await?,
        );
        remaining_return_minor -= amount_minor;
    }

    tx.commit().await?;
    Ok(DepositClosingResult {
        closing,
        held_amount_before_minor,
        deducted_amount_minor,
        returned_amount_minor,
        transactions,
    })
}

pub async fn list_for_contract(
    pool: &PgPool,
    contract_id: Uuid,
    workspace_id: Uuid,
) -> Result<Vec<DepositTransactionRecord>, sqlx::Error> {
    sqlx::query_as(
        "SELECT id, workspace_id, contract_id, kind, amount_minor, currency_code,\n                occurred_on, reverses_transaction_id, closing_id, reason, created_at\n         FROM deposit_transactions\n         WHERE contract_id = $1 AND workspace_id = $2\n         ORDER BY occurred_on ASC, created_at ASC, id ASC",
    )
    .bind(contract_id)
    .bind(workspace_id)
    .fetch_all(pool)
    .await
}

pub async fn summary_for_contract(
    pool: &PgPool,
    contract_id: Uuid,
    workspace_id: Uuid,
) -> Result<Option<DepositSummary>, sqlx::Error> {
    sqlx::query_as(
        "SELECT rc.currency_code, rc.required_deposit_amount_minor,\n                COALESCE((SELECT SUM(dt.amount_minor) FROM deposit_transactions dt\n                          WHERE dt.contract_id = rc.id AND dt.workspace_id = rc.workspace_id), 0)::BIGINT\n                    AS held_amount_minor\n         FROM rental_contracts rc WHERE rc.id = $1 AND rc.workspace_id = $2",
    )
    .bind(contract_id)
    .bind(workspace_id)
    .fetch_optional(pool)
    .await
}

/// Loads the complete ledger from a single read-only snapshot. Writers lock
/// the parent contract before adding a movement, but a plain pair of SELECTs
/// can still otherwise observe a movement in only one half of the response.
pub async fn ledger_for_contract(
    pool: &PgPool,
    contract_id: Uuid,
    workspace_id: Uuid,
) -> Result<Option<DepositLedger>, sqlx::Error> {
    let mut tx = pool.begin().await?;
    sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ, READ ONLY")
        .execute(&mut *tx)
        .await?;

    let summary = summary_for_contract_in_transaction(&mut tx, contract_id, workspace_id).await?;
    let Some(summary) = summary else {
        tx.commit().await?;
        return Ok(None);
    };
    let transactions = list_for_contract_in_transaction(&mut tx, contract_id, workspace_id).await?;

    tx.commit().await?;
    Ok(Some(DepositLedger {
        summary,
        transactions,
    }))
}

async fn list_for_contract_in_transaction(
    tx: &mut Transaction<'_, Postgres>,
    contract_id: Uuid,
    workspace_id: Uuid,
) -> Result<Vec<DepositTransactionRecord>, sqlx::Error> {
    sqlx::query_as(
        "SELECT id, workspace_id, contract_id, kind, amount_minor, currency_code,\n                occurred_on, reverses_transaction_id, closing_id, reason, created_at\n         FROM deposit_transactions\n         WHERE contract_id = $1 AND workspace_id = $2\n         ORDER BY occurred_on ASC, created_at ASC, id ASC",
    )
    .bind(contract_id)
    .bind(workspace_id)
    .fetch_all(&mut **tx)
    .await
}

async fn summary_for_contract_in_transaction(
    tx: &mut Transaction<'_, Postgres>,
    contract_id: Uuid,
    workspace_id: Uuid,
) -> Result<Option<DepositSummary>, sqlx::Error> {
    sqlx::query_as(
        "SELECT rc.currency_code, rc.required_deposit_amount_minor,\n                COALESCE((SELECT SUM(dt.amount_minor) FROM deposit_transactions dt\n                          WHERE dt.contract_id = rc.id AND dt.workspace_id = rc.workspace_id), 0)::BIGINT\n                    AS held_amount_minor\n         FROM rental_contracts rc WHERE rc.id = $1 AND rc.workspace_id = $2",
    )
    .bind(contract_id)
    .bind(workspace_id)
    .fetch_optional(&mut **tx)
    .await
}
