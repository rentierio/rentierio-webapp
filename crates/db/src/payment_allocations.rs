//! Persistence for `payment_allocations` — the many-to-many link between
//! a payment and the calendar-month period(s) its amount covers. Replaces
//! the single-column `payments.covers_period_start` (Phase 3, PR 3.2.5)
//! now that a payment's amount can be split across more than one period —
//! see `domain::payment_allocation`'s module doc comment for the
//! oldest-due-first algorithm this table backs, and `db::payments` for
//! where rows actually get written (`create`, `confirm_scheduled`,
//! `reverse`).

use chrono::{DateTime, NaiveDate, Utc};
use domain::payment_allocation::PeriodBalance;
use sqlx::FromRow;
use uuid::Uuid;

use crate::PgPool;

#[derive(Debug, Clone, PartialEq, Eq, FromRow)]
pub struct PaymentAllocation {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub contract_id: Uuid,
    pub payment_id: Uuid,
    pub period_start: NaiveDate,
    pub amount_minor: i64,
    pub created_at: DateTime<Utc>,
}

const ALLOCATION_COLUMNS: &str =
    "id, workspace_id, contract_id, payment_id, period_start, amount_minor, created_at";

/// Inserts one allocation row. `amount_minor` carries the same sign as the
/// contribution it represents — positive for a receipt's allocation,
/// negative for a reversal's (see `db::payments::reverse`). Generic over
/// `PgExecutor` so every caller in `db::payments` can run this inside the
/// same transaction as the payment row it belongs to, against the
/// contract row that transaction already locked.
pub async fn insert<'e, E: sqlx::PgExecutor<'e>>(
    executor: E,
    workspace_id: Uuid,
    contract_id: Uuid,
    payment_id: Uuid,
    period_start: NaiveDate,
    amount_minor: i64,
) -> Result<PaymentAllocation, sqlx::Error> {
    sqlx::query_as::<_, PaymentAllocation>(&format!(
        "INSERT INTO payment_allocations (workspace_id, contract_id, payment_id, period_start, amount_minor)
         VALUES ($1, $2, $3, $4, $5)
         RETURNING {ALLOCATION_COLUMNS}"
    ))
    .bind(workspace_id)
    .bind(contract_id)
    .bind(payment_id)
    .bind(period_start)
    .bind(amount_minor)
    .fetch_one(executor)
    .await
}

/// Every allocation row for a single payment — used both by `db::payments
/// ::reverse` (to mirror each one onto the reversal row) and by the API
/// layer to hydrate a single `PaymentResponse.allocations`.
pub async fn list_for_payment<'e, E: sqlx::PgExecutor<'e>>(
    executor: E,
    payment_id: Uuid,
    workspace_id: Uuid,
) -> Result<Vec<PaymentAllocation>, sqlx::Error> {
    sqlx::query_as::<_, PaymentAllocation>(&format!(
        "SELECT {ALLOCATION_COLUMNS} FROM payment_allocations
         WHERE payment_id = $1 AND workspace_id = $2
         ORDER BY period_start, created_at"
    ))
    .bind(payment_id)
    .bind(workspace_id)
    .fetch_all(executor)
    .await
}

/// Every allocation row for every payment on a contract, in one query —
/// used by `api::payments::list_payments` to hydrate every listed
/// payment's `allocations` without an N+1 query per row.
pub async fn list_for_contract(
    pool: &PgPool,
    contract_id: Uuid,
    workspace_id: Uuid,
) -> Result<Vec<PaymentAllocation>, sqlx::Error> {
    sqlx::query_as::<_, PaymentAllocation>(&format!(
        "SELECT {ALLOCATION_COLUMNS} FROM payment_allocations
         WHERE contract_id = $1 AND workspace_id = $2
         ORDER BY period_start, created_at"
    ))
    .bind(contract_id)
    .bind(workspace_id)
    .fetch_all(pool)
    .await
}

