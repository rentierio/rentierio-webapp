//! Read-only aggregation for a contract's arrears/account summary (Phase
//! 3, PR 3.5) — see `domain::account_summary`'s own module doc comment for
//! the shape this feeds. Never writes anything: every underlying fact
//! (`monthly_obligations`, `payment_allocations`, `payments`,
//! `adjustments`) is already written by its own existing module.
//!
//! Unlike `db::payment_schedule::list_for_contract` (always "right now"),
//! every query here accepts an explicit `as_of` date and filters out
//! anything that hadn't happened yet as of that date — a payment received
//! after `as_of`, or a reversal recorded after it, must not appear in a
//! historical snapshot, and an adjustment not yet `effective_on` by then
//! must not either.

use chrono::NaiveDate;
use domain::account_summary::PeriodLedgerEntry;
use sqlx::FromRow;
use uuid::Uuid;

use crate::PgPool;

#[derive(Debug, Clone, FromRow)]
struct PeriodLedgerRow {
    period_start: NaiveDate,
    due_on: NaiveDate,
    currency_code: String,
    expected_amount_minor: i64,
    paid_amount_minor: i64,
}

/// Every period this contract has a generated `monthly_obligations` row
/// for, oldest first, with `paid_amount_minor` restricted to allocations
/// from payments *received on or before* `as_of` — the one thing that
/// makes this a genuine historical snapshot rather than
/// `payment_schedule::list_for_contract`'s always-current total. No
/// `period_start` bound: a period not yet due at all is still included
/// (with `paid_amount_minor` possibly nonzero, from a manual prepayment —
/// see `domain::account_summary::compute_account_summary`'s own doc
/// comment on why that matters), so the caller can bucket it into
/// `prepaid` rather than lose it. Generic over `PgExecutor` so [`build`]
/// can run this against a single transaction's snapshot alongside its
/// other two reads.
async fn period_ledger<'e, E: sqlx::PgExecutor<'e>>(
    executor: E,
    contract_id: Uuid,
    workspace_id: Uuid,
    as_of: NaiveDate,
) -> Result<Vec<PeriodLedgerRow>, sqlx::Error> {
    sqlx::query_as::<_, PeriodLedgerRow>(
        "WITH expected AS (
             SELECT period_start, currency_code, SUM(amount_minor)::BIGINT AS expected_amount_minor,
                    MIN(due_on) AS due_on
             FROM monthly_obligations
             WHERE contract_id = $1 AND workspace_id = $2
             GROUP BY period_start, currency_code
         ),
         allocated AS (
             SELECT pa.period_start, SUM(pa.amount_minor)::BIGINT AS paid_amount_minor
             FROM payment_allocations pa
             -- `p.workspace_id = $2` is redundant given the composite FK
             -- `payment_allocations_payment_contract_workspace_fkey`
             -- (payment_id, contract_id, workspace_id) -> payments (id,
             -- contract_id, workspace_id), which already guarantees a
             -- matched payment shares this row's workspace — kept anyway,
             -- explicit rather than implied, per this codebase's own rule
             -- to always constrain the workspace ID in the SQL itself.
             JOIN payments p ON p.id = pa.payment_id AND p.workspace_id = $2
             WHERE pa.contract_id = $1 AND pa.workspace_id = $2 AND p.received_on <= $3
             GROUP BY pa.period_start
         )
         SELECT expected.period_start, expected.currency_code, expected.expected_amount_minor,
                expected.due_on, COALESCE(allocated.paid_amount_minor, 0)::BIGINT AS paid_amount_minor
         FROM expected
         LEFT JOIN allocated ON allocated.period_start = expected.period_start
         ORDER BY expected.period_start",
    )
    .bind(contract_id)
    .bind(workspace_id)
    .bind(as_of)
    .fetch_all(executor)
    .await
}

/// The net signed total of every adjustment already effective by `as_of`
/// — a debit adds, a credit subtracts (`adjustments.effective_on`'s own
/// migration comment: "the date this adjustment counts toward for...
/// 'as of a date' purposes"). Fetches every row via the existing
/// `adjustments::list_for_contract` and sums with
/// `db::adjustments::Adjustment::kind`'s `AdjustmentKind::
/// signed_amount_minor` rather than duplicating that sign rule as a
/// second, hand-written SQL `CASE` expression — a contract's own
/// adjustments are never numerous enough (a handful of one-off debits/
/// credits, not a per-period table) for this to be worth a raw aggregate
/// query instead. Generic over `PgExecutor` for the same reason
/// [`period_ledger`] is.
async fn adjustments_net_minor<'e, E: sqlx::PgExecutor<'e>>(
    executor: E,
    contract_id: Uuid,
    workspace_id: Uuid,
    as_of: NaiveDate,
) -> Result<i64, sqlx::Error> {
    let adjustments =
        crate::adjustments::list_for_contract(executor, contract_id, workspace_id).await?;
    Ok(adjustments
        .into_iter()
        .filter(|adjustment| adjustment.effective_on <= as_of)
        .map(|adjustment| {
            adjustment
                .kind()
                .signed_amount_minor(adjustment.amount_minor)
        })
        .sum())
}

