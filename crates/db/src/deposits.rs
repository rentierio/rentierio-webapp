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


#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::test_pool;
    use domain::deposit::{validate_new_deposit_transaction, NewDepositTransaction};

    async fn create_contract(pool: &PgPool) -> (Uuid, Uuid) {
        let workspace_id: Uuid =
            sqlx::query_scalar("INSERT INTO workspaces (name) VALUES ($1) RETURNING id")
                .bind(format!("Deposit test {}", Uuid::new_v4()))
                .fetch_one(pool)
                .await
                .unwrap();
        let property_id: Uuid = sqlx::query_scalar(
            r#"INSERT INTO properties
               (workspace_id, name, street, house_number, city, postal_code, country_code)
               VALUES ($1, 'Test property', 'Test street', '1', 'Prague', '11000', 'CZ')
               RETURNING id"#,
        )
        .bind(workspace_id)
        .fetch_one(pool)
        .await
        .unwrap();
        let unit_id: Uuid = sqlx::query_scalar(
            r#"INSERT INTO units (workspace_id, property_id, name, unit_type)
               VALUES ($1, $2, $3, 'apartment') RETURNING id"#,
        )
        .bind(workspace_id)
        .bind(property_id)
        .bind(format!("Unit {}", Uuid::new_v4()))
        .fetch_one(pool)
        .await
        .unwrap();
        let contract_id: Uuid = sqlx::query_scalar(
            r#"INSERT INTO rental_contracts
               (workspace_id, unit_id, starts_on, monthly_rent_amount_minor,
                currency_code, payment_due_day, required_deposit_amount_minor)
               VALUES ($1, $2, '2026-01-01', 100000, 'CZK', 15, 200000)
               RETURNING id"#,
        )
        .bind(workspace_id)
        .bind(unit_id)
        .fetch_one(pool)
        .await
        .unwrap();
        (workspace_id, contract_id)
    }

    fn movement(
        kind: DepositTransactionKind,
        amount_minor: i64,
        related_transaction_id: Option<Uuid>,
    ) -> ValidatedDepositTransaction {
        validate_new_deposit_transaction(NewDepositTransaction {
            kind,
            amount_minor,
            currency_code: "CZK".into(),
            occurred_on: NaiveDate::from_ymd_opt(2026, 8, 6).unwrap(),
            related_transaction_id,
            note: None,
        })
        .unwrap()
    }

    #[tokio::test]
    #[ignore = "requires migrated PostgreSQL; run via task test:integration"]
    async fn records_all_movements_and_keeps_required_amount_separate() {
        let pool = test_pool().await;
        let (workspace_id, contract_id) = create_contract(&pool).await;

        let receipt = create(
            &pool,
            contract_id,
            workspace_id,
            &movement(DepositTransactionKind::Receipt, 200_000, None),
        )
        .await
        .unwrap();
        create(
            &pool,
            contract_id,
            workspace_id,
            &movement(DepositTransactionKind::Increase, 50_000, None),
        )
        .await
        .unwrap();
        create(
            &pool,
            contract_id,
            workspace_id,
            &movement(DepositTransactionKind::Deduction, -20_000, None),
        )
        .await
        .unwrap();
        create(
            &pool,
            contract_id,
            workspace_id,
            &movement(DepositTransactionKind::PartialReturn, -30_000, None),
        )
        .await
        .unwrap();
        create(
            &pool,
            contract_id,
            workspace_id,
            &movement(
                DepositTransactionKind::Correction,
                10_000,
                Some(receipt.id),
            ),
        )
        .await
        .unwrap();
        let increase = list_for_contract(&pool, contract_id, workspace_id)
            .await
            .unwrap()
            .unwrap()
            .into_iter()
            .find(|row| row.kind == "increase")
            .unwrap();
        create(
            &pool,
            contract_id,
            workspace_id,
            &movement(
                DepositTransactionKind::Reversal,
                -increase.amount_minor,
                Some(increase.id),
            ),
        )
        .await
        .unwrap();
        create(
            &pool,
            contract_id,
            workspace_id,
            &movement(DepositTransactionKind::FinalReturn, -160_000, None),
        )
        .await
        .unwrap();

        let summary = summary_for_contract(&pool, contract_id, workspace_id)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(summary.required_deposit_amount_minor, 200_000);
        assert_eq!(summary.held_amount_minor, 0);
        assert_eq!(
            list_for_contract(&pool, contract_id, workspace_id)
                .await
                .unwrap()
                .unwrap()
                .len(),
            7
        );
    }

    #[tokio::test]
    #[ignore = "requires migrated PostgreSQL; run via task test:integration"]
    async fn rejects_over_return_and_hides_cross_workspace_contracts() {
        let pool = test_pool().await;
        let (workspace_id, contract_id) = create_contract(&pool).await;
        let (other_workspace_id, _) = create_contract(&pool).await;

        create(
            &pool,
            contract_id,
            workspace_id,
            &movement(DepositTransactionKind::Receipt, 100_000, None),
        )
        .await
        .unwrap();
        let result = create(
            &pool,
            contract_id,
            workspace_id,
            &movement(DepositTransactionKind::PartialReturn, -100_001, None),
        )
        .await;
        assert!(matches!(
            result,
            Err(CreateDepositTransactionError::InsufficientHeldAmount)
        ));

        assert!(summary_for_contract(&pool, contract_id, other_workspace_id)
            .await
            .unwrap()
            .is_none());
        assert!(list_for_contract(&pool, contract_id, other_workspace_id)
            .await
            .unwrap()
            .is_none());
    }
}
