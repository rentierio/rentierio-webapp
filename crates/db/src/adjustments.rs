//! Workspace-scoped persistence for one-off contract adjustments —
//! append-only, mirroring `deposits`'s workspace-isolation and
//! contract-locking conventions but without a reversal/correction kind
//! (see `domain::adjustment`'s module doc comment for why).

use chrono::{DateTime, NaiveDate, Utc};
use domain::adjustment::ValidatedAdjustment;
use domain::validation::FieldError;
use sqlx::FromRow;
use uuid::Uuid;

use crate::PgPool;

#[derive(Debug, Clone, FromRow)]
pub struct Adjustment {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub contract_id: Uuid,
    pub kind: String,
    pub amount_minor: i64,
    pub currency_code: String,
    pub effective_on: NaiveDate,
    pub reason: String,
    pub created_at: DateTime<Utc>,
}

impl Adjustment {
    /// The one place this row's `kind` column is decoded into
    /// `domain::adjustment::AdjustmentKind` — every caller that needs the
    /// typed value (`api::adjustments::routes`' response conversion,
    /// `db::account_summary::adjustments_net_minor`'s sign lookup) goes
    /// through this instead of each writing its own
    /// `.parse().expect(...)`, so the "the CHECK constraint guarantees
    /// this never fails" assumption lives in exactly one place.
    pub fn kind(&self) -> domain::adjustment::AdjustmentKind {
        self.kind
            .parse()
            .expect("kind column always holds a value the CHECK constraint allows")
    }
}

const ADJUSTMENT_COLUMNS: &str =
    "id, workspace_id, contract_id, kind, amount_minor, currency_code, effective_on, reason, created_at";

/// Locks the parent contract `FOR SHARE` before any adjustment write —
/// mirrors `recurring_charges::lock_and_check_contract`'s reasoning: every
/// adjustment write needs the same cancelled/currency/`startsOn` guard
/// against the row locked inside its own transaction, not a stale read
/// from before it started.
async fn lock_contract(
    conn: &mut sqlx::PgConnection,
    contract_id: Uuid,
    workspace_id: Uuid,
) -> Result<Option<(String, String, NaiveDate)>, sqlx::Error> {
    sqlx::query_as(
        "SELECT status, currency_code, starts_on FROM rental_contracts
         WHERE id = $1 AND workspace_id = $2
         FOR SHARE",
    )
    .bind(contract_id)
    .bind(workspace_id)
    .fetch_optional(conn)
    .await
}