/// The net total of every payment (receipt and reversal alike — see
/// `payments.amount_minor`'s own sign convention) received on or before
/// `as_of`. Generic over `PgExecutor` for the same reason
/// [`period_ledger`] is.
async fn paid_net_minor<'e, E: sqlx::PgExecutor<'e>>(
    executor: E,
    contract_id: Uuid,
    workspace_id: Uuid,
    as_of: NaiveDate,
) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar::<_, i64>(
        "SELECT COALESCE(SUM(amount_minor), 0)::BIGINT
         FROM payments
         WHERE contract_id = $1 AND workspace_id = $2 AND received_on <= $3",
    )
    .bind(contract_id)
    .bind(workspace_id)
    .bind(as_of)
    .fetch_one(executor)
    .await
}

/// One period's row for the caller's own ledger response, carrying the
/// currency alongside the fields `domain::account_summary::
/// PeriodLedgerEntry` needs — kept separate from that type so `domain`
/// stays free of anything resembling a wire/response shape.
#[derive(Debug, Clone)]
pub struct AccountSummaryPeriod {
    pub period_start: NaiveDate,
    pub due_on: NaiveDate,
    pub currency_code: String,
    pub expected_amount_minor: i64,
    pub paid_amount_minor: i64,
}

#[derive(Debug, Clone)]
pub struct AccountSummaryData {
    pub summary: domain::account_summary::AccountSummary,
    pub periods: Vec<AccountSummaryPeriod>,
}