/// Every period this contract has a generated `monthly_obligations` row
/// for, with its expected total and whatever's already been allocated to
/// it so far, ordered oldest-`due_on`-first — exactly the shape
/// `domain::payment_allocation::allocate_oldest_due_first` needs to decide
/// where an ad-hoc payment's amount goes. Generic over `PgExecutor` so
/// `db::payments::create` can call this inside its own transaction,
/// against the contract row it already locked `FOR UPDATE`, not a stale
/// read from before that lock was acquired.
pub async fn outstanding_periods_for_contract<'e, E: sqlx::PgExecutor<'e>>(
    executor: E,
    contract_id: Uuid,
    workspace_id: Uuid,
) -> Result<Vec<PeriodBalance>, sqlx::Error> {
    #[derive(FromRow)]
    struct Row {
        period_start: NaiveDate,
        expected_amount_minor: i64,
        already_allocated_amount_minor: i64,
    }

    let rows = sqlx::query_as::<_, Row>(
        "WITH expected AS (
             SELECT period_start, SUM(amount_minor)::BIGINT AS expected_amount_minor,
                    MIN(due_on) AS due_on
             FROM monthly_obligations
             WHERE contract_id = $1 AND workspace_id = $2
             GROUP BY period_start
         ),
         allocated AS (
             SELECT period_start, SUM(amount_minor)::BIGINT AS allocated_amount_minor
             FROM payment_allocations
             WHERE contract_id = $1 AND workspace_id = $2
             GROUP BY period_start
         )
         SELECT expected.period_start, expected.expected_amount_minor,
                COALESCE(allocated.allocated_amount_minor, 0)::BIGINT AS already_allocated_amount_minor
         FROM expected
         LEFT JOIN allocated ON allocated.period_start = expected.period_start
         ORDER BY expected.due_on, expected.period_start",
    )
    .bind(contract_id)
    .bind(workspace_id)
    .fetch_all(executor)
    .await?;

    Ok(rows
        .into_iter()
        .map(|row| PeriodBalance {
            period_start: row.period_start,
            expected_amount_minor: row.expected_amount_minor,
            already_allocated_amount_minor: row.already_allocated_amount_minor,
        })
        .collect())
}

/// The candidate periods a reallocation dialog actually needs to offer —
/// deliberately a *bounded* subset of [`outstanding_periods_for_contract`],
/// not a reuse of it. That function must return every period the contract
/// has ever generated `monthly_obligations` for, unfiltered by paid
/// status, because `create`'s automatic algorithm and `reallocate`'s own
/// "is this a real period" validation both need to see one a landlord
/// might legitimately target even if it's long since fully settled. A
/// reallocation *listing* endpoint has no such requirement, and a
/// long-lived contract accumulates one fully-paid `monthly_obligations`
/// row per month forever (nothing ever prunes old ones) — exposing that
/// whole unbounded history as one form field per month would make the
/// dialog grow forever. This keeps only a period that's still genuinely
/// outstanding across every payment (`allocated < expected`), plus —
/// when `payment_id` is given — any period that specific payment
/// currently has a live allocation in, even if other payments have
/// already fully covered it, so the dialog never hides where its own
/// target payment's money currently sits. `payment_id: None` (a bare
/// contract-wide listing, not yet scoped to one payment) simply omits
/// that second half.
pub async fn relevant_periods_for_reallocation(
    pool: &PgPool,
    contract_id: Uuid,
    workspace_id: Uuid,
    payment_id: Option<Uuid>,
) -> Result<Vec<PeriodBalance>, sqlx::Error> {
    #[derive(FromRow)]
    struct Row {
        period_start: NaiveDate,
        expected_amount_minor: i64,
        already_allocated_amount_minor: i64,
    }

    let rows = sqlx::query_as::<_, Row>(
        "WITH expected AS (
             SELECT period_start, SUM(amount_minor)::BIGINT AS expected_amount_minor,
                    MIN(due_on) AS due_on
             FROM monthly_obligations
             WHERE contract_id = $1 AND workspace_id = $2
             GROUP BY period_start
         ),
         allocated AS (
             SELECT period_start, SUM(amount_minor)::BIGINT AS allocated_amount_minor
             FROM payment_allocations
             WHERE contract_id = $1 AND workspace_id = $2
             GROUP BY period_start
         ),
         own AS (
             SELECT DISTINCT period_start
             FROM payment_allocations
             WHERE contract_id = $1 AND workspace_id = $2 AND payment_id = $3
         )
         SELECT expected.period_start, expected.expected_amount_minor,
                COALESCE(allocated.allocated_amount_minor, 0)::BIGINT AS already_allocated_amount_minor
         FROM expected
         LEFT JOIN allocated ON allocated.period_start = expected.period_start
         WHERE COALESCE(allocated.allocated_amount_minor, 0) < expected.expected_amount_minor
            OR EXISTS (SELECT 1 FROM own WHERE own.period_start = expected.period_start)
         ORDER BY expected.due_on, expected.period_start",
    )
    .bind(contract_id)
    .bind(workspace_id)
    .bind(payment_id)
    .fetch_all(pool)
    .await?;

    Ok(rows
        .into_iter()
        .map(|row| PeriodBalance {
            period_start: row.period_start,
            expected_amount_minor: row.expected_amount_minor,
            already_allocated_amount_minor: row.already_allocated_amount_minor,
        })
        .collect())
}