#[derive(Debug, thiserror::Error)]
pub enum CreateAdjustmentError {
    #[error("contract not found in workspace")]
    ContractNotFound,
    /// A cancelled contract's tenancy never started (see
    /// `rental_contracts::cancel`'s doc comment), so it can never owe an
    /// adjustment either — the same rule
    /// `recurring_charges::CreateChargeError::ContractCancelled` enforces
    /// for a new charge.
    #[error("contract is cancelled and cannot receive new adjustments")]
    ContractCancelled,
    /// The adjustment's `currencyCode` doesn't match its contract's, or
    /// its `effectiveOn` is before the contract's own `startsOn`.
    #[error("one or more fields are invalid for this contract")]
    Validation(Vec<FieldError>),
    #[error(transparent)]
    Database(#[from] sqlx::Error),
}

/// Creates an adjustment against a contract: locks the contract row `FOR
/// SHARE` (the same pattern `recurring_charges::lock_and_check_contract`
/// uses) and checks its existence/status/currency/`startsOn` before
/// inserting — a cancelled contract is rejected outright, and a currency
/// mismatch or an `effectiveOn` before the contract's own `startsOn` is
/// rejected as a `Validation` error.
pub async fn create(
    pool: &PgPool,
    contract_id: Uuid,
    workspace_id: Uuid,
    adjustment: &ValidatedAdjustment,
) -> Result<Adjustment, CreateAdjustmentError> {
    let mut tx = pool.begin().await?;

    let contract = lock_contract(&mut tx, contract_id, workspace_id).await?;
    let Some((status, contract_currency_code, contract_starts_on)) = contract else {
        return Err(CreateAdjustmentError::ContractNotFound);
    };
    if status == "cancelled" {
        return Err(CreateAdjustmentError::ContractCancelled);
    }

    let mut errors = Vec::new();
    if let Err(currency_errors) = domain::adjustment::validate_adjustment_currency_matches_contract(
        &contract_currency_code,
        &adjustment.currency_code,
    ) {
        errors.extend(currency_errors);
    }
    if let Err(start_errors) = domain::adjustment::validate_effective_on_not_before_contract_start(
        contract_starts_on,
        adjustment.effective_on,
    ) {
        errors.extend(start_errors);
    }
    if !errors.is_empty() {
        return Err(CreateAdjustmentError::Validation(errors));
    }

    let created = sqlx::query_as::<_, Adjustment>(&format!(
        "INSERT INTO adjustments
             (workspace_id, contract_id, kind, amount_minor, currency_code, effective_on, reason)
         VALUES ($1, $2, $3, $4, $5, $6, $7)
         RETURNING {ADJUSTMENT_COLUMNS}"
    ))
    .bind(workspace_id)
    .bind(contract_id)
    .bind(adjustment.kind.as_str())
    .bind(adjustment.amount_minor)
    .bind(&adjustment.currency_code)
    .bind(adjustment.effective_on)
    .bind(&adjustment.reason)
    .fetch_one(&mut *tx)
    .await?;

    tx.commit().await?;
    Ok(created)
}

/// Every adjustment for a contract, oldest effective date first (then
/// `created_at`/`id` as a deterministic tiebreak) — the same ordering
/// `deposits::list_for_contract` uses for its ledger. Generic over
/// `PgExecutor` (mirroring `payment_allocations::list_for_payment`'s own
/// reasoning) so `db::account_summary::build` can run this inside the
/// same transaction as its other reads, against the same snapshot.
pub async fn list_for_contract<'e, E: sqlx::PgExecutor<'e>>(
    executor: E,
    contract_id: Uuid,
    workspace_id: Uuid,
) -> Result<Vec<Adjustment>, sqlx::Error> {
    sqlx::query_as::<_, Adjustment>(&format!(
        "SELECT {ADJUSTMENT_COLUMNS} FROM adjustments
         WHERE contract_id = $1 AND workspace_id = $2
         ORDER BY effective_on, created_at, id"
    ))
    .bind(contract_id)
    .bind(workspace_id)
    .fetch_all(executor)
    .await
}

#[derive(Debug, thiserror::Error)]
pub enum EditPlannedAdjustmentError {
    /// The adjustment's own `effective_on`, or the submitted new one, is
    /// today or earlier — see `domain::adjustment::validate_planned_edit`.
    #[error("this adjustment has already taken effect and can no longer be edited in place")]
    AlreadyEffective,
    #[error("one or more fields are invalid for this edit")]
    Validation(Vec<FieldError>),
    #[error(transparent)]
    Database(#[from] sqlx::Error),
}

/// Edits a not-yet-effective adjustment *in place* — every field may
/// change (kind, amount, effective date, reason), unlike a recurring
/// charge's narrower planned-edit (amount/period only): an adjustment has
/// no supersession chain or identity any other row keys off of, so there
/// is nothing a wholesale rewrite could break. Checked against both the
/// existing row's own `effective_on` and the submitted new one
/// (`domain::adjustment::validate_planned_edit`) — the latter closes off
/// using this path to backdate an adjustment into being "already
/// effective". `currency_code` is revalidated against the contract's
/// current currency the same way [`create`] does, in case it changed
/// since this adjustment was first recorded.
pub async fn edit_planned(
    pool: &PgPool,
    id: Uuid,
    workspace_id: Uuid,
    contract_id: Uuid,
    new_terms: &ValidatedAdjustment,
) -> Result<Option<Adjustment>, EditPlannedAdjustmentError> {
    let mut tx = pool.begin().await?;

    let contract = lock_contract(&mut tx, contract_id, workspace_id).await?;

    let existing = sqlx::query_as::<_, Adjustment>(&format!(
        "SELECT {ADJUSTMENT_COLUMNS} FROM adjustments
         WHERE id = $1 AND contract_id = $2 AND workspace_id = $3
         FOR UPDATE"
    ))
    .bind(id)
    .bind(contract_id)
    .bind(workspace_id)
    .fetch_optional(&mut *tx)
    .await?;

    let Some(existing) = existing else {
        return Ok(None);
    };

    // An adjustment's contract always exists for the same (contract_id,
    // workspace_id) pair the adjustment itself just matched.
    let (_, contract_currency_code, contract_starts_on) = contract.expect(
        "an adjustment's contract always exists for the same (contract_id, workspace_id) pair \
         the adjustment itself matched",
    );

    let today = Utc::now().date_naive();
    if domain::adjustment::validate_planned_edit(existing.effective_on, today).is_err()
        || domain::adjustment::validate_planned_edit(new_terms.effective_on, today).is_err()
    {
        return Err(EditPlannedAdjustmentError::AlreadyEffective);
    }

    let mut errors = Vec::new();
    if let Err(currency_errors) = domain::adjustment::validate_adjustment_currency_matches_contract(
        &contract_currency_code,
        &new_terms.currency_code,
    ) {
        errors.extend(currency_errors);
    }
    if let Err(start_errors) = domain::adjustment::validate_effective_on_not_before_contract_start(
        contract_starts_on,
        new_terms.effective_on,
    ) {
        errors.extend(start_errors);
    }
    if !errors.is_empty() {
        return Err(EditPlannedAdjustmentError::Validation(errors));
    }

    let updated = sqlx::query_as::<_, Adjustment>(&format!(
        "UPDATE adjustments
         SET kind = $1, amount_minor = $2, currency_code = $3, effective_on = $4, reason = $5
         WHERE id = $6 AND contract_id = $7 AND workspace_id = $8
         RETURNING {ADJUSTMENT_COLUMNS}"
    ))
    .bind(new_terms.kind.as_str())
    .bind(new_terms.amount_minor)
    .bind(&new_terms.currency_code)
    .bind(new_terms.effective_on)
    .bind(&new_terms.reason)
    .bind(id)
    .bind(contract_id)
    .bind(workspace_id)
    .fetch_one(&mut *tx)
    .await?;

    tx.commit().await?;
    Ok(Some(updated))
}

#[derive(Debug, thiserror::Error)]
pub enum DeletePlannedAdjustmentError {
    #[error("this adjustment has already taken effect and can no longer be removed")]
    AlreadyEffective,
    #[error(transparent)]
    Database(#[from] sqlx::Error),
}

/// Deletes a not-yet-effective adjustment outright (same `AlreadyEffective`
/// check as [`edit_planned`]) — a not-yet-effective adjustment was never
/// the basis for anything, so removing it leaves nothing worth keeping as
/// history. Unlike a recurring charge's planned-delete, there is no
/// previous version to reopen: an adjustment always stands alone.
pub async fn delete_planned(
    pool: &PgPool,
    id: Uuid,
    workspace_id: Uuid,
    contract_id: Uuid,
) -> Result<Option<Adjustment>, DeletePlannedAdjustmentError> {
    let mut tx = pool.begin().await?;

    // Locked only to serialize against a concurrent contract cancellation
    // (which deletes every adjustment for the contract) — its own fields
    // aren't needed here.
    lock_contract(&mut tx, contract_id, workspace_id).await?;

    let existing = sqlx::query_as::<_, Adjustment>(&format!(
        "SELECT {ADJUSTMENT_COLUMNS} FROM adjustments
         WHERE id = $1 AND contract_id = $2 AND workspace_id = $3
         FOR UPDATE"
    ))
    .bind(id)
    .bind(contract_id)
    .bind(workspace_id)
    .fetch_optional(&mut *tx)
    .await?;

    let Some(existing) = existing else {
        return Ok(None);
    };

    let today = Utc::now().date_naive();
    if domain::adjustment::validate_planned_edit(existing.effective_on, today).is_err() {
        return Err(DeletePlannedAdjustmentError::AlreadyEffective);
    }

    sqlx::query("DELETE FROM adjustments WHERE id = $1 AND contract_id = $2 AND workspace_id = $3")
        .bind(existing.id)
        .bind(contract_id)
        .bind(workspace_id)
        .execute(&mut *tx)
        .await?;

    tx.commit().await?;
    Ok(Some(existing))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::test_pool;
    use domain::adjustment::{validate_new_adjustment, AdjustmentKind, NewAdjustment};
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
        create_contract_starting(
            pool,
            workspace_id,
            NaiveDate::from_ymd_opt(2027, 1, 1).unwrap(),
        )
        .await
    }