/// Builds a contract's full account summary as of `as_of`: the period
/// ledger, the net adjustment and payment totals, and
/// `domain::account_summary::compute_account_summary`'s own aggregate
/// figures — everything the API layer needs for one response. The three
/// reads run inside one `REPEATABLE READ, READ ONLY` transaction (the
/// same pattern `deposits::ledger_for_contract` already uses for its own
/// multi-read snapshot) rather than three independent pool checkouts —
/// without it, a payment or adjustment committed between two of the
/// reads could make `unallocated`/`expected` momentarily disagree with
/// each other over money that both queries should have seen (or neither
/// should have).
pub async fn build(
    pool: &PgPool,
    contract_id: Uuid,
    workspace_id: Uuid,
    as_of: NaiveDate,
) -> Result<AccountSummaryData, sqlx::Error> {
    let mut tx = pool.begin().await?;
    sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ, READ ONLY")
        .execute(&mut *tx)
        .await?;

    let rows = period_ledger(&mut *tx, contract_id, workspace_id, as_of).await?;
    let adjustments_total =
        adjustments_net_minor(&mut *tx, contract_id, workspace_id, as_of).await?;
    let paid_total = paid_net_minor(&mut *tx, contract_id, workspace_id, as_of).await?;
    tx.commit().await?;

    let entries: Vec<PeriodLedgerEntry> = rows
        .iter()
        .map(|row| PeriodLedgerEntry {
            period_start: row.period_start,
            due_on: row.due_on,
            expected_amount_minor: row.expected_amount_minor,
            paid_amount_minor: row.paid_amount_minor,
        })
        .collect();

    let summary = domain::account_summary::compute_account_summary(
        &entries,
        adjustments_total,
        paid_total,
        as_of,
    );

    let periods = rows
        .into_iter()
        .map(|row| AccountSummaryPeriod {
            period_start: row.period_start,
            due_on: row.due_on,
            currency_code: row.currency_code,
            expected_amount_minor: row.expected_amount_minor,
            paid_amount_minor: row.paid_amount_minor,
        })
        .collect();

    Ok(AccountSummaryData { summary, periods })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::test_pool;
    use chrono::Utc;
    use domain::adjustment::{validate_new_adjustment, AdjustmentKind, NewAdjustment};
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

    fn date(year: i32, month: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(year, month, day).unwrap()
    }

    async fn record_payment(
        pool: &PgPool,
        contract_id: Uuid,
        workspace_id: Uuid,
        amount_minor: i64,
        received_on: NaiveDate,
    ) -> Uuid {
        let payment = validate_new_payment(
            NewPayment {
                amount_minor,
                currency_code: "CZK".to_string(),
                received_on,
                method: PaymentMethod::BankTransfer,
                reference: None,
                note: None,
            },
            Utc::now().date_naive().max(received_on),
        )
        .unwrap();
        let (created, _allocations) =
            crate::payments::create(pool, contract_id, workspace_id, &payment)
                .await
                .unwrap();
        created.id
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn an_untouched_contract_has_an_all_zero_summary() {
        let pool = test_pool().await;
        let workspace_id = create_workspace(&pool).await;
        let contract_id = create_contract(&pool, workspace_id, date(2027, 1, 1)).await;

        let data = build(&pool, contract_id, workspace_id, date(2027, 3, 20))
            .await
            .unwrap();
        assert_eq!(data.summary.expected_amount_minor, 0);
        assert_eq!(data.summary.paid_amount_minor, 0);
        assert!(data.periods.is_empty());
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn a_fully_paid_due_period_reports_no_overdue() {
        let pool = test_pool().await;
        let workspace_id = create_workspace(&pool).await;
        let contract_id = create_contract(&pool, workspace_id, date(2027, 1, 1)).await;
        let period = date(2027, 3, 1);
        crate::monthly_obligations::generate_for_period(&pool, contract_id, workspace_id, period)
            .await
            .unwrap();
        record_payment(
            &pool,
            contract_id,
            workspace_id,
            1_450_000,
            date(2027, 3, 10),
        )
        .await;

        let data = build(&pool, contract_id, workspace_id, date(2027, 3, 20))
            .await
            .unwrap();
        assert_eq!(data.summary.expected_amount_minor, 1_450_000);
        assert_eq!(data.summary.paid_amount_minor, 1_450_000);
        assert_eq!(data.summary.overdue_amount_minor, 0);
        assert_eq!(data.periods.len(), 1);
        assert_eq!(data.periods[0].currency_code, "CZK");
    }

    /// A payment received *after* `as_of` must not count toward a
    /// historical snapshot, even though it already exists in the
    /// database by the time this query runs.
    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn a_payment_received_after_as_of_is_excluded_from_the_snapshot() {
        let pool = test_pool().await;
        let workspace_id = create_workspace(&pool).await;
        let contract_id = create_contract(&pool, workspace_id, date(2027, 1, 1)).await;
        let period = date(2027, 3, 1);
        crate::monthly_obligations::generate_for_period(&pool, contract_id, workspace_id, period)
            .await
            .unwrap();
        record_payment(
            &pool,
            contract_id,
            workspace_id,
            1_450_000,
            date(2027, 3, 18),
        )
        .await;

        let data = build(&pool, contract_id, workspace_id, date(2027, 3, 16))
            .await
            .unwrap();
        assert_eq!(data.summary.paid_amount_minor, 0);
        assert_eq!(data.summary.overdue_amount_minor, 1_450_000);
        assert_eq!(data.periods[0].paid_amount_minor, 0);
    }

    /// A reversal recorded (today) mirrors its receipt's allocations and
    /// drops the period back to unpaid immediately — the reversal's own
    /// `received_on` is "now", so any `as_of` on or after today already
    /// reflects the reversal.
    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn reversing_a_payment_drops_the_period_back_to_overdue() {
        let pool = test_pool().await;
        let workspace_id = create_workspace(&pool).await;
        let contract_id = create_contract(&pool, workspace_id, date(2027, 1, 1)).await;
        let period = date(2027, 3, 1);
        crate::monthly_obligations::generate_for_period(&pool, contract_id, workspace_id, period)
            .await
            .unwrap();
        let today = Utc::now().date_naive();
        let payment_id = record_payment(&pool, contract_id, workspace_id, 1_450_000, today).await;

        let reversal = validate_new_payment_reversal(NewPaymentReversal {
            reason: "Recorded against the wrong contract".to_string(),
        })
        .unwrap();
        crate::payments::reverse(&pool, payment_id, workspace_id, contract_id, &reversal)
            .await
            .unwrap();

        let data = build(&pool, contract_id, workspace_id, today)
            .await
            .unwrap();
        assert_eq!(data.summary.paid_amount_minor, 0);
        assert_eq!(data.summary.unallocated_amount_minor, 0);
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn a_debit_adjustment_already_effective_adds_to_expected() {
        let pool = test_pool().await;
        let workspace_id = create_workspace(&pool).await;
        let contract_id = create_contract(&pool, workspace_id, date(2027, 1, 1)).await;

        let adjustment = validate_new_adjustment(NewAdjustment {
            kind: AdjustmentKind::Debit,
            amount_minor: 5_000,
            currency_code: "CZK".to_string(),
            effective_on: date(2027, 3, 1),
            reason: "Late payment fee".to_string(),
        })
        .unwrap();
        crate::adjustments::create(&pool, contract_id, workspace_id, &adjustment)
            .await
            .unwrap();

        let before = build(&pool, contract_id, workspace_id, date(2027, 2, 28))
            .await
            .unwrap();
        assert_eq!(before.summary.expected_amount_minor, 0);

        let after = build(&pool, contract_id, workspace_id, date(2027, 3, 1))
            .await
            .unwrap();
        assert_eq!(after.summary.expected_amount_minor, 5_000);
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn a_credit_adjustment_reduces_expected() {
        let pool = test_pool().await;
        let workspace_id = create_workspace(&pool).await;
        let contract_id = create_contract(&pool, workspace_id, date(2027, 1, 1)).await;
        let period = date(2027, 3, 1);
        crate::monthly_obligations::generate_for_period(&pool, contract_id, workspace_id, period)
            .await
            .unwrap();

        let adjustment = validate_new_adjustment(NewAdjustment {
            kind: AdjustmentKind::Credit,
            amount_minor: 200_000,
            currency_code: "CZK".to_string(),
            effective_on: date(2027, 3, 1),
            reason: "Goodwill credit".to_string(),
        })
        .unwrap();
        crate::adjustments::create(&pool, contract_id, workspace_id, &adjustment)
            .await
            .unwrap();

        let data = build(&pool, contract_id, workspace_id, date(2027, 3, 20))
            .await
            .unwrap();
        assert_eq!(data.summary.expected_amount_minor, 1_450_000 - 200_000);
    }

    /// An overpayment that spills past every already-generated period
    /// (PR 3.3's own bound) is unallocated, not lost.
    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn an_overpayment_beyond_every_generated_period_is_unallocated() {
        let pool = test_pool().await;
        let workspace_id = create_workspace(&pool).await;
        let contract_id = create_contract(&pool, workspace_id, date(2027, 1, 1)).await;
        let period = date(2027, 3, 1);
        crate::monthly_obligations::generate_for_period(&pool, contract_id, workspace_id, period)
            .await
            .unwrap();
        record_payment(
            &pool,
            contract_id,
            workspace_id,
            2_000_000,
            date(2027, 3, 10),
        )
        .await;

        let data = build(&pool, contract_id, workspace_id, date(2027, 3, 20))
            .await
            .unwrap();
        assert_eq!(data.summary.paid_amount_minor, 2_000_000);
        assert_eq!(data.summary.overdue_amount_minor, 0);
        assert_eq!(data.summary.unallocated_amount_minor, 550_000);
    }

    /// A manual reallocation (PR 3.4) can leave an older period overdue
    /// while a newer one is prepaid — the summary must report both, not
    /// net them against each other.
    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn a_manual_reallocation_is_reflected_as_overdue_and_prepaid_together() {
        let pool = test_pool().await;
        let workspace_id = create_workspace(&pool).await;
        let contract_id = create_contract(&pool, workspace_id, date(2027, 1, 1)).await;
        crate::monthly_obligations::generate_for_period(
            &pool,
            contract_id,
            workspace_id,
            date(2027, 3, 1),
        )
        .await
        .unwrap();
        crate::monthly_obligations::generate_for_period(
            &pool,
            contract_id,
            workspace_id,
            date(2027, 4, 1),
        )
        .await
        .unwrap();
        let payment_id = record_payment(
            &pool,
            contract_id,
            workspace_id,
            1_450_000,
            date(2027, 3, 10),
        )
        .await;

        let reallocation = domain::payment_allocation::validate_new_reallocation(
            domain::payment_allocation::NewReallocation {
                reason: "Tenant clarified this covered April".to_string(),
                allocations: vec![domain::payment_allocation::Allocation {
                    period_start: date(2027, 4, 1),
                    amount_minor: 1_450_000,
                }],
            },
        )
        .unwrap();
        crate::payments::reallocate(&pool, payment_id, workspace_id, contract_id, &reallocation)
            .await
            .unwrap();

        let data = build(&pool, contract_id, workspace_id, date(2027, 3, 20))
            .await
            .unwrap();
        assert_eq!(data.summary.overdue_amount_minor, 1_450_000);
        assert_eq!(data.summary.prepaid_amount_minor, 1_450_000);
        assert_eq!(data.summary.unallocated_amount_minor, 0);
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn is_isolated_by_workspace() {
        let pool = test_pool().await;
        let workspace_a = create_workspace(&pool).await;
        let workspace_b = create_workspace(&pool).await;
        let contract_id = create_contract(&pool, workspace_a, date(2027, 1, 1)).await;
        crate::monthly_obligations::generate_for_period(
            &pool,
            contract_id,
            workspace_a,
            date(2027, 3, 1),
        )
        .await
        .unwrap();

        let data = build(&pool, contract_id, workspace_b, date(2027, 3, 20))
            .await
            .unwrap();
        assert!(data.periods.is_empty());
        assert_eq!(data.summary.expected_amount_minor, 0);
    }
}
