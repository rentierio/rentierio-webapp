//! Recurring charge persistence.
//!
//! Every function here takes `workspace_id` explicitly and constrains
//! every query on it — see `.agents/architecture.md`'s workspace-isolation
//! rule. [`supersede`] and [`end`] additionally constrain on `contract_id`,
//! so a charge id from a different contract (even within the same
//! workspace) never matches.
//!
//! [`create`] and [`supersede`] never overwrite an existing version's
//! terms in place — see `domain::recurring_charge`'s module doc comment
//! for why. Non-overlapping effective periods for the same charge
//! definition (same `contract_id`, category, and `custom_label`) are
//! enforced by `recurring_charges_no_overlapping_effective_period`, a
//! PostgreSQL exclusion constraint, not just the application-level checks
//! in [`supersede`].

use chrono::{DateTime, NaiveDate, Utc};
use domain::recurring_charge::{ValidatedRecurringCharge, ValidatedRecurringChargeVersion};
use domain::validation::FieldError;
use sqlx::FromRow;
use uuid::Uuid;

use crate::PgPool;

#[derive(Debug, Clone, FromRow)]
pub struct RecurringCharge {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub contract_id: Uuid,
    pub category: String,
    pub custom_label: Option<String>,
    pub amount_minor: i64,
    pub currency_code: String,
    pub valid_from: NaiveDate,
    pub valid_to: Option<NaiveDate>,
    pub due_day: i32,
    pub participates_in_settlement: bool,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

const CHARGE_COLUMNS: &str = "id, workspace_id, contract_id, category, custom_label, amount_minor, \
     currency_code, valid_from, valid_to, due_day, participates_in_settlement, created_at, updated_at";

const CONTRACT_FK_CONSTRAINT: &str = "recurring_charges_contract_id_workspace_id_fkey";
const NO_OVERLAP_CONSTRAINT: &str = "recurring_charges_no_overlapping_effective_period";

fn violates(err: &sqlx::Error, constraint: &str) -> bool {
    matches!(err, sqlx::Error::Database(db_err) if db_err.constraint() == Some(constraint))
}

/// Locks the parent contract row `FOR SHARE` and returns its `(status,
/// currency_code, starts_on)`, or `None` if it doesn't exist in this
/// workspace. Shared by [`create`] and [`supersede`] — both insert a new
/// row, so both need the same cancelled/currency guard (see
/// `domain::recurring_charge::validate_charge_currency_matches_contract`)
/// against the row locked inside their own transaction, not a stale read
/// from before it started. Always acquired *before* locking any
/// `recurring_charges` row, mirroring [`create`]'s contract-then-charge
/// order and the property-then-unit order
/// `rental_contracts::lock_and_check_unit_and_property` documents, so no
/// combination of contract and charge operations can deadlock on
/// opposite lock orders.
async fn lock_and_check_contract(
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

// ---------------------------------------------------------------------
// Create
// ---------------------------------------------------------------------

#[derive(Debug, thiserror::Error)]
pub enum CreateChargeError {
    #[error("contract not found in workspace")]
    ContractNotFound,
    /// A cancelled contract represents a tenancy that never started (see
    /// `domain::rental_contract`/`rental_contracts::cancel`'s doc
    /// comment) — it can never owe rent or any other charge, so it must
    /// not be able to receive new ones either.
    #[error("contract is cancelled and cannot receive new charges")]
    ContractCancelled,
    /// The charge's `currencyCode` doesn't match its contract's, or its
    /// `validFrom` is before the contract's own `startsOn` — see
    /// `domain::recurring_charge::validate_charge_currency_matches_contract`/
    /// `validate_new_charge_starts_on_or_after_contract`.
    #[error("one or more fields are invalid for this contract")]
    Validation(Vec<FieldError>),
    #[error("effective period conflicts with another version of the same charge")]
    PeriodConflict,
    #[error(transparent)]
    Database(#[from] sqlx::Error),
}

/// Creates a charge version — a definition's first version, or a
/// backfilled/future version whose period does not overlap any existing
/// version of the same definition (same `contract_id`, category, and
/// `custom_label`), enforced by
/// `recurring_charges_no_overlapping_effective_period`. The contract is
/// locked `FOR SHARE` ([`lock_and_check_contract`]) and checked
/// explicitly rather than relying only on the `(contract_id,
/// workspace_id)` composite foreign key: a `contract_id` that does not
/// exist in this workspace still maps to
/// [`CreateChargeError::ContractNotFound`] (the same cross-workspace-safe
/// 404, never a 403, every other resource in this codebase returns), but
/// a contract that exists and is `cancelled` — a tenancy that never
/// started — is rejected too ([`CreateChargeError::ContractCancelled`]),
/// and one whose currency doesn't match, or whose `startsOn` is after
/// this charge's `validFrom`, is rejected as
/// [`CreateChargeError::Validation`] — none of which the foreign key
/// alone can express. A `confirmed` or `terminated` contract may still
/// receive charges (including a backfilled one covering the period
/// before termination).
///
/// Also deletes every `monthly_obligations` row for this contract from
/// the new charge's `validFrom` month onward, in the same transaction —
/// a period in that range may already have obligations generated without
/// this charge in the mix (e.g. a rent-fallback row this new charge now
/// covers, or simply a different total once this charge is included), so
/// those rows are now wrong the same way `rental_contracts::terminate`/
/// `update` describes for a contract-level change. Earlier periods are
/// unaffected, since this charge cannot retroactively cover a month
/// before its own `validFrom`.
pub async fn create(
    pool: &PgPool,
    workspace_id: Uuid,
    charge: &ValidatedRecurringCharge,
) -> Result<RecurringCharge, CreateChargeError> {
    let mut tx = pool.begin().await?;

    let contract = lock_and_check_contract(&mut tx, charge.contract_id, workspace_id).await?;
    let Some((status, contract_currency_code, contract_starts_on)) = contract else {
        return Err(CreateChargeError::ContractNotFound);
    };
    if status == "cancelled" {
        return Err(CreateChargeError::ContractCancelled);
    }

    let mut errors = Vec::new();
    if let Err(currency_errors) =
        domain::recurring_charge::validate_charge_currency_matches_contract(
            &contract_currency_code,
            &charge.currency_code,
        )
    {
        errors.extend(currency_errors);
    }
    if let Err(start_errors) =
        domain::recurring_charge::validate_new_charge_starts_on_or_after_contract(
            contract_starts_on,
            charge.valid_from,
        )
    {
        errors.extend(start_errors);
    }
    if let Err(period_errors) = domain::recurring_charge::validate_valid_from_is_period_start(
        contract_starts_on,
        charge.valid_from,
    ) {
        errors.extend(period_errors);
    }
    if let Some(valid_to) = charge.valid_to {
        if let Err(period_errors) =
            domain::recurring_charge::validate_valid_to_is_period_end(contract_starts_on, valid_to)
        {
            errors.extend(period_errors);
        }
    }
    if !errors.is_empty() {
        return Err(CreateChargeError::Validation(errors));
    }

    let created = sqlx::query_as::<_, RecurringCharge>(&format!(
        "INSERT INTO recurring_charges
             (workspace_id, contract_id, category, custom_label, amount_minor, currency_code,
              valid_from, valid_to, due_day, participates_in_settlement)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)
         RETURNING {CHARGE_COLUMNS}"
    ))
    .bind(workspace_id)
    .bind(charge.contract_id)
    .bind(charge.category.as_str())
    .bind(&charge.custom_label)
    .bind(charge.amount_minor)
    .bind(&charge.currency_code)
    .bind(charge.valid_from)
    .bind(charge.valid_to)
    .bind(charge.due_day)
    .bind(charge.participates_in_settlement)
    .fetch_one(&mut *tx)
    .await
    .map_err(|err| {
        if violates(&err, CONTRACT_FK_CONSTRAINT) {
            CreateChargeError::ContractNotFound
        } else if violates(&err, NO_OVERLAP_CONSTRAINT) {
            CreateChargeError::PeriodConflict
        } else {
            CreateChargeError::Database(err)
        }
    })?;

    sqlx::query(
        "DELETE FROM monthly_obligations
         WHERE contract_id = $1 AND workspace_id = $2
           AND period_start >= date_trunc('month', $3::date)::date",
    )
    .bind(charge.contract_id)
    .bind(workspace_id)
    .bind(charge.valid_from)
    .execute(&mut *tx)
    .await?;

    tx.commit().await?;
    Ok(created)
}

// ---------------------------------------------------------------------
// Reads
// ---------------------------------------------------------------------

/// Every charge version (every category, every historical and currently
/// open version) for a contract — ordered so every version of the same
/// definition (category, then `custom_label`) groups together, oldest
/// first, with `id` as a final tiebreak so the order is total and
/// deterministic even for two `custom` charges sharing a `valid_from`
/// (`category`/`valid_from` alone tie in that case). Filtering "current
/// vs. historical" is left to the caller: unlike rental contracts, there
/// is no PR 2.2 consumer yet that needs that split server-side.
pub async fn list_for_contract(
    pool: &PgPool,
    contract_id: Uuid,
    workspace_id: Uuid,
) -> Result<Vec<RecurringCharge>, sqlx::Error> {
    sqlx::query_as::<_, RecurringCharge>(&format!(
        "SELECT {CHARGE_COLUMNS} FROM recurring_charges
         WHERE contract_id = $1 AND workspace_id = $2
         ORDER BY category, custom_label, valid_from, id"
    ))
    .bind(contract_id)
    .bind(workspace_id)
    .fetch_all(pool)
    .await
}

// ---------------------------------------------------------------------
// Supersede — the "update" operation (never overwrites, always versions)
// ---------------------------------------------------------------------

#[derive(Debug, thiserror::Error)]
pub enum SupersedeChargeError {
    /// Same rule as [`CreateChargeError::ContractCancelled`] — `supersede`
    /// also inserts a brand-new row, so it needs the identical guard.
    #[error("contract is cancelled and cannot receive new charges")]
    ContractCancelled,
    #[error("charge is not the currently open version")]
    InvalidTransition,
    #[error("one or more fields are invalid for this supersession")]
    Validation(Vec<FieldError>),
    #[error("effective period conflicts with another version of the same charge")]
    PeriodConflict,
    #[error(transparent)]
    Database(#[from] sqlx::Error),
}

/// Supersedes the currently open version of a charge definition with a new
/// one: locks the parent contract ([`lock_and_check_contract`] — the same
/// cancelled/currency guard [`create`] applies, since this also inserts a
/// brand-new row), locks and verifies the existing row (must belong to
/// this `contract_id`/`workspace_id` and still be open, i.e. `valid_to IS
/// NULL`), closes it the day before `new_terms.valid_from`, and inserts a
/// new row carrying the *same* identity (`contract_id`/category/
/// `custom_label`) with the new terms — all in one transaction, so a
/// reader never observes a moment with zero or two open versions of the
/// same definition. `new_terms.valid_from` must be strictly after the
/// existing version's `valid_from`
/// (`domain::recurring_charge::validate_supersession`), so the version
/// being replaced always keeps at least one effective day rather than
/// being backdated over entirely. Returns `Ok(None)` if no such charge
/// exists for this contract in this workspace — including when the
/// contract itself doesn't exist, since the API layer is expected to have
/// already resolved it (see `api::recurring_charges::routes
/// ::require_contract`) before ever calling this function; the contract
/// lock here exists only to catch cancellation/currency, not existence.
///
/// Also deletes every `monthly_obligations` row for this contract from
/// `new_terms.valid_from`'s month onward, in the same transaction — any
/// period from that month on was priced using the version being replaced
/// and is now wrong (same reasoning as [`create`]'s doc comment). Periods
/// before that month keep the closed version's terms unchanged, so
/// obligations already generated for them stay correct.
pub async fn supersede(
    pool: &PgPool,
    id: Uuid,
    workspace_id: Uuid,
    contract_id: Uuid,
    new_terms: &ValidatedRecurringChargeVersion,
) -> Result<Option<(RecurringCharge, RecurringCharge)>, SupersedeChargeError> {
    let mut tx = pool.begin().await?;

    if let Some((status, contract_currency_code, contract_starts_on)) =
        lock_and_check_contract(&mut tx, contract_id, workspace_id).await?
    {
        if status == "cancelled" {
            return Err(SupersedeChargeError::ContractCancelled);
        }
        if let Err(errors) = domain::recurring_charge::validate_charge_currency_matches_contract(
            &contract_currency_code,
            &new_terms.currency_code,
        ) {
            return Err(SupersedeChargeError::Validation(errors));
        }
        if let Err(errors) = domain::recurring_charge::validate_valid_from_is_period_start(
            contract_starts_on,
            new_terms.valid_from,
        ) {
            return Err(SupersedeChargeError::Validation(errors));
        }
        if let Some(valid_to) = new_terms.valid_to {
            if let Err(errors) = domain::recurring_charge::validate_valid_to_is_period_end(
                contract_starts_on,
                valid_to,
            ) {
                return Err(SupersedeChargeError::Validation(errors));
            }
        }
    }

    let existing = sqlx::query_as::<_, RecurringCharge>(&format!(
        "SELECT {CHARGE_COLUMNS} FROM recurring_charges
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
    if existing.valid_to.is_some() {
        return Err(SupersedeChargeError::InvalidTransition);
    }

    domain::recurring_charge::validate_supersession(existing.valid_from, new_terms.valid_from)
        .map_err(SupersedeChargeError::Validation)?;

    // NaiveDate::MIN is far below any realistic valid_from, so this never
    // actually underflows in practice; pred_opt()'s Option is handled
    // explicitly anyway rather than assumed away with an unwrap.
    let Some(closed_valid_to) = new_terms.valid_from.pred_opt() else {
        return Err(SupersedeChargeError::Validation(vec![FieldError::new(
            "validFrom",
            "out_of_range",
            "validFrom is too early to supersede an existing version.",
        )]));
    };

    let previous = sqlx::query_as::<_, RecurringCharge>(&format!(
        "UPDATE recurring_charges SET valid_to = $1, updated_at = now()
         WHERE id = $2 AND contract_id = $3 AND workspace_id = $4
         RETURNING {CHARGE_COLUMNS}"
    ))
    .bind(closed_valid_to)
    .bind(existing.id)
    .bind(contract_id)
    .bind(workspace_id)
    .fetch_one(&mut *tx)
    .await?;

    let current = sqlx::query_as::<_, RecurringCharge>(&format!(
        "INSERT INTO recurring_charges
             (workspace_id, contract_id, category, custom_label, amount_minor, currency_code,
              valid_from, valid_to, due_day, participates_in_settlement)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)
         RETURNING {CHARGE_COLUMNS}"
    ))
    .bind(workspace_id)
    .bind(contract_id)
    .bind(&previous.category)
    .bind(&previous.custom_label)
    .bind(new_terms.amount_minor)
    .bind(&new_terms.currency_code)
    .bind(new_terms.valid_from)
    .bind(new_terms.valid_to)
    .bind(new_terms.due_day)
    .bind(new_terms.participates_in_settlement)
    .fetch_one(&mut *tx)
    .await
    .map_err(|err| {
        if violates(&err, NO_OVERLAP_CONSTRAINT) {
            SupersedeChargeError::PeriodConflict
        } else {
            SupersedeChargeError::Database(err)
        }
    })?;

    sqlx::query(
        "DELETE FROM monthly_obligations
         WHERE contract_id = $1 AND workspace_id = $2
           AND period_start >= date_trunc('month', $3::date)::date",
    )
    .bind(contract_id)
    .bind(workspace_id)
    .bind(new_terms.valid_from)
    .execute(&mut *tx)
    .await?;

    tx.commit().await?;
    Ok(Some((previous, current)))
}

// ---------------------------------------------------------------------
// End — closes a version with no replacement
// ---------------------------------------------------------------------

#[derive(Debug, thiserror::Error)]
pub enum EndChargeError {
    #[error("charge is not the currently open version")]
    InvalidTransition,
    #[error("validTo is invalid for this charge's validFrom")]
    Validation(Vec<FieldError>),
    #[error(transparent)]
    Database(#[from] sqlx::Error),
}

/// Ends a charge definition's currently open version as of
/// `ending_valid_to`, with no replacement — the definition simply stops
/// applying from that date on. Only the currently open version
/// (`valid_to IS NULL`) can be ended; an already-closed (historical or
/// already-ended) version returns [`EndChargeError::InvalidTransition`].
/// Returns `Ok(None)` if no such charge exists for this contract in this
/// workspace. Unlike [`create`]/[`supersede`], this never checks the
/// parent contract's *status*: ending a version never inserts a new row,
/// so there is no new financial obligation for a cancelled contract to
/// improperly acquire — closing out a charge that predates a
/// since-cancelled contract is exactly the kind of cleanup this action
/// should still allow.
///
/// It still locks the contract `FOR SHARE` first ([`lock_and_check_contract`],
/// result discarded — a charge row existing already guarantees its
/// contract does too, via the composite foreign key). Without this,
/// `end` could commit between `db::monthly_obligations::generate_for_period`
/// reading this charge's still-open `valid_to` and that same transaction
/// completing, letting a freshly generated obligation price a charge that
/// closed moments earlier. The `FOR SHARE` lock blocks behind
/// `generate_for_period`'s exclusive `FOR UPDATE` lock on the same
/// contract, so the two can never interleave — the same contract-first
/// lock ordering [`create`]/[`supersede`] already use.
///
/// Also deletes every `monthly_obligations` row for this contract from
/// `ending_valid_to`'s month onward, in the same transaction — that month
/// needs re-proration to the now-shorter coverage (and possibly a new
/// rent-fallback row for the days this charge no longer covers), and
/// every later month no longer includes this charge at all. Same
/// reasoning as [`create`]/[`supersede`]'s doc comments.
pub async fn end(
    pool: &PgPool,
    id: Uuid,
    workspace_id: Uuid,
    contract_id: Uuid,
    ending_valid_to: NaiveDate,
) -> Result<Option<RecurringCharge>, EndChargeError> {
    let mut tx = pool.begin().await?;

    let contract = lock_and_check_contract(&mut tx, contract_id, workspace_id).await?;

    let existing = sqlx::query_as::<_, RecurringCharge>(&format!(
        "SELECT {CHARGE_COLUMNS} FROM recurring_charges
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
    if existing.valid_to.is_some() {
        return Err(EndChargeError::InvalidTransition);
    }

    // `existing` was just found under this exact `(contract_id,
    // workspace_id)` pair (via the query above), so — per the composite
    // foreign key `lock_and_check_contract`'s own doc comment describes —
    // `contract` looked up with that identical pair must be `Some` too;
    // this could only be `None` if the two queries disagreed on
    // `(contract_id, workspace_id)`, which they don't.
    let (_, _, contract_starts_on) = contract
        .expect("a recurring charge's contract always exists for the same (contract_id, workspace_id) pair the charge itself matched");

    let mut errors = Vec::new();
    if let Err(end_errors) =
        domain::recurring_charge::validate_charge_end(existing.valid_from, ending_valid_to)
    {
        errors.extend(end_errors);
    }
    if let Err(period_errors) = domain::recurring_charge::validate_valid_to_is_period_end(
        contract_starts_on,
        ending_valid_to,
    ) {
        errors.extend(period_errors);
    }
    if !errors.is_empty() {
        return Err(EndChargeError::Validation(errors));
    }

    let updated = sqlx::query_as::<_, RecurringCharge>(&format!(
        "UPDATE recurring_charges SET valid_to = $1, updated_at = now()
         WHERE id = $2 AND contract_id = $3 AND workspace_id = $4
         RETURNING {CHARGE_COLUMNS}"
    ))
    .bind(ending_valid_to)
    .bind(existing.id)
    .bind(contract_id)
    .bind(workspace_id)
    .fetch_one(&mut *tx)
    .await?;

    sqlx::query(
        "DELETE FROM monthly_obligations
         WHERE contract_id = $1 AND workspace_id = $2
           AND period_start >= date_trunc('month', $3::date)::date",
    )
    .bind(contract_id)
    .bind(workspace_id)
    .bind(ending_valid_to)
    .execute(&mut *tx)
    .await?;

    tx.commit().await?;
    Ok(Some(updated))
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

    fn sample_charge(
        contract_id: Uuid,
        category: &str,
        custom_label: Option<&str>,
        amount_minor: i64,
        valid_from: NaiveDate,
        valid_to: Option<NaiveDate>,
    ) -> ValidatedRecurringCharge {
        validate_new_recurring_charge(NewRecurringCharge {
            contract_id,
            category: category.to_string(),
            custom_label: custom_label.map(str::to_string),
            amount_minor,
            currency_code: "CZK".to_string(),
            valid_from,
            valid_to,
            due_day: 15,
            participates_in_settlement: category != "rent",
        })
        .unwrap()
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn creates_and_lists_a_charge_for_a_contract() {
        let pool = test_pool().await;
        let workspace_id = create_workspace(&pool).await;
        let contract_id = create_contract(&pool, workspace_id).await;

        let charge = sample_charge(
            contract_id,
            "water",
            None,
            25_000,
            NaiveDate::from_ymd_opt(2027, 1, 1).unwrap(),
            None,
        );
        let created = create(&pool, workspace_id, &charge).await.unwrap();
        assert_eq!(created.contract_id, contract_id);
        assert_eq!(created.category, "water");
        assert_eq!(created.amount_minor, 25_000);
        assert!(created.valid_to.is_none());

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

        let charge = sample_charge(
            contract_id,
            "water",
            None,
            25_000,
            NaiveDate::from_ymd_opt(2027, 1, 1).unwrap(),
            None,
        );
        // Same contract id, but scoped to the wrong workspace: the FK
        // (contract_id, workspace_id) cannot match any row.
        let result = create(&pool, workspace_b, &charge).await;
        assert!(matches!(result, Err(CreateChargeError::ContractNotFound)));
    }

    /// A cancelled contract represents a tenancy that never started, so
    /// it must never be able to receive a new charge either — the
    /// `(contract_id, workspace_id)` foreign key alone can't express
    /// this, since the row still exists.
    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn create_rejects_a_cancelled_contract() {
        let pool = test_pool().await;
        let workspace_id = create_workspace(&pool).await;
        let contract_id = create_contract(&pool, workspace_id).await;
        crate::rental_contracts::cancel(&pool, contract_id, workspace_id)
            .await
            .unwrap();

        let charge = sample_charge(
            contract_id,
            "water",
            None,
            25_000,
            NaiveDate::from_ymd_opt(2027, 1, 1).unwrap(),
            None,
        );
        let result = create(&pool, workspace_id, &charge).await;
        assert!(matches!(result, Err(CreateChargeError::ContractCancelled)));
    }

    /// A `terminated` contract did occupy its unit for some real period,
    /// unlike a cancelled one, so it must still be able to receive a
    /// charge — e.g. a water charge backfilled for the months before
    /// termination.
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

        let charge = sample_charge(
            contract_id,
            "water",
            None,
            25_000,
            NaiveDate::from_ymd_opt(2027, 1, 1).unwrap(),
            None,
        );
        assert!(create(&pool, workspace_id, &charge).await.is_ok());
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn create_rejects_a_currency_mismatch_with_the_contract() {
        let pool = test_pool().await;
        let workspace_id = create_workspace(&pool).await;
        // create_contract's contract always uses CZK.
        let contract_id = create_contract(&pool, workspace_id).await;

        let charge = validate_new_recurring_charge(NewRecurringCharge {
            contract_id,
            category: "water".to_string(),
            custom_label: None,
            amount_minor: 25_000,
            currency_code: "EUR".to_string(),
            valid_from: NaiveDate::from_ymd_opt(2027, 1, 1).unwrap(),
            valid_to: None,
            due_day: 15,
            participates_in_settlement: true,
        })
        .unwrap();

        let result = create(&pool, workspace_id, &charge).await;
        let Err(CreateChargeError::Validation(errors)) = result else {
            panic!("expected a Validation error, got {result:?}");
        };
        assert!(errors
            .iter()
            .any(|e| e.field == "currencyCode" && e.code == "must_match_contract_currency"));
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn create_rejects_a_valid_from_before_the_contracts_starts_on() {
        let pool = test_pool().await;
        let workspace_id = create_workspace(&pool).await;
        // create_contract's contract always starts 2027-01-01.
        let contract_id = create_contract(&pool, workspace_id).await;

        let charge = sample_charge(
            contract_id,
            "water",
            None,
            25_000,
            NaiveDate::from_ymd_opt(2026, 12, 31).unwrap(),
            None,
        );

        let result = create(&pool, workspace_id, &charge).await;
        let Err(CreateChargeError::Validation(errors)) = result else {
            panic!("expected a Validation error, got {result:?}");
        };
        assert!(errors
            .iter()
            .any(|e| e.field == "validFrom" && e.code == "before_contract_start"));
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn create_rejects_a_valid_from_that_is_not_a_period_start() {
        let pool = test_pool().await;
        let workspace_id = create_workspace(&pool).await;
        // create_contract's contract always starts 2027-01-01 (a day-1
        // anchor), so only the 1st of a month is a period start.
        let contract_id = create_contract(&pool, workspace_id).await;

        let charge = sample_charge(
            contract_id,
            "water",
            None,
            25_000,
            NaiveDate::from_ymd_opt(2027, 3, 15).unwrap(),
            None,
        );

        let result = create(&pool, workspace_id, &charge).await;
        let Err(CreateChargeError::Validation(errors)) = result else {
            panic!("expected a Validation error, got {result:?}");
        };
        assert!(errors
            .iter()
            .any(|e| e.field == "validFrom" && e.code == "not_period_start"));
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn create_rejects_a_valid_to_that_is_not_a_period_end() {
        let pool = test_pool().await;
        let workspace_id = create_workspace(&pool).await;
        let contract_id = create_contract(&pool, workspace_id).await;

        let charge = sample_charge(
            contract_id,
            "water",
            None,
            25_000,
            NaiveDate::from_ymd_opt(2027, 1, 1).unwrap(),
            Some(NaiveDate::from_ymd_opt(2027, 3, 10).unwrap()),
        );

        let result = create(&pool, workspace_id, &charge).await;
        let Err(CreateChargeError::Validation(errors)) = result else {
            panic!("expected a Validation error, got {result:?}");
        };
        assert!(errors
            .iter()
            .any(|e| e.field == "validTo" && e.code == "not_period_end"));
    }

    /// `custom_label` matching for the overlap constraint is
    /// case-insensitive: 'Parking' and 'parking' are the same
    /// definition, not two independent ones that could double-charge the
    /// same thing.
    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn create_rejects_a_case_insensitive_duplicate_custom_label() {
        let pool = test_pool().await;
        let workspace_id = create_workspace(&pool).await;
        let contract_id = create_contract(&pool, workspace_id).await;

        create(
            &pool,
            workspace_id,
            &sample_charge(
                contract_id,
                "custom",
                Some("Parking"),
                5_000,
                NaiveDate::from_ymd_opt(2027, 1, 1).unwrap(),
                None,
            ),
        )
        .await
        .unwrap();

        let overlapping = sample_charge(
            contract_id,
            "custom",
            Some("parking"),
            6_000,
            NaiveDate::from_ymd_opt(2027, 6, 1).unwrap(),
            None,
        );
        let result = create(&pool, workspace_id, &overlapping).await;
        assert!(matches!(result, Err(CreateChargeError::PeriodConflict)));
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn create_rejects_overlapping_versions_of_the_same_definition() {
        let pool = test_pool().await;
        let workspace_id = create_workspace(&pool).await;
        let contract_id = create_contract(&pool, workspace_id).await;

        let first = sample_charge(
            contract_id,
            "water",
            None,
            25_000,
            NaiveDate::from_ymd_opt(2027, 1, 1).unwrap(),
            None,
        );
        create(&pool, workspace_id, &first).await.unwrap();

        let overlapping = sample_charge(
            contract_id,
            "water",
            None,
            27_000,
            NaiveDate::from_ymd_opt(2027, 6, 1).unwrap(),
            None,
        );
        let result = create(&pool, workspace_id, &overlapping).await;
        assert!(matches!(result, Err(CreateChargeError::PeriodConflict)));
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn create_allows_different_categories_and_different_custom_labels_to_overlap() {
        let pool = test_pool().await;
        let workspace_id = create_workspace(&pool).await;
        let contract_id = create_contract(&pool, workspace_id).await;
        let starts_on = NaiveDate::from_ymd_opt(2027, 1, 1).unwrap();

        create(
            &pool,
            workspace_id,
            &sample_charge(contract_id, "water", None, 25_000, starts_on, None),
        )
        .await
        .unwrap();
        create(
            &pool,
            workspace_id,
            &sample_charge(contract_id, "electricity", None, 30_000, starts_on, None),
        )
        .await
        .unwrap();
        create(
            &pool,
            workspace_id,
            &sample_charge(
                contract_id,
                "custom",
                Some("Parking"),
                5_000,
                starts_on,
                None,
            ),
        )
        .await
        .unwrap();
        create(
            &pool,
            workspace_id,
            &sample_charge(
                contract_id,
                "custom",
                Some("Pet fee"),
                3_000,
                starts_on,
                None,
            ),
        )
        .await
        .unwrap();

        let listed = list_for_contract(&pool, contract_id, workspace_id)
            .await
            .unwrap();
        assert_eq!(listed.len(), 4);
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
            workspace_a,
            &sample_charge(
                contract_id,
                "water",
                None,
                25_000,
                NaiveDate::from_ymd_opt(2027, 1, 1).unwrap(),
                None,
            ),
        )
        .await
        .unwrap();

        let from_other_workspace = list_for_contract(&pool, contract_id, workspace_b)
            .await
            .unwrap();
        assert!(from_other_workspace.is_empty());
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn supersede_closes_the_old_version_and_opens_a_new_one() {
        let pool = test_pool().await;
        let workspace_id = create_workspace(&pool).await;
        let contract_id = create_contract(&pool, workspace_id).await;

        let original = create(
            &pool,
            workspace_id,
            &sample_charge(
                contract_id,
                "water",
                None,
                25_000,
                NaiveDate::from_ymd_opt(2027, 1, 1).unwrap(),
                None,
            ),
        )
        .await
        .unwrap();

        let new_terms = domain::recurring_charge::validate_new_recurring_charge_version(
            domain::recurring_charge::NewRecurringChargeVersion {
                amount_minor: 27_500,
                currency_code: "CZK".to_string(),
                valid_from: NaiveDate::from_ymd_opt(2027, 7, 1).unwrap(),
                valid_to: None,
                due_day: 15,
                participates_in_settlement: true,
            },
        )
        .unwrap();

        let (previous, current) =
            supersede(&pool, original.id, workspace_id, contract_id, &new_terms)
                .await
                .unwrap()
                .unwrap();

        assert_eq!(previous.id, original.id);
        assert_eq!(
            previous.valid_to,
            Some(NaiveDate::from_ymd_opt(2027, 6, 30).unwrap())
        );
        assert_ne!(current.id, original.id);
        assert_eq!(current.category, "water");
        assert_eq!(current.amount_minor, 27_500);
        assert_eq!(
            current.valid_from,
            NaiveDate::from_ymd_opt(2027, 7, 1).unwrap()
        );
        assert!(current.valid_to.is_none());

        let listed = list_for_contract(&pool, contract_id, workspace_id)
            .await
            .unwrap();
        assert_eq!(listed.len(), 2, "history is preserved, not overwritten");
    }

    /// Superseding a `custom` charge must propagate its identity
    /// (category *and* `custom_label`) to the new version, not just
    /// `category` — this is the one path where a wrong bind in
    /// `supersede`'s insert would actually be visible.
    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn supersede_propagates_a_custom_charges_identity() {
        let pool = test_pool().await;
        let workspace_id = create_workspace(&pool).await;
        let contract_id = create_contract(&pool, workspace_id).await;

        let original = create(
            &pool,
            workspace_id,
            &sample_charge(
                contract_id,
                "custom",
                Some("Parking"),
                5_000,
                NaiveDate::from_ymd_opt(2027, 1, 1).unwrap(),
                None,
            ),
        )
        .await
        .unwrap();

        let new_terms = domain::recurring_charge::validate_new_recurring_charge_version(
            domain::recurring_charge::NewRecurringChargeVersion {
                amount_minor: 6_000,
                currency_code: "CZK".to_string(),
                valid_from: NaiveDate::from_ymd_opt(2027, 7, 1).unwrap(),
                valid_to: None,
                due_day: 15,
                participates_in_settlement: false,
            },
        )
        .unwrap();

        let (previous, current) =
            supersede(&pool, original.id, workspace_id, contract_id, &new_terms)
                .await
                .unwrap()
                .unwrap();

        assert_eq!(previous.category, "custom");
        assert_eq!(previous.custom_label, Some("Parking".to_string()));
        assert_eq!(current.category, "custom");
        assert_eq!(current.custom_label, Some("Parking".to_string()));
        assert_eq!(current.amount_minor, 6_000);
    }

    /// The previous round's cancelled-contract fix only covered `create`;
    /// `supersede` also inserts a brand-new row and needs the identical
    /// guard.
    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn supersede_rejects_a_cancelled_contract() {
        let pool = test_pool().await;
        let workspace_id = create_workspace(&pool).await;
        let contract_id = create_contract(&pool, workspace_id).await;

        let original = create(
            &pool,
            workspace_id,
            &sample_charge(
                contract_id,
                "water",
                None,
                25_000,
                NaiveDate::from_ymd_opt(2027, 1, 1).unwrap(),
                None,
            ),
        )
        .await
        .unwrap();

        crate::rental_contracts::cancel(&pool, contract_id, workspace_id)
            .await
            .unwrap();

        let new_terms = domain::recurring_charge::validate_new_recurring_charge_version(
            domain::recurring_charge::NewRecurringChargeVersion {
                amount_minor: 27_500,
                currency_code: "CZK".to_string(),
                valid_from: NaiveDate::from_ymd_opt(2027, 7, 1).unwrap(),
                valid_to: None,
                due_day: 15,
                participates_in_settlement: true,
            },
        )
        .unwrap();

        let result = supersede(&pool, original.id, workspace_id, contract_id, &new_terms).await;
        assert!(matches!(
            result,
            Err(SupersedeChargeError::ContractCancelled)
        ));

        // Nothing must have been inserted: still exactly one, still-open
        // version (the one created before cancellation).
        let listed = list_for_contract(&pool, contract_id, workspace_id)
            .await
            .unwrap();
        assert_eq!(listed.len(), 1);
        assert!(listed[0].valid_to.is_none());
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn supersede_rejects_a_currency_mismatch_with_the_contract() {
        let pool = test_pool().await;
        let workspace_id = create_workspace(&pool).await;
        // create_contract's contract always uses CZK.
        let contract_id = create_contract(&pool, workspace_id).await;

        let original = create(
            &pool,
            workspace_id,
            &sample_charge(
                contract_id,
                "water",
                None,
                25_000,
                NaiveDate::from_ymd_opt(2027, 1, 1).unwrap(),
                None,
            ),
        )
        .await
        .unwrap();

        let new_terms = domain::recurring_charge::validate_new_recurring_charge_version(
            domain::recurring_charge::NewRecurringChargeVersion {
                amount_minor: 27_500,
                currency_code: "EUR".to_string(),
                valid_from: NaiveDate::from_ymd_opt(2027, 7, 1).unwrap(),
                valid_to: None,
                due_day: 15,
                participates_in_settlement: true,
            },
        )
        .unwrap();

        let result = supersede(&pool, original.id, workspace_id, contract_id, &new_terms).await;
        let Err(SupersedeChargeError::Validation(errors)) = result else {
            panic!("expected a Validation error, got {result:?}");
        };
        assert!(errors
            .iter()
            .any(|e| e.field == "currencyCode" && e.code == "must_match_contract_currency"));
    }

    /// A `terminated` contract can still have its existing open charge
    /// superseded — terminating occupancy doesn't retroactively freeze
    /// the charges that already applied to it.
    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn supersede_allowed_on_a_terminated_contract() {
        let pool = test_pool().await;
        let workspace_id = create_workspace(&pool).await;
        let contract_id = create_contract(&pool, workspace_id).await;

        let original = create(
            &pool,
            workspace_id,
            &sample_charge(
                contract_id,
                "water",
                None,
                25_000,
                NaiveDate::from_ymd_opt(2027, 1, 1).unwrap(),
                None,
            ),
        )
        .await
        .unwrap();

        crate::rental_contracts::terminate(
            &pool,
            contract_id,
            workspace_id,
            NaiveDate::from_ymd_opt(2027, 9, 30).unwrap(),
        )
        .await
        .unwrap();

        let new_terms = domain::recurring_charge::validate_new_recurring_charge_version(
            domain::recurring_charge::NewRecurringChargeVersion {
                amount_minor: 27_500,
                currency_code: "CZK".to_string(),
                valid_from: NaiveDate::from_ymd_opt(2027, 7, 1).unwrap(),
                valid_to: None,
                due_day: 15,
                participates_in_settlement: true,
            },
        )
        .unwrap();

        assert!(
            supersede(&pool, original.id, workspace_id, contract_id, &new_terms)
                .await
                .unwrap()
                .is_some()
        );
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn supersede_rejects_a_valid_from_not_after_the_current_version() {
        let pool = test_pool().await;
        let workspace_id = create_workspace(&pool).await;
        let contract_id = create_contract(&pool, workspace_id).await;

        let original = create(
            &pool,
            workspace_id,
            &sample_charge(
                contract_id,
                "water",
                None,
                25_000,
                NaiveDate::from_ymd_opt(2027, 1, 1).unwrap(),
                None,
            ),
        )
        .await
        .unwrap();

        let new_terms = domain::recurring_charge::validate_new_recurring_charge_version(
            domain::recurring_charge::NewRecurringChargeVersion {
                amount_minor: 27_500,
                currency_code: "CZK".to_string(),
                valid_from: NaiveDate::from_ymd_opt(2027, 1, 1).unwrap(),
                valid_to: None,
                due_day: 15,
                participates_in_settlement: true,
            },
        )
        .unwrap();

        let result = supersede(&pool, original.id, workspace_id, contract_id, &new_terms).await;
        assert!(matches!(result, Err(SupersedeChargeError::Validation(_))));

        // Nothing must have changed: still exactly one, still-open version.
        let listed = list_for_contract(&pool, contract_id, workspace_id)
            .await
            .unwrap();
        assert_eq!(listed.len(), 1);
        assert!(listed[0].valid_to.is_none());
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn supersede_rejects_a_valid_from_that_is_not_a_period_start() {
        let pool = test_pool().await;
        let workspace_id = create_workspace(&pool).await;
        // create_contract's contract always starts 2027-01-01 (a day-1
        // anchor), so only the 1st of a month is a period start.
        let contract_id = create_contract(&pool, workspace_id).await;

        let original = create(
            &pool,
            workspace_id,
            &sample_charge(
                contract_id,
                "water",
                None,
                25_000,
                NaiveDate::from_ymd_opt(2027, 1, 1).unwrap(),
                None,
            ),
        )
        .await
        .unwrap();

        let new_terms = domain::recurring_charge::validate_new_recurring_charge_version(
            domain::recurring_charge::NewRecurringChargeVersion {
                amount_minor: 27_500,
                currency_code: "CZK".to_string(),
                valid_from: NaiveDate::from_ymd_opt(2027, 7, 15).unwrap(),
                valid_to: None,
                due_day: 15,
                participates_in_settlement: true,
            },
        )
        .unwrap();

        let result = supersede(&pool, original.id, workspace_id, contract_id, &new_terms).await;
        let Err(SupersedeChargeError::Validation(errors)) = result else {
            panic!("expected a Validation error, got {result:?}");
        };
        assert!(errors
            .iter()
            .any(|e| e.field == "validFrom" && e.code == "not_period_start"));
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn supersede_rejects_an_already_closed_version() {
        let pool = test_pool().await;
        let workspace_id = create_workspace(&pool).await;
        let contract_id = create_contract(&pool, workspace_id).await;

        let original = create(
            &pool,
            workspace_id,
            &sample_charge(
                contract_id,
                "water",
                None,
                25_000,
                NaiveDate::from_ymd_opt(2027, 1, 1).unwrap(),
                Some(NaiveDate::from_ymd_opt(2027, 3, 31).unwrap()),
            ),
        )
        .await
        .unwrap();

        let new_terms = domain::recurring_charge::validate_new_recurring_charge_version(
            domain::recurring_charge::NewRecurringChargeVersion {
                amount_minor: 27_500,
                currency_code: "CZK".to_string(),
                valid_from: NaiveDate::from_ymd_opt(2027, 4, 1).unwrap(),
                valid_to: None,
                due_day: 15,
                participates_in_settlement: true,
            },
        )
        .unwrap();

        let result = supersede(&pool, original.id, workspace_id, contract_id, &new_terms).await;
        assert!(matches!(
            result,
            Err(SupersedeChargeError::InvalidTransition)
        ));
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn supersede_is_isolated_by_contract_and_workspace() {
        let pool = test_pool().await;
        let workspace_a = create_workspace(&pool).await;
        let workspace_b = create_workspace(&pool).await;
        let contract_a = create_contract(&pool, workspace_a).await;
        let contract_b = create_contract(&pool, workspace_a).await;

        let charge_a = create(
            &pool,
            workspace_a,
            &sample_charge(
                contract_a,
                "water",
                None,
                25_000,
                NaiveDate::from_ymd_opt(2027, 1, 1).unwrap(),
                None,
            ),
        )
        .await
        .unwrap();

        let new_terms = domain::recurring_charge::validate_new_recurring_charge_version(
            domain::recurring_charge::NewRecurringChargeVersion {
                amount_minor: 27_500,
                currency_code: "CZK".to_string(),
                valid_from: NaiveDate::from_ymd_opt(2027, 7, 1).unwrap(),
                valid_to: None,
                due_day: 15,
                participates_in_settlement: true,
            },
        )
        .unwrap();

        // Right charge id, wrong contract in the same workspace.
        let wrong_contract = supersede(&pool, charge_a.id, workspace_a, contract_b, &new_terms)
            .await
            .unwrap();
        assert!(wrong_contract.is_none());

        // Right charge id and contract, wrong workspace.
        let wrong_workspace = supersede(&pool, charge_a.id, workspace_b, contract_a, &new_terms)
            .await
            .unwrap();
        assert!(wrong_workspace.is_none());
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn ends_the_currently_open_version_with_no_replacement() {
        let pool = test_pool().await;
        let workspace_id = create_workspace(&pool).await;
        let contract_id = create_contract(&pool, workspace_id).await;

        let original = create(
            &pool,
            workspace_id,
            &sample_charge(
                contract_id,
                "internet",
                None,
                50_000,
                NaiveDate::from_ymd_opt(2027, 1, 1).unwrap(),
                None,
            ),
        )
        .await
        .unwrap();

        let ended = end(
            &pool,
            original.id,
            workspace_id,
            contract_id,
            NaiveDate::from_ymd_opt(2027, 12, 31).unwrap(),
        )
        .await
        .unwrap()
        .unwrap();

        assert_eq!(
            ended.valid_to,
            Some(NaiveDate::from_ymd_opt(2027, 12, 31).unwrap())
        );

        let listed = list_for_contract(&pool, contract_id, workspace_id)
            .await
            .unwrap();
        assert_eq!(listed.len(), 1, "ending never inserts a replacement");
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn end_rejects_a_valid_to_before_valid_from() {
        let pool = test_pool().await;
        let workspace_id = create_workspace(&pool).await;
        let contract_id = create_contract(&pool, workspace_id).await;

        let original = create(
            &pool,
            workspace_id,
            &sample_charge(
                contract_id,
                "internet",
                None,
                50_000,
                NaiveDate::from_ymd_opt(2027, 6, 1).unwrap(),
                None,
            ),
        )
        .await
        .unwrap();

        let result = end(
            &pool,
            original.id,
            workspace_id,
            contract_id,
            NaiveDate::from_ymd_opt(2027, 1, 1).unwrap(),
        )
        .await;
        assert!(matches!(result, Err(EndChargeError::Validation(_))));
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn end_rejects_a_valid_to_that_is_not_a_period_end() {
        let pool = test_pool().await;
        let workspace_id = create_workspace(&pool).await;
        // create_contract's contract always starts 2027-01-01 (a day-1
        // anchor), so only the last day of a month is a period end.
        let contract_id = create_contract(&pool, workspace_id).await;

        let original = create(
            &pool,
            workspace_id,
            &sample_charge(
                contract_id,
                "internet",
                None,
                50_000,
                NaiveDate::from_ymd_opt(2027, 1, 1).unwrap(),
                None,
            ),
        )
        .await
        .unwrap();

        let result = end(
            &pool,
            original.id,
            workspace_id,
            contract_id,
            NaiveDate::from_ymd_opt(2027, 6, 10).unwrap(),
        )
        .await;
        let Err(EndChargeError::Validation(errors)) = result else {
            panic!("expected a Validation error, got {result:?}");
        };
        assert!(errors
            .iter()
            .any(|e| e.field == "validTo" && e.code == "not_period_end"));
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn end_rejects_an_already_ended_version() {
        let pool = test_pool().await;
        let workspace_id = create_workspace(&pool).await;
        let contract_id = create_contract(&pool, workspace_id).await;

        let original = create(
            &pool,
            workspace_id,
            &sample_charge(
                contract_id,
                "internet",
                None,
                50_000,
                NaiveDate::from_ymd_opt(2027, 1, 1).unwrap(),
                None,
            ),
        )
        .await
        .unwrap();

        end(
            &pool,
            original.id,
            workspace_id,
            contract_id,
            NaiveDate::from_ymd_opt(2027, 12, 31).unwrap(),
        )
        .await
        .unwrap();

        let result = end(
            &pool,
            original.id,
            workspace_id,
            contract_id,
            NaiveDate::from_ymd_opt(2028, 12, 31).unwrap(),
        )
        .await;
        assert!(matches!(result, Err(EndChargeError::InvalidTransition)));
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn end_returns_none_for_a_charge_in_a_different_contract_or_workspace() {
        let pool = test_pool().await;
        let workspace_a = create_workspace(&pool).await;
        let workspace_b = create_workspace(&pool).await;
        let contract_a = create_contract(&pool, workspace_a).await;
        let contract_b = create_contract(&pool, workspace_a).await;

        let charge = create(
            &pool,
            workspace_a,
            &sample_charge(
                contract_a,
                "internet",
                None,
                50_000,
                NaiveDate::from_ymd_opt(2027, 1, 1).unwrap(),
                None,
            ),
        )
        .await
        .unwrap();

        let wrong_contract = end(
            &pool,
            charge.id,
            workspace_a,
            contract_b,
            NaiveDate::from_ymd_opt(2027, 12, 31).unwrap(),
        )
        .await
        .unwrap();
        assert!(wrong_contract.is_none());

        let wrong_workspace = end(
            &pool,
            charge.id,
            workspace_b,
            contract_a,
            NaiveDate::from_ymd_opt(2027, 12, 31).unwrap(),
        )
        .await
        .unwrap();
        assert!(wrong_workspace.is_none());
    }

    /// A period before the new charge's `validFrom` can't be affected by
    /// it and must survive; a period on or after it was priced without
    /// this charge in the mix and must be cleared — the Codex-flagged gap
    /// (PR #74) for `end` applies identically to `create`.
    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn create_clears_obligations_from_the_new_charges_valid_from_month_onward() {
        let pool = test_pool().await;
        let workspace_id = create_workspace(&pool).await;
        let contract_id = create_contract(&pool, workspace_id).await;

        crate::monthly_obligations::generate_for_period(
            &pool,
            contract_id,
            workspace_id,
            NaiveDate::from_ymd_opt(2027, 2, 1).unwrap(),
        )
        .await
        .unwrap();
        crate::monthly_obligations::generate_for_period(
            &pool,
            contract_id,
            workspace_id,
            NaiveDate::from_ymd_opt(2027, 3, 1).unwrap(),
        )
        .await
        .unwrap();

        create(
            &pool,
            workspace_id,
            &sample_charge(
                contract_id,
                "water",
                None,
                25_000,
                NaiveDate::from_ymd_opt(2027, 3, 1).unwrap(),
                None,
            ),
        )
        .await
        .unwrap();

        let remaining =
            crate::monthly_obligations::list_for_contract(&pool, contract_id, workspace_id)
                .await
                .unwrap();
        assert_eq!(
            remaining.len(),
            1,
            "only February (before the new charge) should survive"
        );
        assert_eq!(
            remaining[0].period_start,
            NaiveDate::from_ymd_opt(2027, 2, 1).unwrap()
        );
    }

    /// The version being replaced keeps its terms for periods before the
    /// new version's `validFrom`, so obligations already generated for
    /// those periods stay correct; periods on or after it were priced
    /// with the old amount and must be cleared.
    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn supersede_clears_obligations_from_the_new_versions_valid_from_month_onward() {
        let pool = test_pool().await;
        let workspace_id = create_workspace(&pool).await;
        let contract_id = create_contract(&pool, workspace_id).await;
        let charge = create(
            &pool,
            workspace_id,
            &sample_charge(
                contract_id,
                "water",
                None,
                25_000,
                NaiveDate::from_ymd_opt(2027, 1, 1).unwrap(),
                None,
            ),
        )
        .await
        .unwrap();

        crate::monthly_obligations::generate_for_period(
            &pool,
            contract_id,
            workspace_id,
            NaiveDate::from_ymd_opt(2027, 2, 1).unwrap(),
        )
        .await
        .unwrap();
        crate::monthly_obligations::generate_for_period(
            &pool,
            contract_id,
            workspace_id,
            NaiveDate::from_ymd_opt(2027, 3, 1).unwrap(),
        )
        .await
        .unwrap();

        let new_terms = domain::recurring_charge::validate_new_recurring_charge_version(
            domain::recurring_charge::NewRecurringChargeVersion {
                amount_minor: 30_000,
                currency_code: "CZK".to_string(),
                valid_from: NaiveDate::from_ymd_opt(2027, 3, 1).unwrap(),
                valid_to: None,
                due_day: 15,
                participates_in_settlement: true,
            },
        )
        .unwrap();
        supersede(&pool, charge.id, workspace_id, contract_id, &new_terms)
            .await
            .unwrap();

        let remaining =
            crate::monthly_obligations::list_for_contract(&pool, contract_id, workspace_id)
                .await
                .unwrap();
        // Each period has 2 rows (the water charge plus a rent fallback,
        // since this contract has no rent-category charge at all) — only
        // February's pair should survive.
        assert_eq!(remaining.len(), 2, "only February's rows should survive");
        assert!(remaining
            .iter()
            .all(|o| o.period_start == NaiveDate::from_ymd_opt(2027, 2, 1).unwrap()));
    }

    /// The exact scenario the Codex review on PR #74 flagged: an
    /// obligation generated while a charge was still open must not
    /// survive `end` closing that charge for the same month.
    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn end_clears_obligations_from_the_ending_valid_tos_month_onward() {
        let pool = test_pool().await;
        let workspace_id = create_workspace(&pool).await;
        let contract_id = create_contract(&pool, workspace_id).await;
        let charge = create(
            &pool,
            workspace_id,
            &sample_charge(
                contract_id,
                "water",
                None,
                25_000,
                NaiveDate::from_ymd_opt(2027, 1, 1).unwrap(),
                None,
            ),
        )
        .await
        .unwrap();

        crate::monthly_obligations::generate_for_period(
            &pool,
            contract_id,
            workspace_id,
            NaiveDate::from_ymd_opt(2027, 2, 1).unwrap(),
        )
        .await
        .unwrap();
        crate::monthly_obligations::generate_for_period(
            &pool,
            contract_id,
            workspace_id,
            NaiveDate::from_ymd_opt(2027, 3, 1).unwrap(),
        )
        .await
        .unwrap();

        // `end()` now requires `ending_valid_to` to be a period end (see
        // `domain::recurring_charge::validate_valid_to_is_period_end`) — for
        // this day-1-anchor contract that's the last day of a month, e.g.
        // March 31, not March 10.
        end(
            &pool,
            charge.id,
            workspace_id,
            contract_id,
            NaiveDate::from_ymd_opt(2027, 3, 31).unwrap(),
        )
        .await
        .unwrap();

        let remaining =
            crate::monthly_obligations::list_for_contract(&pool, contract_id, workspace_id)
                .await
                .unwrap();
        // Each period has 2 rows (the water charge plus a rent fallback,
        // since this contract has no rent-category charge at all) — only
        // February's pair should survive.
        assert_eq!(remaining.len(), 2, "only February's rows should survive");
        assert!(remaining
            .iter()
            .all(|o| o.period_start == NaiveDate::from_ymd_opt(2027, 2, 1).unwrap()));

        let regenerated = crate::monthly_obligations::generate_for_period(
            &pool,
            contract_id,
            workspace_id,
            NaiveDate::from_ymd_opt(2027, 3, 1).unwrap(),
        )
        .await
        .unwrap();
        // The water charge covers all of March (valid_to = March 31, a
        // period end), so unlike the pre-period-alignment version of this
        // test, nothing is prorated here — see
        // `end_regenerates_a_prorated_obligation_for_a_pre_existing_mid_period_end`
        // below for that scenario, which can now only happen for data
        // already misaligned before this rule existed.
        assert_eq!(
            regenerated.len(),
            2,
            "the full-month water charge plus the full-month rent fallback"
        );
        let water = regenerated
            .iter()
            .find(|o| o.recurring_charge_id == Some(charge.id))
            .unwrap();
        assert!(!water.is_prorated);
        let fallback = regenerated
            .iter()
            .find(|o| o.recurring_charge_id.is_none())
            .unwrap();
        assert!(!fallback.is_prorated);
    }

    /// `end()` itself now rejects a non-period-aligned `ending_valid_to` (see
    /// `domain::recurring_charge::validate_valid_to_is_period_end`) — but a
    /// row already misaligned *before* that rule existed is deliberately
    /// left alone (see `CLAUDE.md`'s "Billing periods" note: no migration,
    /// no backfill), and `monthly_obligation`'s proration math must still
    /// handle it correctly. Simulates exactly that via a direct `UPDATE`
    /// that bypasses `end()` entirely — this is the mid-period scenario the
    /// previous test exercised via `end()` itself before this rule existed.
    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn generate_for_period_prorates_a_pre_existing_mid_period_valid_to() {
        let pool = test_pool().await;
        let workspace_id = create_workspace(&pool).await;
        let contract_id = create_contract(&pool, workspace_id).await;
        let charge = create(
            &pool,
            workspace_id,
            &sample_charge(
                contract_id,
                "water",
                None,
                25_000,
                NaiveDate::from_ymd_opt(2027, 1, 1).unwrap(),
                None,
            ),
        )
        .await
        .unwrap();

        sqlx::query("UPDATE recurring_charges SET valid_to = $1 WHERE id = $2")
            .bind(NaiveDate::from_ymd_opt(2027, 3, 10).unwrap())
            .bind(charge.id)
            .execute(&pool)
            .await
            .unwrap();

        let regenerated = crate::monthly_obligations::generate_for_period(
            &pool,
            contract_id,
            workspace_id,
            NaiveDate::from_ymd_opt(2027, 3, 1).unwrap(),
        )
        .await
        .unwrap();
        // The water charge now covers only Mar 1-10 (prorated); the rent
        // fallback still covers the whole month unprorated, since there's
        // no rent charge on this contract at all regardless of water's
        // own coverage.
        assert_eq!(
            regenerated.len(),
            2,
            "the prorated water charge plus the full-month rent fallback"
        );
        let water = regenerated
            .iter()
            .find(|o| o.recurring_charge_id == Some(charge.id))
            .unwrap();
        assert!(water.is_prorated);
        let fallback = regenerated
            .iter()
            .find(|o| o.recurring_charge_id.is_none())
            .unwrap();
        assert!(!fallback.is_prorated);
    }
}
