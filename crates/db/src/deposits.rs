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
    pub amount_minor: i64,
    pub currency_code: String,
    pub occurred_on: NaiveDate,
    pub related_transaction_id: Option<Uuid>,
    pub note: Option<String>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, FromRow)]
pub struct DepositSummary {
    pub currency_code: String,
    pub required_deposit_amount_minor: i64,
    pub held_amount_minor: i64,
}

#[derive(Debug, thiserror::Error)]
pub enum CreateDepositTransactionError {
    #[error("rental contract not found")]
    ContractNotFound,
    #[error("related deposit transaction not found")]
    RelatedTransactionNotFound,
    #[error("transaction currency differs from the contract currency")]
    CurrencyMismatch,
    #[error("reversal must exactly negate the related transaction")]
    InvalidReversal,
    #[error("the related transaction was already reversed")]
    AlreadyReversed,
    #[error("transaction would make the held deposit negative")]
    InsufficientHeldAmount,
    #[error("final return must reduce the held deposit to zero")]
    InvalidFinalReturn,
    #[error(transparent)]
    Database(#[from] sqlx::Error),
}

async fn lock_contract_currency(
    tx: &mut Transaction<'_, Postgres>,
    contract_id: Uuid,
    workspace_id: Uuid,
) -> Result<Option<String>, sqlx::Error> {
    sqlx::query_scalar(
        r#"SELECT currency_code
           FROM rental_contracts
           WHERE id = $1 AND workspace_id = $2
           FOR UPDATE"#,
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
    let contract_currency = lock_contract_currency(&mut tx, contract_id, workspace_id)
        .await?
        .ok_or(CreateDepositTransactionError::ContractNotFound)?;

    if input.currency_code != contract_currency {
        return Err(CreateDepositTransactionError::CurrencyMismatch);
    }

    if let Some(related_id) = input.related_transaction_id {
        let related: Option<(String, i64, String)> = sqlx::query_as(
            r#"SELECT kind, amount_minor, currency_code
               FROM deposit_transactions
               WHERE id = $1 AND contract_id = $2 AND workspace_id = $3"#,
        )
        .bind(related_id)
        .bind(contract_id)
        .bind(workspace_id)
        .fetch_optional(&mut *tx)
        .await?;

        let (related_kind, related_amount, related_currency) =
            related.ok_or(CreateDepositTransactionError::RelatedTransactionNotFound)?;
        if related_currency != input.currency_code {
            return Err(CreateDepositTransactionError::CurrencyMismatch);
        }

        if input.kind == DepositTransactionKind::Reversal {
            if related_kind == DepositTransactionKind::Reversal.as_str()
                || input.amount_minor.checked_add(related_amount) != Some(0)
            {
                return Err(CreateDepositTransactionError::InvalidReversal);
            }
            let already_reversed: bool = sqlx::query_scalar(
                r#"SELECT EXISTS(
                    SELECT 1 FROM deposit_transactions
                    WHERE workspace_id = $1 AND contract_id = $2
                      AND kind = 'reversal' AND related_transaction_id = $3
                )"#,
            )
            .bind(workspace_id)
            .bind(contract_id)
            .bind(related_id)
            .fetch_one(&mut *tx)
            .await?;
            if already_reversed {
                return Err(CreateDepositTransactionError::AlreadyReversed);
            }
        }
    }

    let held_before: i64 = sqlx::query_scalar(
        r#"SELECT COALESCE(SUM(amount_minor), 0)::BIGINT
           FROM deposit_transactions
           WHERE contract_id = $1 AND workspace_id = $2"#,
    )
    .bind(contract_id)
    .bind(workspace_id)
    .fetch_one(&mut *tx)
    .await?;

    let held_after = held_before
        .checked_add(input.amount_minor)
        .ok_or(CreateDepositTransactionError::InsufficientHeldAmount)?;
    if held_after < 0 {
        return Err(CreateDepositTransactionError::InsufficientHeldAmount);
    }
    if input.kind == DepositTransactionKind::FinalReturn && held_after != 0 {
        return Err(CreateDepositTransactionError::InvalidFinalReturn);
    }

    let record = sqlx::query_as::<_, DepositTransactionRecord>(
        r#"INSERT INTO deposit_transactions (
                workspace_id, contract_id, kind, amount_minor, currency_code,
                occurred_on, related_transaction_id, note
            )
            VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
            RETURNING id, workspace_id, contract_id, kind, amount_minor,
                      currency_code, occurred_on, related_transaction_id, note, created_at"#,
    )
    .bind(workspace_id)
    .bind(contract_id)
    .bind(input.kind.as_str())
    .bind(input.amount_minor)
    .bind(&input.currency_code)
    .bind(input.occurred_on)
    .bind(input.related_transaction_id)
    .bind(&input.note)
    .fetch_one(&mut *tx)
    .await
    .map_err(|err| {
        if matches!(
            err.as_database_error().and_then(|e| e.constraint()),
            Some("deposit_transactions_one_reversal_per_transaction")
        ) {
            CreateDepositTransactionError::AlreadyReversed
        } else {
            CreateDepositTransactionError::Database(err)
        }
    })?;

    tx.commit().await?;
    Ok(record)
}

pub async fn list_for_contract(
    pool: &PgPool,
    contract_id: Uuid,
    workspace_id: Uuid,
) -> Result<Option<Vec<DepositTransactionRecord>>, sqlx::Error> {
    let contract_exists: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM rental_contracts WHERE id = $1 AND workspace_id = $2)",
    )
    .bind(contract_id)
    .bind(workspace_id)
    .fetch_one(pool)
    .await?;
    if !contract_exists {
        return Ok(None);
    }

    sqlx::query_as(
        r#"SELECT id, workspace_id, contract_id, kind, amount_minor,
                  currency_code, occurred_on, related_transaction_id, note, created_at
           FROM deposit_transactions
           WHERE contract_id = $1 AND workspace_id = $2
           ORDER BY occurred_on ASC, created_at ASC, id ASC"#,
    )
    .bind(contract_id)
    .bind(workspace_id)
    .fetch_all(pool)
    .await
    .map(Some)
}

pub async fn summary_for_contract(
    pool: &PgPool,
    contract_id: Uuid,
    workspace_id: Uuid,
) -> Result<Option<DepositSummary>, sqlx::Error> {
    sqlx::query_as(
        r#"SELECT currency_code,
                  required_deposit_amount_minor,
                  COALESCE((
                    SELECT SUM(dt.amount_minor)
                    FROM deposit_transactions dt
                    WHERE dt.contract_id = rc.id AND dt.workspace_id = rc.workspace_id
                  ), 0)::BIGINT AS held_amount_minor
           FROM rental_contracts rc
           WHERE rc.id = $1 AND rc.workspace_id = $2"#,
    )
    .bind(contract_id)
    .bind(workspace_id)
    .fetch_optional(pool)
    .await
}
