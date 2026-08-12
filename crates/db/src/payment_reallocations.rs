//! Persistence for `payment_reallocations`/`payment_reallocation_entries` —
//! the audit trail for a manual payment reallocation (Phase 3, PR 3.4; see
//! `.agents/roadmap.md`). Deliberately separate from `payment_allocations`
//! itself: that table is current-state bookkeeping (rows get silently
//! deleted whenever the obligations they were computed from become
//! invalid, see `db::recurring_charges`/`db::rental_contracts`), never an
//! append-only history. This module is that history — one immutable row
//! per reallocation action, with a before/after snapshot of exactly what
//! changed. See `db::payments::reallocate` for the transaction that writes
//! both this and the live `payment_allocations` rows together.

use chrono::{DateTime, NaiveDate, Utc};
use domain::payment_allocation::Allocation;
use sqlx::FromRow;
use uuid::Uuid;

use crate::PgPool;

#[derive(Debug, Clone, PartialEq, Eq, FromRow)]
pub struct PaymentReallocation {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub contract_id: Uuid,
    pub payment_id: Uuid,
    pub reason: String,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, FromRow)]
pub struct PaymentReallocationEntry {
    pub reallocation_id: Uuid,
    pub period_start: NaiveDate,
    pub amount_minor: i64,
}

const REALLOCATION_COLUMNS: &str = "id, workspace_id, contract_id, payment_id, reason, created_at";

/// Records one reallocation event and its full before/after snapshot,
/// inside the same transaction `db::payments::reallocate` already holds
/// the payment and contract rows locked in — a concrete `&mut PgConnection`
/// rather than a generic `PgExecutor`, since this issues several sequential
/// statements over the same connection rather than the single query most
/// of this crate's generic helpers run.
pub async fn create(
    conn: &mut sqlx::PgConnection,
    workspace_id: Uuid,
    contract_id: Uuid,
    payment_id: Uuid,
    reason: &str,
    before: &[Allocation],
    after: &[Allocation],
) -> Result<(PaymentReallocation, Vec<PaymentReallocationEntry>), sqlx::Error> {
    let reallocation = sqlx::query_as::<_, PaymentReallocation>(&format!(
        "INSERT INTO payment_reallocations (workspace_id, contract_id, payment_id, reason)
         VALUES ($1, $2, $3, $4)
         RETURNING {REALLOCATION_COLUMNS}"
    ))
    .bind(workspace_id)
    .bind(contract_id)
    .bind(payment_id)
    .bind(reason)
    .fetch_one(&mut *conn)
    .await?;

    let mut entries = Vec::with_capacity(before.len() + after.len());
    for (side, side_entries) in [("before", before), ("after", after)] {
        for entry in side_entries {
            let row = sqlx::query_as::<_, PaymentReallocationEntry>(
                "INSERT INTO payment_reallocation_entries (reallocation_id, side, period_start, amount_minor)
                 VALUES ($1, $2, $3, $4)
                 RETURNING reallocation_id, period_start, amount_minor",
            )
            .bind(reallocation.id)
            .bind(side)
            .bind(entry.period_start)
            .bind(entry.amount_minor)
            .fetch_one(&mut *conn)
            .await?;
            entries.push(row);
        }
    }

    Ok((reallocation, entries))
}

/// Every reallocation event recorded for a single payment, newest first —
/// backs the "Historie přealokací" panel on the contract's payment ledger.
/// Scoped by `contract_id` as well as `workspace_id`, matching every other
/// payment lookup in this crate (`payments::reverse`/`reallocate` both
/// resolve their target the same way) — a payment id from a *different*
/// contract in the same workspace must 404, not leak that other
/// contract's history.
pub async fn list_for_payment(
    pool: &PgPool,
    payment_id: Uuid,
    contract_id: Uuid,
    workspace_id: Uuid,
) -> Result<Vec<PaymentReallocation>, sqlx::Error> {
    sqlx::query_as::<_, PaymentReallocation>(&format!(
        "SELECT {REALLOCATION_COLUMNS} FROM payment_reallocations
         WHERE payment_id = $1 AND contract_id = $2 AND workspace_id = $3
         ORDER BY created_at DESC, id DESC"
    ))
    .bind(payment_id)
    .bind(contract_id)
    .bind(workspace_id)
    .fetch_all(pool)
    .await
}

