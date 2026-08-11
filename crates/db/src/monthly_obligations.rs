//! Monthly obligation persistence.
//!
//! [`generate_for_period`] is the only writer this module has: it (re)computes
//! every obligation row a contract owes for one calendar month from its
//! current recurring charges and replaces whatever was previously stored
//! for that `(contract_id, period_start)` — a delete-then-insert inside a
//! single transaction, the same "close old, insert new" shape
//! `recurring_charges::supersede` uses, which is what makes calling it
//! twice for the same period idempotent (the second call simply recomputes
//! and reinserts the same rows) and safe under concurrent execution (see
//! that function's own doc comment for how its contract lock provides
//! this). Every function here takes `workspace_id` explicitly and
//! constrains every query on it — see `.agents/architecture.md`'s
//! workspace-isolation rule.

use chrono::{DateTime, Datelike, NaiveDate, Utc};
use domain::monthly_obligation::{
    generate_obligations_for_period, validate_period_start, ChargeVersionForObligation,
    ContractObligationContext,
};
use domain::validation::FieldError;
use sqlx::FromRow;
use uuid::Uuid;

use crate::PgPool;

#[derive(Debug, Clone, FromRow)]
pub struct MonthlyObligation {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub contract_id: Uuid,
    pub recurring_charge_id: Option<Uuid>,
    pub category: String,
    pub custom_label: Option<String>,
    pub period_start: NaiveDate,
    pub amount_minor: i64,
    pub currency_code: String,
    pub due_on: NaiveDate,
    pub participates_in_settlement: bool,
    pub is_prorated: bool,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

const OBLIGATION_COLUMNS: &str = "id, workspace_id, contract_id, recurring_charge_id, category, \
     custom_label, period_start, amount_minor, currency_code, due_on, participates_in_settlement, \
     is_prorated, created_at, updated_at";

#[derive(Debug, FromRow)]
struct ContractRow {
    status: String,
    starts_on: NaiveDate,
    ends_on: Option<NaiveDate>,
    terminated_on: Option<NaiveDate>,
    monthly_rent_amount_minor: i64,
    currency_code: String,
    payment_due_day: i32,
}

#[derive(Debug, FromRow)]
struct ChargeRow {
    id: Uuid,
    category: String,
    custom_label: Option<String>,
    amount_minor: i64,
    currency_code: String,
    valid_from: NaiveDate,
    valid_to: Option<NaiveDate>,
    due_day: i32,
    participates_in_settlement: bool,
}

impl From<ChargeRow> for ChargeVersionForObligation {
    fn from(row: ChargeRow) -> Self {
        ChargeVersionForObligation {
            id: row.id,
            category: row.category,
            custom_label: row.custom_label,
            amount_minor: row.amount_minor,
            currency_code: row.currency_code,
            valid_from: row.valid_from,
            valid_to: row.valid_to,
            due_day: row.due_day,
            participates_in_settlement: row.participates_in_settlement,
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum GenerateObligationsError {
    #[error("contract not found in workspace")]
    ContractNotFound,
    /// A cancelled contract's tenancy never started (see
    /// `rental_contracts::cancel`'s doc comment), so it can never owe an
    /// obligation either — the same rule
    /// `recurring_charges::CreateChargeError::ContractCancelled` enforces
    /// for a new charge.
    #[error("contract is cancelled and cannot have obligations generated")]
    ContractCancelled,
    #[error("period is invalid")]
    Validation(Vec<FieldError>),
    #[error(transparent)]
    Database(#[from] sqlx::Error),
}

/// (Re)generates every monthly obligation row `contract_id` owes for
/// calendar month `period_start` (must be the first of that month — see
/// `domain::monthly_obligation::validate_period_start`), replacing whatever
/// this contract previously had stored for that exact period.
///
/// The contract row is locked `FOR UPDATE` — not `FOR SHARE`, unlike
/// `recurring_charges::lock_and_check_contract` — for two reasons: two
/// concurrent calls to this function for the *same* contract must
/// serialize on this lock so their delete-then-insert pairs can never
/// interleave (`FOR SHARE` would let both readers proceed at once), and
/// the resulting exclusive lock also blocks any concurrent
/// create/supersede/end on this contract's charges (each of those takes
/// only a `FOR SHARE` lock on the contract first), so the charges read
/// below are a consistent snapshot that cannot change out from under this
/// transaction before it commits. The lock is acquired contract-first,
/// same as every other function that touches both a contract and its
/// charges, so no combination of operations can deadlock on opposite lock
/// orders.
pub async fn generate_for_period(
    pool: &PgPool,
    contract_id: Uuid,
    workspace_id: Uuid,
    period_start: NaiveDate,
) -> Result<Vec<MonthlyObligation>, GenerateObligationsError> {
    validate_period_start(period_start).map_err(GenerateObligationsError::Validation)?;

    let mut tx = pool.begin().await?;

    let contract = sqlx::query_as::<_, ContractRow>(
        "SELECT status, starts_on, ends_on, terminated_on, monthly_rent_amount_minor, \
         currency_code, payment_due_day
         FROM rental_contracts
         WHERE id = $1 AND workspace_id = $2
         FOR UPDATE",
    )
    .bind(contract_id)
    .bind(workspace_id)
    .fetch_optional(&mut *tx)
    .await?;

    let Some(contract) = contract else {
        return Err(GenerateObligationsError::ContractNotFound);
    };
    if contract.status == "cancelled" {
        return Err(GenerateObligationsError::ContractCancelled);
    }

    let charges = sqlx::query_as::<_, ChargeRow>(
        "SELECT id, category, custom_label, amount_minor, currency_code, valid_from, valid_to, \
         due_day, participates_in_settlement
         FROM recurring_charges
         WHERE contract_id = $1 AND workspace_id = $2
         ORDER BY valid_from, id",
    )
    .bind(contract_id)
    .bind(workspace_id)
    .fetch_all(&mut *tx)
    .await?
    .into_iter()
    .map(ChargeVersionForObligation::from)
    .collect::<Vec<_>>();

    let effective_end = if contract.status == "terminated" {
        contract.terminated_on
    } else {
        contract.ends_on
    };
    let context = ContractObligationContext {
        contract_id,
        starts_on: contract.starts_on,
        effective_end,
        monthly_rent_amount_minor: contract.monthly_rent_amount_minor,
        currency_code: contract.currency_code,
        payment_due_day: contract.payment_due_day,
    };

    let generated = generate_obligations_for_period(&context, &charges, period_start);

    sqlx::query(
        "DELETE FROM monthly_obligations WHERE contract_id = $1 AND workspace_id = $2 AND period_start = $3",
    )
    .bind(contract_id)
    .bind(workspace_id)
    .bind(period_start)
    .execute(&mut *tx)
    .await?;

    let mut inserted = Vec::with_capacity(generated.len());
    for obligation in &generated {
        let row = sqlx::query_as::<_, MonthlyObligation>(&format!(
            "INSERT INTO monthly_obligations
                 (workspace_id, contract_id, recurring_charge_id, category, custom_label,
                  period_start, amount_minor, currency_code, due_on, participates_in_settlement,
                  is_prorated)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)
             RETURNING {OBLIGATION_COLUMNS}"
        ))
        .bind(workspace_id)
        .bind(contract_id)
        .bind(obligation.recurring_charge_id)
        .bind(&obligation.category)
        .bind(&obligation.custom_label)
        .bind(obligation.period_start)
        .bind(obligation.amount_minor)
        .bind(&obligation.currency_code)
        .bind(obligation.due_on)
        .bind(obligation.participates_in_settlement)
        .bind(obligation.is_prorated)
        .fetch_one(&mut *tx)
        .await?;
        inserted.push(row);
    }

    tx.commit().await?;
    Ok(inserted)
}

/// The first of the calendar month `date` falls in.
fn first_of_month(date: NaiveDate) -> NaiveDate {
    NaiveDate::from_ymd_opt(date.year(), date.month(), 1)
        .expect("every valid date has a first-of-its-month")
}

/// The first of the calendar month right after `period_start` (which must
/// itself already be the first of a month).
fn first_of_next_month(period_start: NaiveDate) -> NaiveDate {
    let (year, month) = if period_start.month() == 12 {
        (period_start.year() + 1, 1)
    } else {
        (period_start.year(), period_start.month() + 1)
    };
    NaiveDate::from_ymd_opt(year, month, 1).expect("adding one month stays in range")
}

/// Whether any `monthly_obligations` row already exists for this exact
/// `(contract_id, period_start)` — used only as a fast-path skip in
/// [`generate_current_and_next_period`], never as a substitute for
/// `generate_for_period`'s own transactional guarantees.
async fn has_obligations_for_period(
    pool: &PgPool,
    contract_id: Uuid,
    workspace_id: Uuid,
    period_start: NaiveDate,
) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT EXISTS(
             SELECT 1 FROM monthly_obligations
             WHERE contract_id = $1 AND workspace_id = $2 AND period_start = $3
         )",
    )
    .bind(contract_id)
    .bind(workspace_id)
    .bind(period_start)
    .fetch_one(pool)
    .await
}

/// Ensures this contract's payment schedule is up to date for "this month"
/// and "next month" (relative to `today`), by (re)generating both periods'
/// obligations — the automatic replacement for the manual "Vygenerovat"
/// button the roadmap always intended here (see `CLAUDE.md`'s "One-off
/// adjustments" section on why that button was removed rather than kept as
/// the fix). Called from two places: the payment-schedule HTTP handler
/// (so opening the tab always reflects the latest charge terms immediately,
/// even for a contract nobody's daily-swept yet) and the background daily
/// sweep (`api::scheduler`, so it stays fresh without anyone opening the
/// tab at all).
///
/// Skips a period that already has at least one `monthly_obligations` row
/// — every operation that would make an existing row stale (a contract's
/// own `terminate`, or a recurring charge's `create`/`supersede`/`end`)
/// already deletes the affected months' rows as part of that same
/// transaction (see `CLAUDE.md`'s "Monthly obligations" section), so
/// "a row already exists for this period" reliably means "nothing has
/// invalidated it since", not a stale cache. Without this, every page view
/// of the "Platby" tab reran a `FOR UPDATE`-locked delete-and-reinsert for
/// every current contract's this-month and next-month periods even when
/// nothing had changed — the daily sweep still calls `generate_for_period`
/// unconditionally the very first time a period is ever seen, exactly as
/// before.
pub async fn generate_current_and_next_period(
    pool: &PgPool,
    contract_id: Uuid,
    workspace_id: Uuid,
    today: NaiveDate,
) -> Result<(), GenerateObligationsError> {
    let current = first_of_month(today);
    let next = first_of_next_month(current);
    for period in [current, next] {
        if !has_obligations_for_period(pool, contract_id, workspace_id, period).await? {
            generate_for_period(pool, contract_id, workspace_id, period).await?;
        }
    }
    Ok(())
}

/// Every obligation ever generated for a contract, across every period —
/// ordered soonest-period first, then by category/`custom_label`/`due_on`
/// for a deterministic tiebreak within the same period (there can be more
/// than one `rent`-category fallback row in the same period — see
/// `domain::monthly_obligation::rent_coverage_gaps` — so `due_on` also
/// needs to be part of the tiebreak, not just category/label).
pub async fn list_for_contract(
    pool: &PgPool,
    contract_id: Uuid,
    workspace_id: Uuid,
) -> Result<Vec<MonthlyObligation>, sqlx::Error> {
    sqlx::query_as::<_, MonthlyObligation>(&format!(
        "SELECT {OBLIGATION_COLUMNS} FROM monthly_obligations
         WHERE contract_id = $1 AND workspace_id = $2
         ORDER BY period_start, category, custom_label, due_on, id"
    ))
    .bind(contract_id)
    .bind(workspace_id)
    .fetch_all(pool)
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::test_pool;
    use domain::person::{validate_new_person, NewPerson};
    use domain::property::{validate_new_property, NewProperty};
    use domain::recurring_charge::{validate_new_recurring_charge, NewRecurringCharge};
    use domain::rental_contract::{validate_new_rental_contract, NewRentalContract};
    use domain::unit::{validate_new_unit, NewUnit};

    async fn create_workspace(pool: &PgPool) -> Uuid {
        crate::workspaces::create(pool, &format!("Ws {}", Uuid::new_v4()))
            .await
            .unwrap()
            .id
    }

    async fn create_contract_with(
        pool: &PgPool,
        workspace_id: Uuid,
        starts_on: NaiveDate,
        ends_on: Option<NaiveDate>,
        monthly_rent_amount_minor: i64,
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
            ends_on,
            monthly_rent_amount_minor,
            currency_code: "CZK".to_string(),
            payment_due_day: 15,
            required_deposit_amount_minor: monthly_rent_amount_minor * 2,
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

    async fn create_contract(pool: &PgPool, workspace_id: Uuid) -> Uuid {
        create_contract_with(
            pool,
            workspace_id,
            NaiveDate::from_ymd_opt(2027, 1, 1).unwrap(),
            None,
            1_450_000,
        )
        .await
    }

    async fn add_charge(
        pool: &PgPool,
        workspace_id: Uuid,
        contract_id: Uuid,
        category: &str,
        custom_label: Option<&str>,
        amount_minor: i64,
        valid_from: NaiveDate,
    ) -> Uuid {
        let charge = validate_new_recurring_charge(NewRecurringCharge {
            contract_id,
            category: category.to_string(),
            custom_label: custom_label.map(str::to_string),
            amount_minor,
            currency_code: "CZK".to_string(),
            valid_from,
            valid_to: None,
            due_day: 15,
            participates_in_settlement: category != "rent",
        })
        .unwrap();
        crate::recurring_charges::create(pool, workspace_id, &charge)
            .await
            .unwrap()
            .id
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn generates_a_rent_fallback_when_no_charge_exists() {
        let pool = test_pool().await;
        let workspace_id = create_workspace(&pool).await;
        let contract_id = create_contract(&pool, workspace_id).await;

        let obligations = generate_for_period(
            &pool,
            contract_id,
            workspace_id,
            NaiveDate::from_ymd_opt(2027, 3, 1).unwrap(),
        )
        .await
        .unwrap();

        assert_eq!(obligations.len(), 1);
        assert_eq!(obligations[0].recurring_charge_id, None);
        assert_eq!(obligations[0].category, "rent");
        assert_eq!(obligations[0].amount_minor, 1_450_000);
        assert!(!obligations[0].is_prorated);

        let listed = list_for_contract(&pool, contract_id, workspace_id)
            .await
            .unwrap();
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].id, obligations[0].id);
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn generates_a_charge_based_row_alongside_a_water_charge() {
        let pool = test_pool().await;
        let workspace_id = create_workspace(&pool).await;
        let contract_id = create_contract(&pool, workspace_id).await;
        let water_id = add_charge(
            &pool,
            workspace_id,
            contract_id,
            "water",
            None,
            25_000,
            NaiveDate::from_ymd_opt(2027, 1, 1).unwrap(),
        )
        .await;

        let obligations = generate_for_period(
            &pool,
            contract_id,
            workspace_id,
            NaiveDate::from_ymd_opt(2027, 3, 1).unwrap(),
        )
        .await
        .unwrap();

        assert_eq!(
            obligations.len(),
            2,
            "the rent fallback plus the water charge"
        );
        let water = obligations
            .iter()
            .find(|o| o.recurring_charge_id == Some(water_id))
            .expect("a row for the water charge");
        assert_eq!(water.amount_minor, 25_000);
        assert!(water.participates_in_settlement);
    }

    /// Calling `generate_for_period` twice for the same period must
    /// produce the same computed rows, not double them — the
    /// delete-then-insert transaction is what makes this idempotent.
    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn generation_is_idempotent_across_repeated_calls() {
        let pool = test_pool().await;
        let workspace_id = create_workspace(&pool).await;
        let contract_id = create_contract(&pool, workspace_id).await;
        add_charge(
            &pool,
            workspace_id,
            contract_id,
            "water",
            None,
            25_000,
            NaiveDate::from_ymd_opt(2027, 1, 1).unwrap(),
        )
        .await;
        let period = NaiveDate::from_ymd_opt(2027, 3, 1).unwrap();

        generate_for_period(&pool, contract_id, workspace_id, period)
            .await
            .unwrap();
        let second = generate_for_period(&pool, contract_id, workspace_id, period)
            .await
            .unwrap();

        assert_eq!(second.len(), 2);
        let listed = list_for_contract(&pool, contract_id, workspace_id)
            .await
            .unwrap();
        assert_eq!(
            listed.len(),
            2,
            "regeneration must replace, not accumulate, rows"
        );
    }

    /// Regenerating after a charge changes must reflect the new terms —
    /// this is what makes "regeneration" meaningful rather than a no-op.
    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn regeneration_reflects_a_superseded_charge_amount() {
        let pool = test_pool().await;
        let workspace_id = create_workspace(&pool).await;
        let contract_id = create_contract(&pool, workspace_id).await;
        let water_id = add_charge(
            &pool,
            workspace_id,
            contract_id,
            "water",
            None,
            25_000,
            NaiveDate::from_ymd_opt(2027, 1, 1).unwrap(),
        )
        .await;
        let period = NaiveDate::from_ymd_opt(2027, 3, 1).unwrap();

        let first = generate_for_period(&pool, contract_id, workspace_id, period)
            .await
            .unwrap();
        let first_water = first
            .iter()
            .find(|o| o.recurring_charge_id == Some(water_id))
            .unwrap();
        assert_eq!(first_water.amount_minor, 25_000);

        let version = domain::recurring_charge::validate_new_recurring_charge_version(
            domain::recurring_charge::NewRecurringChargeVersion {
                amount_minor: 30_000,
                currency_code: "CZK".to_string(),
                valid_from: NaiveDate::from_ymd_opt(2027, 2, 1).unwrap(),
                valid_to: None,
                due_day: 15,
                participates_in_settlement: true,
            },
        )
        .unwrap();
        crate::recurring_charges::supersede(&pool, water_id, workspace_id, contract_id, &version)
            .await
            .unwrap();

        let regenerated = generate_for_period(&pool, contract_id, workspace_id, period)
            .await
            .unwrap();
        let regenerated_water = regenerated
            .iter()
            .find(|o| o.category == "water")
            .expect("a water row after regeneration");
        assert_eq!(regenerated_water.amount_minor, 30_000);

        let listed = list_for_contract(&pool, contract_id, workspace_id)
            .await
            .unwrap();
        assert_eq!(listed.len(), 2, "old rows for this period must not linger");
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn generate_rejects_a_contract_from_another_workspace() {
        let pool = test_pool().await;
        let workspace_a = create_workspace(&pool).await;
        let workspace_b = create_workspace(&pool).await;
        let contract_id = create_contract(&pool, workspace_a).await;

        let result = generate_for_period(
            &pool,
            contract_id,
            workspace_b,
            NaiveDate::from_ymd_opt(2027, 3, 1).unwrap(),
        )
        .await;
        assert!(matches!(
            result,
            Err(GenerateObligationsError::ContractNotFound)
        ));
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn generate_rejects_a_cancelled_contract() {
        let pool = test_pool().await;
        let workspace_id = create_workspace(&pool).await;
        let contract_id = create_contract(&pool, workspace_id).await;
        crate::rental_contracts::cancel(&pool, contract_id, workspace_id)
            .await
            .unwrap();

        let result = generate_for_period(
            &pool,
            contract_id,
            workspace_id,
            NaiveDate::from_ymd_opt(2027, 3, 1).unwrap(),
        )
        .await;
        assert!(matches!(
            result,
            Err(GenerateObligationsError::ContractCancelled)
        ));
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn generate_rejects_a_period_not_on_the_first_of_a_month() {
        let pool = test_pool().await;
        let workspace_id = create_workspace(&pool).await;
        let contract_id = create_contract(&pool, workspace_id).await;

        let result = generate_for_period(
            &pool,
            contract_id,
            workspace_id,
            NaiveDate::from_ymd_opt(2027, 3, 2).unwrap(),
        )
        .await;
        assert!(matches!(
            result,
            Err(GenerateObligationsError::Validation(_))
        ));
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn generate_prorates_a_terminated_contracts_last_partial_month() {
        let pool = test_pool().await;
        let workspace_id = create_workspace(&pool).await;
        let contract_id = create_contract(&pool, workspace_id).await;
        crate::rental_contracts::terminate(
            &pool,
            contract_id,
            workspace_id,
            NaiveDate::from_ymd_opt(2027, 6, 10).unwrap(),
        )
        .await
        .unwrap();

        let obligations = generate_for_period(
            &pool,
            contract_id,
            workspace_id,
            NaiveDate::from_ymd_opt(2027, 6, 1).unwrap(),
        )
        .await
        .unwrap();

        assert_eq!(obligations.len(), 1);
        assert!(obligations[0].is_prorated);
        // June has 30 days; the 1st through the 10th is 10 days.
        assert_eq!(
            obligations[0].amount_minor,
            (1_450_000 * 10 * 2 + 30) / (30 * 2)
        );
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn list_for_contract_is_scoped_to_workspace() {
        let pool = test_pool().await;
        let workspace_a = create_workspace(&pool).await;
        let workspace_b = create_workspace(&pool).await;
        let contract_id = create_contract(&pool, workspace_a).await;
        generate_for_period(
            &pool,
            contract_id,
            workspace_a,
            NaiveDate::from_ymd_opt(2027, 3, 1).unwrap(),
        )
        .await
        .unwrap();

        let listed = list_for_contract(&pool, contract_id, workspace_b)
            .await
            .unwrap();
        assert!(listed.is_empty());
    }

    /// Two concurrent calls for the same contract and period must
    /// serialize on the contract's `FOR UPDATE` lock rather than
    /// interleaving their delete-then-insert pairs — the acceptance
    /// criterion this test exists for is "generation is idempotent and
    /// safe under concurrent execution".
    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn concurrent_generation_for_the_same_period_does_not_duplicate_rows() {
        let pool = test_pool().await;
        let workspace_id = create_workspace(&pool).await;
        let contract_id = create_contract(&pool, workspace_id).await;
        add_charge(
            &pool,
            workspace_id,
            contract_id,
            "water",
            None,
            25_000,
            NaiveDate::from_ymd_opt(2027, 1, 1).unwrap(),
        )
        .await;
        let period = NaiveDate::from_ymd_opt(2027, 3, 1).unwrap();

        let (first, second) = tokio::join!(
            generate_for_period(&pool, contract_id, workspace_id, period),
            generate_for_period(&pool, contract_id, workspace_id, period),
        );
        assert_eq!(first.unwrap().len(), 2);
        assert_eq!(second.unwrap().len(), 2);

        let listed = list_for_contract(&pool, contract_id, workspace_id)
            .await
            .unwrap();
        assert_eq!(
            listed.len(),
            2,
            "concurrent generation must not leave duplicate rows"
        );
    }

    /// A second call must not re-delete-and-reinsert a period that already
    /// has rows — the row identities (and their `created_at`) must survive
    /// unchanged, proving the call was skipped rather than redundantly
    /// regenerated. This is what makes repeatedly viewing the "Platby" page
    /// cheap instead of re-locking every current contract on every view.
    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn generate_current_and_next_period_skips_a_period_already_generated() {
        let pool = test_pool().await;
        let workspace_id = create_workspace(&pool).await;
        let contract_id = create_contract(&pool, workspace_id).await;
        let today = NaiveDate::from_ymd_opt(2027, 3, 17).unwrap();

        generate_current_and_next_period(&pool, contract_id, workspace_id, today)
            .await
            .unwrap();
        let first_pass = list_for_contract(&pool, contract_id, workspace_id)
            .await
            .unwrap();

        generate_current_and_next_period(&pool, contract_id, workspace_id, today)
            .await
            .unwrap();
        let second_pass = list_for_contract(&pool, contract_id, workspace_id)
            .await
            .unwrap();

        let first_ids: std::collections::BTreeSet<_> =
            first_pass.iter().map(|o| (o.id, o.created_at)).collect();
        let second_ids: std::collections::BTreeSet<_> =
            second_pass.iter().map(|o| (o.id, o.created_at)).collect();
        assert_eq!(
            first_ids, second_ids,
            "rows for an already-generated period must not be replaced"
        );
    }

    /// A period whose rows a charge mutation has just invalidated (deleted)
    /// must still be regenerated on the next call — the skip is keyed on
    /// "does a row already exist", not on the period ever having been
    /// generated at some point in the past.
    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn generate_current_and_next_period_regenerates_a_period_invalidated_by_a_new_charge() {
        let pool = test_pool().await;
        let workspace_id = create_workspace(&pool).await;
        let contract_id = create_contract(&pool, workspace_id).await;
        let today = NaiveDate::from_ymd_opt(2027, 3, 17).unwrap();

        generate_current_and_next_period(&pool, contract_id, workspace_id, today)
            .await
            .unwrap();

        // A new charge effective next month deletes that month's obligations
        // as part of `create` (see CLAUDE.md's "Monthly obligations"
        // section) — this must be picked up again, not skipped.
        add_charge(
            &pool,
            workspace_id,
            contract_id,
            "water",
            None,
            25_000,
            NaiveDate::from_ymd_opt(2027, 4, 1).unwrap(),
        )
        .await;

        generate_current_and_next_period(&pool, contract_id, workspace_id, today)
            .await
            .unwrap();
        let listed = list_for_contract(&pool, contract_id, workspace_id)
            .await
            .unwrap();
        let april_categories: std::collections::BTreeSet<_> = listed
            .iter()
            .filter(|o| o.period_start == NaiveDate::from_ymd_opt(2027, 4, 1).unwrap())
            .map(|o| o.category.clone())
            .collect();
        assert!(april_categories.contains("water"));
    }

    #[test]
    fn first_of_month_and_first_of_next_month_handle_year_rollover() {
        assert_eq!(
            first_of_month(NaiveDate::from_ymd_opt(2027, 3, 17).unwrap()),
            NaiveDate::from_ymd_opt(2027, 3, 1).unwrap()
        );
        assert_eq!(
            first_of_next_month(NaiveDate::from_ymd_opt(2027, 3, 1).unwrap()),
            NaiveDate::from_ymd_opt(2027, 4, 1).unwrap()
        );
        assert_eq!(
            first_of_next_month(NaiveDate::from_ymd_opt(2027, 12, 1).unwrap()),
            NaiveDate::from_ymd_opt(2028, 1, 1).unwrap()
        );
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn generate_current_and_next_period_covers_both_months() {
        let pool = test_pool().await;
        let workspace_id = create_workspace(&pool).await;
        let contract_id = create_contract(&pool, workspace_id).await;
        let today = NaiveDate::from_ymd_opt(2027, 3, 17).unwrap();

        generate_current_and_next_period(&pool, contract_id, workspace_id, today)
            .await
            .unwrap();

        let listed = list_for_contract(&pool, contract_id, workspace_id)
            .await
            .unwrap();
        let periods: std::collections::BTreeSet<_> =
            listed.iter().map(|o| o.period_start).collect();
        assert_eq!(
            periods,
            std::collections::BTreeSet::from([
                NaiveDate::from_ymd_opt(2027, 3, 1).unwrap(),
                NaiveDate::from_ymd_opt(2027, 4, 1).unwrap(),
            ])
        );
    }
}
