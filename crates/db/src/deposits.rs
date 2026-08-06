//! Immutable, workspace-scoped deposit ledger persistence.

use chrono::{DateTime, NaiveDate, Utc};
use domain::deposit::{DepositTransactionKind, ValidatedDepositTransaction};
use sqlx::FromRow;
use uuid::Uuid;

use crate::PgPool;

#[derive(Debug, Clone, FromRow)]
pub struct DepositTransaction {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub contract_id: Uuid,
    pub kind: String,
    pub amount_minor: i64,
    pub balance_effect_minor: i64,
    pub currency_code: String,
    pub occurred_on: NaiveDate,
    pub reason: Option<String>,
    pub reverses_transaction_id: Option<Uuid>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, thiserror::Error)]
pub enum CreateDepositTransactionError {
    #[error("contract not found in workspace")]
    ContractNotFound,
    #[error("reversal target not found in contract")]
    ReversalTargetNotFound,
    #[error("transaction has already been reversed")]
    AlreadyReversed,
    #[error(transparent)]
    Database(#[from] sqlx::Error),
}

const COLUMNS: &str = "id, workspace_id, contract_id, kind, amount_minor, balance_effect_minor, currency_code, occurred_on, reason, reverses_transaction_id, created_at";

pub async fn create(
    pool: &PgPool,
    workspace_id: Uuid,
    input: ValidatedDepositTransaction,
) -> Result<DepositTransaction, CreateDepositTransactionError> {
    let mut tx = pool.begin().await?;
    let contract: Option<(String,)> = sqlx::query_as(
        "SELECT currency_code FROM rental_contracts WHERE id = $1 AND workspace_id = $2 FOR UPDATE",
    )
    .bind(input.contract_id)
    .bind(workspace_id)
    .fetch_optional(&mut *tx)
    .await?;
    let Some((contract_currency,)) = contract else {
        return Err(CreateDepositTransactionError::ContractNotFound);
    };

    let (amount, effect) = if input.kind == DepositTransactionKind::Reversal {
        let target: Option<(i64, i64)> = sqlx::query_as(
            "SELECT amount_minor, balance_effect_minor FROM deposit_transactions WHERE id = $1 AND contract_id = $2 AND workspace_id = $3 AND kind != 'reversal' FOR UPDATE",
        )
        .bind(input.reverses_transaction_id.expect("validated reversal reference"))
        .bind(input.contract_id)
        .bind(workspace_id)
        .fetch_optional(&mut *tx)
        .await?;
        let Some((amount, effect)) = target else {
            return Err(CreateDepositTransactionError::ReversalTargetNotFound);
        };
        (amount, -effect)
    } else {
        let amount = input.amount_minor.expect("validated amount");
        let effect = match input.kind {
            DepositTransactionKind::Receipt | DepositTransactionKind::Increase => amount,
            DepositTransactionKind::PartialReturn
            | DepositTransactionKind::FinalReturn
            | DepositTransactionKind::Deduction => -amount,
            DepositTransactionKind::Correction => amount,
            DepositTransactionKind::Reversal => unreachable!(),
        };
        (amount.abs(), effect)
    };

    let query = format!("INSERT INTO deposit_transactions (workspace_id, contract_id, kind, amount_minor, balance_effect_minor, currency_code, occurred_on, reason, reverses_transaction_id) VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9) RETURNING {COLUMNS}");
    let row = sqlx::query_as(&query)
        .bind(workspace_id)
        .bind(input.contract_id)
        .bind(input.kind.as_str())
        .bind(amount)
        .bind(effect)
        .bind(contract_currency)
        .bind(input.occurred_on)
        .bind(input.reason)
        .bind(input.reverses_transaction_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(|error| {
            if let sqlx::Error::Database(ref db) = error {
                if db.constraint() == Some("deposit_transactions_reversal_target_unique") {
                    return CreateDepositTransactionError::AlreadyReversed;
                }
            }
            CreateDepositTransactionError::Database(error)
        })?;
    tx.commit().await?;
    Ok(row)
}

pub async fn list_for_contract(
    pool: &PgPool,
    workspace_id: Uuid,
    contract_id: Uuid,
) -> Result<Option<Vec<DepositTransaction>>, sqlx::Error> {
    let exists: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM rental_contracts WHERE id=$1 AND workspace_id=$2)",
    )
    .bind(contract_id)
    .bind(workspace_id)
    .fetch_one(pool)
    .await?;
    if !exists {
        return Ok(None);
    }
    let query = format!("SELECT {COLUMNS} FROM deposit_transactions WHERE contract_id=$1 AND workspace_id=$2 ORDER BY occurred_on, created_at, id");
    Ok(Some(
        sqlx::query_as(&query)
            .bind(contract_id)
            .bind(workspace_id)
            .fetch_all(pool)
            .await?,
    ))
}
