//! Read-only aggregation of a contract's payment schedule: for each
//! calendar month a `monthly_obligations` row exists for, the total
//! expected amount, the earliest due date among that month's rows, and
//! the net amount already allocated to it via `payment_allocations`
//! (Phase 3, PR 3.3 — see `domain::payment_allocation`). Never writes
//! anything — generation is `monthly_obligations::
//! generate_current_and_next_period`, confirming a period is `payments::
//! confirm_scheduled`, and ad-hoc allocation is `payments::create`.

use chrono::NaiveDate;
use sqlx::FromRow;
use uuid::Uuid;

use crate::PgPool;

#[derive(Debug, Clone, FromRow)]
pub struct ScheduleEntry {
    pub period_start: NaiveDate,
    pub currency_code: String,
    pub expected_amount_minor: i64,
    pub due_on: NaiveDate,
    pub paid_amount_minor: i64,
}

/// Every period this contract has a generated obligation for, oldest
/// first — every `monthly_obligations` row `generate_for_period` has ever
/// written for this contract stays queryable here, none of it is deleted
/// by the passage of time. The only caller today
/// (`api::payment_schedule::list_payment_schedule`) narrows this down to
/// just "this month" and "next month" before returning it, matching
/// `generate_current_and_next_period`'s own generation window and
/// `CLAUDE.md`'s "Payment schedule" section — this function itself makes
/// no such promise, so a future caller wanting a full historical view (an
/// arrears report, out of scope for now) can read every period without a
/// schema change.
pub async fn list_for_contract(
    pool: &PgPool,
    contract_id: Uuid,
    workspace_id: Uuid,
) -> Result<Vec<ScheduleEntry>, sqlx::Error> {
    sqlx::query_as::<_, ScheduleEntry>(
        "WITH expected AS (
             SELECT period_start, currency_code, SUM(amount_minor)::BIGINT AS expected_amount_minor,
                    MIN(due_on) AS due_on
             FROM monthly_obligations
             WHERE contract_id = $1 AND workspace_id = $2
             GROUP BY period_start, currency_code
         ),
         allocated AS (
             SELECT period_start, SUM(amount_minor)::BIGINT AS paid_amount_minor
             FROM payment_allocations
             WHERE contract_id = $1 AND workspace_id = $2
             GROUP BY period_start
         )
         SELECT expected.period_start, expected.currency_code, expected.expected_amount_minor,
                expected.due_on, COALESCE(allocated.paid_amount_minor, 0)::BIGINT AS paid_amount_minor
         FROM expected
         LEFT JOIN allocated ON allocated.period_start = expected.period_start
         ORDER BY expected.period_start",
    )
    .bind(contract_id)
    .bind(workspace_id)
    .fetch_all(pool)
    .await
}

#[derive(Debug, Clone, FromRow)]
pub struct WorkspaceScheduleEntry {
    pub contract_id: Uuid,
    pub period_start: NaiveDate,
    pub currency_code: String,
    pub expected_amount_minor: i64,
    pub due_on: NaiveDate,
    pub paid_amount_minor: i64,
}

