//! Workspace-scoped persistence for the immutable security-deposit ledger.

use chrono::{DateTime, NaiveDate, Utc};
use domain::deposit::{DepositTransactionKind, ValidatedDepositTransaction};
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
    pub reason: Option<String>,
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
    #[error(transparent)]
    Database(#[from] sqlx::Error),
}

async fn lock_contract(
    tx: &mut Transaction<'_, Postgres>,
    contract_id: Uuid,
    workspace_id: Uuid,
) -> Result<Option<(String, String)>, sqlx::Error> {
    sqlx::query_as(
        "SELECT status, currency_code FROM rental_contracts\n         WHERE id = $1 AND workspace_id = $2 FOR UPDATE",
    )
    .bind(contract_id)
    .bind(workspace_id)
    .fetch_optional(&mut **tx)
    .await
}

pub async fn create(
    pool: &PgPool,
    contract_id: Uuid,
    workspace_id: Uuid,
    input: &ValidatedDepositTransaction,
) -> Result<DepositTransactionRecord, CreateDepositTransactionError> {
    let mut tx = pool.begin().await?;
    let Some((status, currency_code)) = lock_contract(&mut tx, contract_id, workspace_id).await?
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
            let target: Option<(String, i64)> = sqlx::query_as(
                "SELECT kind, amount_minor FROM deposit_transactions\n                 WHERE id = $1 AND contract_id = $2 AND workspace_id = $3 FOR UPDATE",
            )
            .bind(target_id)
            .bind(contract_id)
            .bind(workspace_id)
            .fetch_optional(&mut *tx)
            .await?;
            let Some((target_kind, target_amount)) = target else {
                return Err(CreateDepositTransactionError::DepositTransactionNotFound);
            };
            if target_kind == DepositTransactionKind::Reversal.as_str() {
                return Err(CreateDepositTransactionError::InvalidReversal);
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

    let row = sqlx::query_as::<_, DepositTransactionRecord>(
        "INSERT INTO deposit_transactions\n         (workspace_id, contract_id, kind, amount_minor, currency_code, occurred_on, reverses_transaction_id, reason)\n         VALUES ($1, $2, $3, $4, $5, $6, $7, $8)\n         RETURNING id, workspace_id, contract_id, kind, amount_minor, currency_code,\n                   occurred_on, reverses_transaction_id, reason, created_at",
    )
    .bind(workspace_id)
    .bind(contract_id)
    .bind(input.kind.as_str())
    .bind(amount_minor)
    .bind(currency_code)
    .bind(input.occurred_on)
    .bind(input.reverses_transaction_id)
    .bind(&input.reason)
    .fetch_one(&mut *tx)
    .await
    .map_err(|error| {
        if matches!(error.as_database_error().and_then(|db| db.constraint()), Some("deposit_transactions_one_reversal_per_transaction")) {
            CreateDepositTransactionError::AlreadyReversed
        } else {
            CreateDepositTransactionError::Database(error)
        }
    })?;

    tx.commit().await?;
    Ok(row)
}

pub async fn list_for_contract(
    pool: &PgPool,
    contract_id: Uuid,
    workspace_id: Uuid,
) -> Result<Vec<DepositTransactionRecord>, sqlx::Error> {
    sqlx::query_as(
        "SELECT id, workspace_id, contract_id, kind, amount_minor, currency_code,\n                occurred_on, reverses_transaction_id, reason, created_at\n         FROM deposit_transactions\n         WHERE contract_id = $1 AND workspace_id = $2\n         ORDER BY occurred_on ASC, created_at ASC, id ASC",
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
        "SELECT id, workspace_id, contract_id, kind, amount_minor, currency_code,\n                occurred_on, reverses_transaction_id, reason, created_at\n         FROM deposit_transactions\n         WHERE contract_id = $1 AND workspace_id = $2\n         ORDER BY occurred_on ASC, created_at ASC, id ASC",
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