    /// Like [`create_contract`], but with a caller-chosen `starts_on` —
    /// needed by any test that also cancels the contract, since
    /// cancellation requires `starts_on` to still be in the future
    /// relative to *today* (unlike every other adjustment test here, which
    /// only cares about dates relative to each other, not to the real
    /// clock).
    async fn create_contract_starting(
        pool: &PgPool,
        workspace_id: Uuid,
        starts_on: NaiveDate,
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

    fn sample_adjustment(
        kind: AdjustmentKind,
        amount_minor: i64,
        effective_on: NaiveDate,
    ) -> ValidatedAdjustment {
        validate_new_adjustment(NewAdjustment {
            kind,
            amount_minor,
            currency_code: "CZK".to_string(),
            effective_on,
            reason: "Late payment fee".to_string(),
        })
        .unwrap()
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn creates_and_lists_an_adjustment_for_a_contract() {
        let pool = test_pool().await;
        let workspace_id = create_workspace(&pool).await;
        let contract_id = create_contract(&pool, workspace_id).await;

        let adjustment = sample_adjustment(
            AdjustmentKind::Debit,
            5_000,
            NaiveDate::from_ymd_opt(2027, 3, 15).unwrap(),
        );
        let created = create(&pool, contract_id, workspace_id, &adjustment)
            .await
            .unwrap();
        assert_eq!(created.contract_id, contract_id);
        assert_eq!(created.kind, "debit");
        assert_eq!(created.amount_minor, 5_000);
        assert_eq!(created.currency_code, "CZK");
        assert_eq!(created.reason, "Late payment fee");

        let listed = list_for_contract(&pool, contract_id, workspace_id)
            .await
            .unwrap();
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].id, created.id);
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn create_rejects_a_contract_from_another_workspace() {
        let pool = test_pool().await;
        let workspace_a = create_workspace(&pool).await;
        let workspace_b = create_workspace(&pool).await;
        let contract_id = create_contract(&pool, workspace_a).await;

        let adjustment = sample_adjustment(
            AdjustmentKind::Debit,
            5_000,
            NaiveDate::from_ymd_opt(2027, 3, 15).unwrap(),
        );
        let result = create(&pool, contract_id, workspace_b, &adjustment).await;
        assert!(matches!(
            result,
            Err(CreateAdjustmentError::ContractNotFound)
        ));
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn create_rejects_a_cancelled_contract() {
        let pool = test_pool().await;
        let workspace_id = create_workspace(&pool).await;
        // Cancellation requires starts_on to still be in the future
        // relative to today, unlike this file's other tests — a fixed
        // future-looking date like 2027-01-01 would silently stop being
        // in the future one day.
        let future_start = Utc::now().date_naive() + chrono::Duration::days(60);
        let contract_id = create_contract_starting(&pool, workspace_id, future_start).await;
        crate::rental_contracts::cancel(&pool, contract_id, workspace_id)
            .await
            .unwrap();

        let adjustment = sample_adjustment(AdjustmentKind::Credit, 2_000, future_start);
        let result = create(&pool, contract_id, workspace_id, &adjustment).await;
        assert!(matches!(
            result,
            Err(CreateAdjustmentError::ContractCancelled)
        ));
    }

    /// A `terminated` contract did occupy its unit for some real period,
    /// so it must still be able to receive an adjustment (e.g. a late fee
    /// backfilled for a month before termination) — the same allowance
    /// `recurring_charges::create` gives a terminated contract.
    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn create_allows_a_terminated_contract() {
        let pool = test_pool().await;
        let workspace_id = create_workspace(&pool).await;
        let contract_id = create_contract(&pool, workspace_id).await;
        crate::rental_contracts::terminate(
            &pool,
            contract_id,
            workspace_id,
            NaiveDate::from_ymd_opt(2027, 6, 30).unwrap(),
        )
        .await
        .unwrap();

        let adjustment = sample_adjustment(
            AdjustmentKind::Debit,
            5_000,
            NaiveDate::from_ymd_opt(2027, 3, 15).unwrap(),
        );
        assert!(create(&pool, contract_id, workspace_id, &adjustment)
            .await
            .is_ok());
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn create_rejects_a_currency_mismatch_with_the_contract() {
        let pool = test_pool().await;
        let workspace_id = create_workspace(&pool).await;
        // create_contract's contract always uses CZK.
        let contract_id = create_contract(&pool, workspace_id).await;

        let adjustment = validate_new_adjustment(NewAdjustment {
            kind: AdjustmentKind::Debit,
            amount_minor: 5_000,
            currency_code: "EUR".to_string(),
            effective_on: NaiveDate::from_ymd_opt(2027, 3, 15).unwrap(),
            reason: "Late payment fee".to_string(),
        })
        .unwrap();

        let result = create(&pool, contract_id, workspace_id, &adjustment).await;
        let Err(CreateAdjustmentError::Validation(errors)) = result else {
            panic!("expected a Validation error, got {result:?}");
        };
        assert!(errors
            .iter()
            .any(|e| e.field == "currencyCode" && e.code == "must_match_contract_currency"));
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn create_rejects_an_effective_on_before_the_contracts_starts_on() {
        let pool = test_pool().await;
        let workspace_id = create_workspace(&pool).await;
        // create_contract's contract always starts 2027-01-01.
        let contract_id = create_contract(&pool, workspace_id).await;

        let adjustment = sample_adjustment(
            AdjustmentKind::Debit,
            5_000,
            NaiveDate::from_ymd_opt(2026, 12, 31).unwrap(),
        );
        let result = create(&pool, contract_id, workspace_id, &adjustment).await;
        let Err(CreateAdjustmentError::Validation(errors)) = result else {
            panic!("expected a Validation error, got {result:?}");
        };
        assert!(errors
            .iter()
            .any(|e| e.field == "effectiveOn" && e.code == "before_contract_start"));
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn list_for_contract_is_isolated_by_workspace() {
        let pool = test_pool().await;
        let workspace_a = create_workspace(&pool).await;
        let workspace_b = create_workspace(&pool).await;
        let contract_id = create_contract(&pool, workspace_a).await;
        create(
            &pool,
            contract_id,
            workspace_a,
            &sample_adjustment(
                AdjustmentKind::Debit,
                5_000,
                NaiveDate::from_ymd_opt(2027, 3, 15).unwrap(),
            ),
        )
        .await
        .unwrap();

        let listed = list_for_contract(&pool, contract_id, workspace_b)
            .await
            .unwrap();
        assert!(listed.is_empty());
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn multiple_adjustments_are_ordered_by_effective_date() {
        let pool = test_pool().await;
        let workspace_id = create_workspace(&pool).await;
        let contract_id = create_contract(&pool, workspace_id).await;

        create(
            &pool,
            contract_id,
            workspace_id,
            &sample_adjustment(
                AdjustmentKind::Debit,
                5_000,
                NaiveDate::from_ymd_opt(2027, 6, 1).unwrap(),
            ),
        )
        .await
        .unwrap();
        create(
            &pool,
            contract_id,
            workspace_id,
            &sample_adjustment(
                AdjustmentKind::Credit,
                2_000,
                NaiveDate::from_ymd_opt(2027, 3, 1).unwrap(),
            ),
        )
        .await
        .unwrap();

        let listed = list_for_contract(&pool, contract_id, workspace_id)
            .await
            .unwrap();
        assert_eq!(listed.len(), 2);
        assert_eq!(
            listed[0].effective_on,
            NaiveDate::from_ymd_opt(2027, 3, 1).unwrap()
        );
        assert_eq!(
            listed[1].effective_on,
            NaiveDate::from_ymd_opt(2027, 6, 1).unwrap()
        );
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn edit_planned_updates_a_not_yet_effective_adjustment_in_place() {
        let pool = test_pool().await;
        let workspace_id = create_workspace(&pool).await;
        let today = Utc::now().date_naive();
        let contract_id =
            create_contract_starting(&pool, workspace_id, today - chrono::Duration::days(60)).await;
        let future = today + chrono::Duration::days(10);

        let created = create(
            &pool,
            contract_id,
            workspace_id,
            &sample_adjustment(AdjustmentKind::Debit, 5_000, future),
        )
        .await
        .unwrap();

        let new_effective_on = future + chrono::Duration::days(5);
        let new_terms = sample_adjustment(AdjustmentKind::Credit, 2_000, new_effective_on);
        let updated = edit_planned(&pool, created.id, workspace_id, contract_id, &new_terms)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(updated.kind, "credit");
        assert_eq!(updated.amount_minor, 2_000);
        assert_eq!(updated.effective_on, new_effective_on);
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn edit_planned_rejects_an_already_effective_adjustment() {
        let pool = test_pool().await;
        let workspace_id = create_workspace(&pool).await;
        let today = Utc::now().date_naive();
        let contract_id =
            create_contract_starting(&pool, workspace_id, today - chrono::Duration::days(60)).await;

        let created = create(
            &pool,
            contract_id,
            workspace_id,
            &sample_adjustment(AdjustmentKind::Debit, 5_000, today),
        )
        .await
        .unwrap();

        let new_terms = sample_adjustment(AdjustmentKind::Debit, 6_000, today);
        let result = edit_planned(&pool, created.id, workspace_id, contract_id, &new_terms).await;
        assert!(matches!(
            result,
            Err(EditPlannedAdjustmentError::AlreadyEffective)
        ));
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn edit_planned_rejects_backdating_into_already_effective() {
        let pool = test_pool().await;
        let workspace_id = create_workspace(&pool).await;
        let today = Utc::now().date_naive();
        let contract_id =
            create_contract_starting(&pool, workspace_id, today - chrono::Duration::days(60)).await;
        let future = today + chrono::Duration::days(10);

        let created = create(
            &pool,
            contract_id,
            workspace_id,
            &sample_adjustment(AdjustmentKind::Debit, 5_000, future),
        )
        .await
        .unwrap();

        let new_terms = sample_adjustment(AdjustmentKind::Debit, 5_000, today);
        let result = edit_planned(&pool, created.id, workspace_id, contract_id, &new_terms).await;
        assert!(matches!(
            result,
            Err(EditPlannedAdjustmentError::AlreadyEffective)
        ));
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn edit_planned_returns_none_for_a_missing_adjustment() {
        let pool = test_pool().await;
        let workspace_id = create_workspace(&pool).await;
        let contract_id = create_contract(&pool, workspace_id).await;
        let new_terms = sample_adjustment(
            AdjustmentKind::Debit,
            5_000,
            NaiveDate::from_ymd_opt(2027, 6, 1).unwrap(),
        );
        let result = edit_planned(&pool, Uuid::new_v4(), workspace_id, contract_id, &new_terms)
            .await
            .unwrap();
        assert!(result.is_none());
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn delete_planned_removes_a_not_yet_effective_adjustment() {
        let pool = test_pool().await;
        let workspace_id = create_workspace(&pool).await;
        let today = Utc::now().date_naive();
        let contract_id =
            create_contract_starting(&pool, workspace_id, today - chrono::Duration::days(60)).await;
        let future = today + chrono::Duration::days(10);

        let created = create(
            &pool,
            contract_id,
            workspace_id,
            &sample_adjustment(AdjustmentKind::Debit, 5_000, future),
        )
        .await
        .unwrap();

        let deleted = delete_planned(&pool, created.id, workspace_id, contract_id)
            .await
            .unwrap();
        assert!(deleted.is_some());

        let listed = list_for_contract(&pool, contract_id, workspace_id)
            .await
            .unwrap();
        assert!(listed.is_empty());
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn delete_planned_rejects_an_already_effective_adjustment() {
        let pool = test_pool().await;
        let workspace_id = create_workspace(&pool).await;
        let today = Utc::now().date_naive();
        let contract_id =
            create_contract_starting(&pool, workspace_id, today - chrono::Duration::days(60)).await;

        let created = create(
            &pool,
            contract_id,
            workspace_id,
            &sample_adjustment(AdjustmentKind::Debit, 5_000, today),
        )
        .await
        .unwrap();

        let result = delete_planned(&pool, created.id, workspace_id, contract_id).await;
        assert!(matches!(
            result,
            Err(DeletePlannedAdjustmentError::AlreadyEffective)
        ));
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn delete_planned_returns_none_for_a_missing_adjustment() {
        let pool = test_pool().await;
        let workspace_id = create_workspace(&pool).await;
        let contract_id = create_contract(&pool, workspace_id).await;
        let result = delete_planned(&pool, Uuid::new_v4(), workspace_id, contract_id)
            .await
            .unwrap();
        assert!(result.is_none());
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn edit_and_delete_planned_are_isolated_by_workspace() {
        let pool = test_pool().await;
        let workspace_a = create_workspace(&pool).await;
        let workspace_b = create_workspace(&pool).await;
        let today = Utc::now().date_naive();
        let contract_id =
            create_contract_starting(&pool, workspace_a, today - chrono::Duration::days(60)).await;
        let future = today + chrono::Duration::days(10);

        let created = create(
            &pool,
            contract_id,
            workspace_a,
            &sample_adjustment(AdjustmentKind::Debit, 5_000, future),
        )
        .await
        .unwrap();

        let new_terms = sample_adjustment(AdjustmentKind::Debit, 6_000, future);
        let edit_result = edit_planned(&pool, created.id, workspace_b, contract_id, &new_terms)
            .await
            .unwrap();
        assert!(edit_result.is_none());

        let delete_result = delete_planned(&pool, created.id, workspace_b, contract_id)
            .await
            .unwrap();
        assert!(delete_result.is_none());
    }
}