/// The same aggregation as [`list_for_contract`], batched across every
/// contract in `contract_ids` at once — one grouped join instead of one
/// query per contract, matching the batching
/// `rental_contracts::list_parties_with_person_for_contracts` already does
/// for the same caller (`api::payment_schedule::list_payment_schedule`),
/// rather than looping `list_for_contract` per contract in the API layer.
/// Callers that only need a single contract's schedule (tests, a future
/// contract-level view) should keep using [`list_for_contract`]; this
/// exists only for the cross-contract "Platby" page listing.
pub async fn list_for_workspace(
    pool: &PgPool,
    workspace_id: Uuid,
    contract_ids: &[Uuid],
) -> Result<Vec<WorkspaceScheduleEntry>, sqlx::Error> {
    if contract_ids.is_empty() {
        return Ok(Vec::new());
    }
    sqlx::query_as::<_, WorkspaceScheduleEntry>(
        "WITH expected AS (
             SELECT contract_id, period_start, currency_code,
                    SUM(amount_minor)::BIGINT AS expected_amount_minor, MIN(due_on) AS due_on
             FROM monthly_obligations
             WHERE workspace_id = $1 AND contract_id = ANY($2)
             GROUP BY contract_id, period_start, currency_code
         ),
         allocated AS (
             SELECT contract_id, period_start, SUM(amount_minor)::BIGINT AS paid_amount_minor
             FROM payment_allocations
             WHERE workspace_id = $1 AND contract_id = ANY($2)
             GROUP BY contract_id, period_start
         )
         SELECT expected.contract_id, expected.period_start, expected.currency_code,
                expected.expected_amount_minor, expected.due_on,
                COALESCE(allocated.paid_amount_minor, 0)::BIGINT AS paid_amount_minor
         FROM expected
         LEFT JOIN allocated
             ON allocated.contract_id = expected.contract_id
             AND allocated.period_start = expected.period_start
         ORDER BY expected.contract_id, expected.period_start",
    )
    .bind(workspace_id)
    .bind(contract_ids)
    .fetch_all(pool)
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::test_pool;
    use chrono::Utc;
    use domain::payment::{validate_new_payment_reversal, NewPaymentReversal};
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

    async fn create_contract(pool: &PgPool, workspace_id: Uuid, starts_on: NaiveDate) -> Uuid {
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

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn lists_nothing_before_any_generation() {
        let pool = test_pool().await;
        let workspace_id = create_workspace(&pool).await;
        let contract_id = create_contract(
            &pool,
            workspace_id,
            NaiveDate::from_ymd_opt(2027, 1, 1).unwrap(),
        )
        .await;

        let listed = list_for_contract(&pool, contract_id, workspace_id)
            .await
            .unwrap();
        assert!(listed.is_empty());
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn reflects_expected_and_paid_totals_after_confirmation() {
        let pool = test_pool().await;
        let workspace_id = create_workspace(&pool).await;
        let contract_id = create_contract(
            &pool,
            workspace_id,
            NaiveDate::from_ymd_opt(2027, 1, 1).unwrap(),
        )
        .await;
        let period = NaiveDate::from_ymd_opt(2027, 3, 1).unwrap();
        crate::monthly_obligations::generate_for_period(&pool, contract_id, workspace_id, period)
            .await
            .unwrap();

        let before = list_for_contract(&pool, contract_id, workspace_id)
            .await
            .unwrap();
        assert_eq!(before.len(), 1);
        assert_eq!(before[0].expected_amount_minor, 1_450_000);
        assert_eq!(before[0].paid_amount_minor, 0);
        assert_eq!(
            before[0].due_on,
            NaiveDate::from_ymd_opt(2027, 3, 15).unwrap()
        );

        crate::payments::confirm_scheduled(
            &pool,
            contract_id,
            workspace_id,
            period,
            Utc::now().date_naive(),
        )
        .await
        .unwrap();

        let after = list_for_contract(&pool, contract_id, workspace_id)
            .await
            .unwrap();
        assert_eq!(after[0].paid_amount_minor, 1_450_000);
    }

    /// PR 3.3's headline change: an ad-hoc payment (not a schedule
    /// confirmation) now also counts toward a period's paid total, once
    /// it's auto-allocated.
    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn an_ad_hoc_payment_also_counts_toward_the_periods_paid_total() {
        use domain::payment::{validate_new_payment, NewPayment, PaymentMethod};

        let pool = test_pool().await;
        let workspace_id = create_workspace(&pool).await;
        let contract_id = create_contract(
            &pool,
            workspace_id,
            NaiveDate::from_ymd_opt(2027, 1, 1).unwrap(),
        )
        .await;
        let period = NaiveDate::from_ymd_opt(2027, 3, 1).unwrap();
        crate::monthly_obligations::generate_for_period(&pool, contract_id, workspace_id, period)
            .await
            .unwrap();

        let payment = validate_new_payment(
            NewPayment {
                amount_minor: 1_450_000,
                currency_code: "CZK".to_string(),
                received_on: Utc::now().date_naive(),
                method: PaymentMethod::Cash,
                reference: None,
                note: None,
            },
            Utc::now().date_naive(),
        )
        .unwrap();
        crate::payments::create(&pool, contract_id, workspace_id, &payment)
            .await
            .unwrap();

        let listed = list_for_contract(&pool, contract_id, workspace_id)
            .await
            .unwrap();
        assert_eq!(listed[0].paid_amount_minor, 1_450_000);
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn list_for_workspace_batches_every_contracts_schedule_in_one_call() {
        let pool = test_pool().await;
        let workspace_id = create_workspace(&pool).await;
        let contract_a = create_contract(
            &pool,
            workspace_id,
            NaiveDate::from_ymd_opt(2027, 1, 1).unwrap(),
        )
        .await;
        let contract_b = create_contract(
            &pool,
            workspace_id,
            NaiveDate::from_ymd_opt(2027, 1, 1).unwrap(),
        )
        .await;
        let period = NaiveDate::from_ymd_opt(2027, 3, 1).unwrap();
        crate::monthly_obligations::generate_for_period(&pool, contract_a, workspace_id, period)
            .await
            .unwrap();
        crate::monthly_obligations::generate_for_period(&pool, contract_b, workspace_id, period)
            .await
            .unwrap();
        crate::payments::confirm_scheduled(
            &pool,
            contract_a,
            workspace_id,
            period,
            Utc::now().date_naive(),
        )
        .await
        .unwrap();

        let listed = list_for_workspace(&pool, workspace_id, &[contract_a, contract_b])
            .await
            .unwrap();
        assert_eq!(listed.len(), 2);

        let entry_a = listed.iter().find(|e| e.contract_id == contract_a).unwrap();
        assert_eq!(entry_a.expected_amount_minor, 1_450_000);
        assert_eq!(entry_a.paid_amount_minor, 1_450_000);

        let entry_b = listed.iter().find(|e| e.contract_id == contract_b).unwrap();
        assert_eq!(entry_b.expected_amount_minor, 1_450_000);
        assert_eq!(entry_b.paid_amount_minor, 0);
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn list_for_workspace_is_isolated_by_workspace() {
        let pool = test_pool().await;
        let workspace_a = create_workspace(&pool).await;
        let workspace_b = create_workspace(&pool).await;
        let contract_id = create_contract(
            &pool,
            workspace_a,
            NaiveDate::from_ymd_opt(2027, 1, 1).unwrap(),
        )
        .await;
        let period = NaiveDate::from_ymd_opt(2027, 3, 1).unwrap();
        crate::monthly_obligations::generate_for_period(&pool, contract_id, workspace_a, period)
            .await
            .unwrap();

        let listed = list_for_workspace(&pool, workspace_b, &[contract_id])
            .await
            .unwrap();
        assert!(listed.is_empty());
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn reversing_a_confirmation_drops_the_period_back_to_unpaid() {
        let pool = test_pool().await;
        let workspace_id = create_workspace(&pool).await;
        let contract_id = create_contract(
            &pool,
            workspace_id,
            NaiveDate::from_ymd_opt(2027, 1, 1).unwrap(),
        )
        .await;
        let period = NaiveDate::from_ymd_opt(2027, 3, 1).unwrap();
        crate::monthly_obligations::generate_for_period(&pool, contract_id, workspace_id, period)
            .await
            .unwrap();
        let (confirmed, _allocation) = crate::payments::confirm_scheduled(
            &pool,
            contract_id,
            workspace_id,
            period,
            Utc::now().date_naive(),
        )
        .await
        .unwrap();

        let reversal = validate_new_payment_reversal(NewPaymentReversal {
            reason: "Recorded against the wrong month".to_string(),
        })
        .unwrap();
        crate::payments::reverse(&pool, confirmed.id, workspace_id, contract_id, &reversal)
            .await
            .unwrap();

        let listed = list_for_contract(&pool, contract_id, workspace_id)
            .await
            .unwrap();
        assert_eq!(listed[0].paid_amount_minor, 0);
    }
}