/// Deletes every allocation row for `contract_id` from `from_date`'s own
/// calendar month onward — called wherever a `monthly_obligations` row is
/// invalidated for the same reason (a recurring charge's create/
/// supersede/end/edit/delete, or contract termination — see each of
/// those functions' own doc comments in `recurring_charges`/
/// `rental_contracts`), using the exact same `date_trunc('month', ...)`
/// boundary those callers already pass to their own `monthly_obligations`
/// delete. Without this, a payment that already allocated against a
/// period whose expected total just changed would stay silently
/// over-counted (if the total shrank, e.g. a terminated contract's
/// prorated final month) with no way to reallocate the excess until a
/// future PR builds manual reallocation (`.agents/roadmap.md`'s PR 3.4) —
/// deleting the stale allocation instead makes that excess visible again
/// as the payment's own unallocated remainder (`amountMinor` minus the
/// sum of what's left), never lost, just no longer misattributed to a
/// period that no longer owes it. Generic over `PgExecutor` so every
/// caller can run this inside the same transaction as its own
/// `monthly_obligations` delete.
pub async fn delete_from_period_onward<'e, E: sqlx::PgExecutor<'e>>(
    executor: E,
    contract_id: Uuid,
    workspace_id: Uuid,
    from_date: NaiveDate,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "DELETE FROM payment_allocations
         WHERE contract_id = $1 AND workspace_id = $2
           AND period_start >= date_trunc('month', $3::date)::date",
    )
    .bind(contract_id)
    .bind(workspace_id)
    .bind(from_date)
    .execute(executor)
    .await?;
    Ok(())
}

/// Deletes every allocation row for `contract_id`, regardless of period —
/// used only by `rental_contracts::cancel`, which clears every
/// `monthly_obligations` row for the contract unconditionally (a
/// cancelled tenancy never started, so it can never have owed anything
/// against any period). `cancel` already requires the contract's net
/// received payments to be zero before reaching this point, so any
/// allocation rows still present here already sum to zero per period —
/// this only removes now-pointless bookkeeping, not live balances.
pub async fn delete_all_for_contract<'e, E: sqlx::PgExecutor<'e>>(
    executor: E,
    contract_id: Uuid,
    workspace_id: Uuid,
) -> Result<(), sqlx::Error> {
    sqlx::query("DELETE FROM payment_allocations WHERE contract_id = $1 AND workspace_id = $2")
        .bind(contract_id)
        .bind(workspace_id)
        .execute(executor)
        .await?;
    Ok(())
}