/// Every before/after entry for a batch of reallocation events, in one
/// query — the same N+1-avoidance shape `payment_allocations::
/// list_for_contract` already uses for a whole contract's payments. The
/// caller groups rows back onto their own `reallocation_id`. Joins back to
/// the parent `payment_reallocations` row to apply `workspace_id` — the
/// entries table itself carries no `workspace_id` of its own (see the
/// migration's own comment for why), so without this join the function
/// would trust `reallocation_ids` blindly; every caller today already
/// sources those ids from a workspace-scoped `list_for_payment` query, but
/// this keeps the function safe to call with an unscoped id list too.
pub async fn list_entries_for_reallocations(
    pool: &PgPool,
    reallocation_ids: &[Uuid],
    workspace_id: Uuid,
) -> Result<Vec<(String, PaymentReallocationEntry)>, sqlx::Error> {
    if reallocation_ids.is_empty() {
        return Ok(Vec::new());
    }

    #[derive(FromRow)]
    struct Row {
        reallocation_id: Uuid,
        side: String,
        period_start: NaiveDate,
        amount_minor: i64,
    }

    let rows = sqlx::query_as::<_, Row>(
        "SELECT e.reallocation_id, e.side, e.period_start, e.amount_minor
         FROM payment_reallocation_entries e
         JOIN payment_reallocations r ON r.id = e.reallocation_id
         WHERE e.reallocation_id = ANY($1) AND r.workspace_id = $2
         ORDER BY e.reallocation_id, e.side, e.period_start",
    )
    .bind(reallocation_ids)
    .bind(workspace_id)
    .fetch_all(pool)
    .await?;

    Ok(rows
        .into_iter()
        .map(|row| {
            (
                row.side,
                PaymentReallocationEntry {
                    reallocation_id: row.reallocation_id,
                    period_start: row.period_start,
                    amount_minor: row.amount_minor,
                },
            )
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::test_pool;
    use domain::payment::{validate_new_payment, NewPayment, PaymentMethod};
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
            starts_on: NaiveDate::from_ymd_opt(2027, 1, 1).unwrap(),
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

    fn days_ago(days: i64) -> NaiveDate {
        Utc::now().date_naive() - chrono::Duration::days(days)
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn list_for_payment_is_isolated_by_workspace() {
        let pool = test_pool().await;
        let workspace_a = create_workspace(&pool).await;
        let workspace_b = create_workspace(&pool).await;
        let contract_id = create_contract(&pool, workspace_a).await;
        let march = NaiveDate::from_ymd_opt(2027, 3, 1).unwrap();
        let april = NaiveDate::from_ymd_opt(2027, 4, 1).unwrap();
        crate::monthly_obligations::generate_for_period(&pool, contract_id, workspace_a, march)
            .await
            .unwrap();
        crate::monthly_obligations::generate_for_period(&pool, contract_id, workspace_a, april)
            .await
            .unwrap();

        let payment = validate_new_payment(
            NewPayment {
                amount_minor: 1_450_000,
                currency_code: "CZK".to_string(),
                received_on: days_ago(1),
                method: PaymentMethod::BankTransfer,
                reference: None,
                note: None,
            },
            Utc::now().date_naive(),
        )
        .unwrap();
        let (created, _allocations) =
            crate::payments::create(&pool, contract_id, workspace_a, &payment)
                .await
                .unwrap();

        let reallocation = domain::payment_allocation::validate_new_reallocation(
            domain::payment_allocation::NewReallocation {
                reason: "Moved to April".to_string(),
                allocations: vec![Allocation {
                    period_start: april,
                    amount_minor: 1_450_000,
                }],
            },
        )
        .unwrap();
        crate::payments::reallocate(&pool, created.id, workspace_a, contract_id, &reallocation)
            .await
            .unwrap();

        let from_own_workspace = list_for_payment(&pool, created.id, contract_id, workspace_a)
            .await
            .unwrap();
        assert_eq!(from_own_workspace.len(), 1);

        let from_other_workspace = list_for_payment(&pool, created.id, contract_id, workspace_b)
            .await
            .unwrap();
        assert!(from_other_workspace.is_empty());
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn list_for_payment_returns_nothing_for_a_payment_from_a_different_contract() {
        let pool = test_pool().await;
        let workspace_id = create_workspace(&pool).await;
        let contract_a = create_contract(&pool, workspace_id).await;
        let contract_b = create_contract(&pool, workspace_id).await;
        let march = NaiveDate::from_ymd_opt(2027, 3, 1).unwrap();
        let april = NaiveDate::from_ymd_opt(2027, 4, 1).unwrap();
        crate::monthly_obligations::generate_for_period(&pool, contract_a, workspace_id, march)
            .await
            .unwrap();
        crate::monthly_obligations::generate_for_period(&pool, contract_a, workspace_id, april)
            .await
            .unwrap();

        let payment = validate_new_payment(
            NewPayment {
                amount_minor: 1_450_000,
                currency_code: "CZK".to_string(),
                received_on: days_ago(1),
                method: PaymentMethod::BankTransfer,
                reference: None,
                note: None,
            },
            Utc::now().date_naive(),
        )
        .unwrap();
        let (created, _allocations) =
            crate::payments::create(&pool, contract_a, workspace_id, &payment)
                .await
                .unwrap();

        let reallocation = domain::payment_allocation::validate_new_reallocation(
            domain::payment_allocation::NewReallocation {
                reason: "Moved to April".to_string(),
                allocations: vec![Allocation {
                    period_start: april,
                    amount_minor: 1_450_000,
                }],
            },
        )
        .unwrap();
        crate::payments::reallocate(&pool, created.id, workspace_id, contract_a, &reallocation)
            .await
            .unwrap();

        // The payment genuinely belongs to contract_a; asking for it under
        // contract_b (same workspace) must find nothing, the same
        // isolation `payments::reverse`/`reallocate` already enforce on
        // their own payment lookup.
        let from_wrong_contract = list_for_payment(&pool, created.id, contract_b, workspace_id)
            .await
            .unwrap();
        assert!(from_wrong_contract.is_empty());
    }
}