/// Deletes every allocation row for a single payment — used by
/// `db::payments::reallocate` to clear a receipt's current distribution
/// before writing its landlord-chosen replacement. Constrained by
/// `workspace_id` (and, since a payment belongs to exactly one contract,
/// implicitly by `contract_id` too) even though `reallocate` has already
/// resolved `payment_id` against both — this crate's every other write to
/// this table goes through a workspace-scoped helper rather than a bare
/// `WHERE id = $1`, and this one shouldn't be the exception.
pub async fn delete_for_payment<'e, E: sqlx::PgExecutor<'e>>(
    executor: E,
    payment_id: Uuid,
    workspace_id: Uuid,
) -> Result<(), sqlx::Error> {
    sqlx::query("DELETE FROM payment_allocations WHERE payment_id = $1 AND workspace_id = $2")
        .bind(payment_id)
        .bind(workspace_id)
        .execute(executor)
        .await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::test_pool;
    use domain::payment::{validate_new_payment, NewPayment, PaymentMethod, ValidatedPayment};
    use domain::person::{validate_new_person, NewPerson};
    use domain::property::{validate_new_property, NewProperty};
    use domain::rental_contract::{validate_new_rental_contract, NewRentalContract};
    use domain::unit::{validate_new_unit, NewUnit};

    fn sample_payment(amount_minor: i64, received_on: NaiveDate) -> ValidatedPayment {
        validate_new_payment(
            NewPayment {
                amount_minor,
                currency_code: "CZK".to_string(),
                received_on,
                method: PaymentMethod::BankTransfer,
                reference: None,
                note: None,
            },
            Utc::now().date_naive(),
        )
        .unwrap()
    }

    /// A `received_on` a payment test can safely use: `received_on` must
    /// never be in the future relative to the *real* clock
    /// (`domain::payment::validate_new_payment`), the same helper
    /// `db::payments`' own tests use.
    fn days_ago(days: i64) -> NaiveDate {
        Utc::now().date_naive() - chrono::Duration::days(days)
    }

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

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn outstanding_periods_reflects_expected_and_already_allocated_totals() {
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

        // `insert`/`list_for_payment` are exercised via db::payments'
        // own tests (create/confirm_scheduled/reverse), which have a real
        // payment row to satisfy the foreign key; this test only covers
        // outstanding_periods_for_contract's query shape against
        // monthly_obligations, with nothing allocated yet.
        let periods = outstanding_periods_for_contract(&pool, contract_id, workspace_id)
            .await
            .unwrap();
        assert_eq!(periods.len(), 2);
        assert_eq!(periods[0].period_start, march);
        assert_eq!(periods[0].expected_amount_minor, 1_450_000);
        assert_eq!(periods[0].already_allocated_amount_minor, 0);
        assert_eq!(periods[1].period_start, april);
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn outstanding_periods_is_isolated_by_workspace() {
        let pool = test_pool().await;
        let workspace_a = create_workspace(&pool).await;
        let workspace_b = create_workspace(&pool).await;
        let contract_id = create_contract(&pool, workspace_a).await;
        let period = NaiveDate::from_ymd_opt(2027, 3, 1).unwrap();
        crate::monthly_obligations::generate_for_period(&pool, contract_id, workspace_a, period)
            .await
            .unwrap();

        let periods = outstanding_periods_for_contract(&pool, contract_id, workspace_b)
            .await
            .unwrap();
        assert!(periods.is_empty());
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn list_for_payment_is_isolated_by_workspace() {
        let pool = test_pool().await;
        let workspace_a = create_workspace(&pool).await;
        let workspace_b = create_workspace(&pool).await;
        let contract_id = create_contract(&pool, workspace_a).await;
        let march = NaiveDate::from_ymd_opt(2027, 3, 1).unwrap();
        crate::monthly_obligations::generate_for_period(&pool, contract_id, workspace_a, march)
            .await
            .unwrap();

        let payment = sample_payment(1_450_000, days_ago(30));
        let (created, allocations) =
            crate::payments::create(&pool, contract_id, workspace_a, &payment)
                .await
                .unwrap();
        assert_eq!(allocations.len(), 1);

        let from_own_workspace = list_for_payment(&pool, created.id, workspace_a)
            .await
            .unwrap();
        assert_eq!(from_own_workspace.len(), 1);
        assert_eq!(from_own_workspace[0].period_start, march);

        let from_other_workspace = list_for_payment(&pool, created.id, workspace_b)
            .await
            .unwrap();
        assert!(from_other_workspace.is_empty());
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn list_for_contract_is_isolated_by_workspace() {
        let pool = test_pool().await;
        let workspace_a = create_workspace(&pool).await;
        let workspace_b = create_workspace(&pool).await;
        let contract_id = create_contract(&pool, workspace_a).await;
        let march = NaiveDate::from_ymd_opt(2027, 3, 1).unwrap();
        crate::monthly_obligations::generate_for_period(&pool, contract_id, workspace_a, march)
            .await
            .unwrap();

        let payment = sample_payment(1_450_000, days_ago(30));
        let (_created, allocations) =
            crate::payments::create(&pool, contract_id, workspace_a, &payment)
                .await
                .unwrap();
        assert_eq!(allocations.len(), 1);

        let from_own_workspace = list_for_contract(&pool, contract_id, workspace_a)
            .await
            .unwrap();
        assert_eq!(from_own_workspace.len(), 1);

        let from_other_workspace = list_for_contract(&pool, contract_id, workspace_b)
            .await
            .unwrap();
        assert!(from_other_workspace.is_empty());
    }

    /// The core reason this function exists rather than reusing
    /// `outstanding_periods_for_contract` directly: a period one payment
    /// has already fully covered (so it's no longer "outstanding" for
    /// anyone) must still appear when the caller passes *that* payment's
    /// own id — otherwise a reallocation dialog would silently hide where
    /// its own target payment's money currently sits.
    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn relevant_periods_includes_a_fully_covered_period_only_for_its_own_payment() {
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

        // March is fully covered by this payment; April is untouched by
        // anyone (still outstanding).
        let payment = sample_payment(1_450_000, days_ago(1));
        let (created, allocations) =
            crate::payments::create(&pool, contract_id, workspace_id, &payment)
                .await
                .unwrap();
        assert_eq!(allocations[0].period_start, march);

        // Without a payment_id, only the still-outstanding period (April)
        // comes back -- March is fully settled and drops out.
        let without_payment_id =
            relevant_periods_for_reallocation(&pool, contract_id, workspace_id, None)
                .await
                .unwrap();
        assert_eq!(without_payment_id.len(), 1);
        assert_eq!(without_payment_id[0].period_start, april);

        // With this payment's own id, March reappears too, since this
        // payment's money currently sits there.
        let with_payment_id =
            relevant_periods_for_reallocation(&pool, contract_id, workspace_id, Some(created.id))
                .await
                .unwrap();
        assert_eq!(with_payment_id.len(), 2);
        assert!(with_payment_id.iter().any(|p| p.period_start == march));
        assert!(with_payment_id.iter().any(|p| p.period_start == april));
    }

    /// A long-settled period that nothing currently outstanding (or the
    /// given payment) touches must not accumulate into the result — the
    /// whole point of this function over the unfiltered
    /// `outstanding_periods_for_contract`.
    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn relevant_periods_excludes_a_period_fully_covered_by_a_different_payment() {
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

        // March fully covered by payment A; payment B (being reallocated)
        // has nothing to do with March at all.
        crate::payments::create(
            &pool,
            contract_id,
            workspace_id,
            &sample_payment(1_450_000, days_ago(2)),
        )
        .await
        .unwrap();
        let (payment_b, _allocations) = crate::payments::create(
            &pool,
            contract_id,
            workspace_id,
            &sample_payment(1_450_000, days_ago(1)),
        )
        .await
        .unwrap();

        let periods =
            relevant_periods_for_reallocation(&pool, contract_id, workspace_id, Some(payment_b.id))
                .await
                .unwrap();
        // April is outstanding (payment B's own money already spilled
        // there via oldest-due-first, since March was already taken by
        // payment A) -- March itself must not reappear just because
        // *some* payment exists in this contract.
        assert!(!periods.iter().any(|p| p.period_start == march));
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn relevant_periods_is_isolated_by_workspace() {
        let pool = test_pool().await;
        let workspace_a = create_workspace(&pool).await;
        let workspace_b = create_workspace(&pool).await;
        let contract_id = create_contract(&pool, workspace_a).await;
        let march = NaiveDate::from_ymd_opt(2027, 3, 1).unwrap();
        crate::monthly_obligations::generate_for_period(&pool, contract_id, workspace_a, march)
            .await
            .unwrap();

        let periods = relevant_periods_for_reallocation(&pool, contract_id, workspace_b, None)
            .await
            .unwrap();
        assert!(periods.is_empty());
    }
}
