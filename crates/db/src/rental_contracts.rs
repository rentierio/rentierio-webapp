//! Rental contract persistence.
//!
//! Every contract and contract-party row belongs to exactly one workspace.
//! Every function here takes `workspace_id` explicitly and constrains
//! every query on it — see `.agents/architecture.md`'s workspace-isolation
//! rule. There is no function here that loads, updates, cancels, or
//! terminates a contract using only its `id`.
//!
//! [`create_with_parties`] is the atomic entry point for the
//! rental-contract wizard's final submission: it validates and locks the
//! unit/property, inserts any brand-new inline people, inserts the
//! contract, and inserts every party row, all inside one transaction —
//! either the whole structure is persisted, or none of it is (see that
//! function's doc comment for the full sequence).

use chrono::{DateTime, NaiveDate, Utc};
use domain::person::ValidatedPerson;
use domain::rental_contract::{
    ValidatedProposedEndsOnChange, ValidatedProposedMonthlyRentAmountChange,
    ValidatedProposedPaymentDueDayChange, ValidatedRentalContract,
};
use sqlx::FromRow;
use uuid::Uuid;

use crate::people;
use crate::PgPool;

#[derive(Debug, Clone, FromRow)]
pub struct RentalContract {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub unit_id: Uuid,
    pub contract_number: Option<String>,
    pub status: String,
    pub starts_on: NaiveDate,
    pub ends_on: Option<NaiveDate>,
    pub terminated_on: Option<NaiveDate>,
    pub monthly_rent_amount_minor: i64,
    pub currency_code: String,
    pub payment_due_day: i32,
    pub required_deposit_amount_minor: i64,
    pub note: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    // See CLAUDE.md's "People and rental contracts" section: once a
    // contract is confirmed, ends_on/payment_due_day/monthly_rent_amount_minor
    // can no longer change directly — a proposed future change lives here
    // instead, one independent slot per field, until a later amendment
    // applies it. No reason/note is required — the proposed value and its
    // own existence are the whole record. pending_ends_on_is_set is the
    // presence flag `pending_ends_on` itself can't be (NULL there is a
    // real proposed value — "make the contract indefinite" — not "no
    // proposal"); the other two fields use plain `IS NOT NULL` as their
    // own presence signal.
    pub pending_ends_on_is_set: bool,
    pub pending_ends_on: Option<NaiveDate>,
    pub pending_ends_on_proposed_at: Option<DateTime<Utc>>,
    pub pending_payment_due_day: Option<i32>,
    pub pending_payment_due_day_proposed_at: Option<DateTime<Utc>>,
    pub pending_monthly_rent_amount_minor: Option<i64>,
    pub pending_monthly_rent_amount_minor_proposed_at: Option<DateTime<Utc>>,
}

/// A contract row together with its unit and property names — what every
/// list/detail response needs, computed via a join rather than a separate
/// round trip per contract.
#[derive(Debug, Clone, FromRow)]
pub struct ContractWithLocation {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub unit_id: Uuid,
    pub property_id: Uuid,
    pub property_name: String,
    pub unit_name: String,
    pub contract_number: Option<String>,
    pub status: String,
    pub starts_on: NaiveDate,
    pub ends_on: Option<NaiveDate>,
    pub terminated_on: Option<NaiveDate>,
    pub monthly_rent_amount_minor: i64,
    pub currency_code: String,
    pub payment_due_day: i32,
    pub required_deposit_amount_minor: i64,
    pub note: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    // See `RentalContract`'s identical fields' doc comment.
    pub pending_ends_on_is_set: bool,
    pub pending_ends_on: Option<NaiveDate>,
    pub pending_ends_on_proposed_at: Option<DateTime<Utc>>,
    pub pending_payment_due_day: Option<i32>,
    pub pending_payment_due_day_proposed_at: Option<DateTime<Utc>>,
    pub pending_monthly_rent_amount_minor: Option<i64>,
    pub pending_monthly_rent_amount_minor_proposed_at: Option<DateTime<Utc>>,
}

/// A contract party joined with the person it refers to — the shape
/// list/detail responses need to show tenant names and the primary
/// contact without a separate query per contract (see
/// [`list_parties_with_person_for_contracts`]).
#[derive(Debug, Clone, FromRow)]
pub struct PartyWithPerson {
    pub contract_id: Uuid,
    pub person_id: Uuid,
    pub first_name: String,
    pub last_name: String,
    pub person_status: String,
    pub role: String,
    pub is_primary_contact: bool,
}

const CONTRACT_COLUMNS: &str = "id, workspace_id, unit_id, contract_number, status, starts_on, \
     ends_on, terminated_on, monthly_rent_amount_minor, currency_code, payment_due_day, \
     required_deposit_amount_minor, note, created_at, updated_at, \
     pending_ends_on_is_set, pending_ends_on, pending_ends_on_proposed_at, \
     pending_payment_due_day, pending_payment_due_day_proposed_at, \
     pending_monthly_rent_amount_minor, pending_monthly_rent_amount_minor_proposed_at";

const CONTRACT_WITH_LOCATION_SELECT: &str =
    "rc.id, rc.workspace_id, rc.unit_id, pr.id AS property_id, \
     pr.name AS property_name, u.name AS unit_name, rc.contract_number, rc.status, rc.starts_on, \
     rc.ends_on, rc.terminated_on, rc.monthly_rent_amount_minor, rc.currency_code, \
     rc.payment_due_day, rc.required_deposit_amount_minor, rc.note, rc.created_at, rc.updated_at, \
     rc.pending_ends_on_is_set, rc.pending_ends_on, rc.pending_ends_on_proposed_at, \
     rc.pending_payment_due_day, rc.pending_payment_due_day_proposed_at, \
     rc.pending_monthly_rent_amount_minor, rc.pending_monthly_rent_amount_minor_proposed_at
     FROM rental_contracts rc
     JOIN units u ON u.id = rc.unit_id AND u.workspace_id = rc.workspace_id
     JOIN properties pr ON pr.id = u.property_id AND pr.workspace_id = u.workspace_id";

// ---------------------------------------------------------------------
// Contract creation
// ---------------------------------------------------------------------

/// One contract party as given by the wizard's final submission: either an
/// existing person by id, or a brand-new person to insert alongside the
/// contract. Nothing here is persisted until [`create_with_parties`]
/// commits.
#[derive(Debug, Clone)]
pub enum PartyPersonInput {
    Existing(Uuid),
    New(Box<ValidatedPerson>),
}

#[derive(Debug, Clone)]
pub struct PartyInput {
    pub person: PartyPersonInput,
    pub is_primary_contact: bool,
}

#[derive(Debug, thiserror::Error)]
pub enum CreateContractError {
    #[error("unit not found in workspace")]
    UnitNotFound,
    #[error("unit is archived")]
    UnitArchived,
    #[error("parent property is archived")]
    PropertyArchived,
    /// An `Existing` party at this index in the request's `parties` array
    /// does not resolve to an active person in this workspace — either it
    /// does not exist at all (unknown id, or belongs to another
    /// workspace) or it does but is archived. The two are deliberately
    /// distinguished so the API can return `person_not_found` vs.
    /// `person_archived`.
    #[error("referenced person not found in workspace")]
    PersonNotFound { party_index: usize },
    #[error("referenced person is archived")]
    PersonArchived { party_index: usize },
    #[error("contract period conflicts with another contract on this unit")]
    PeriodConflict,
    /// The same person was listed as a party more than once, or more than
    /// one party was marked as the primary contact — caught here by a
    /// database constraint as defense in depth. Every caller is expected
    /// to have already rejected this shape via
    /// `domain::rental_contract::validate_contract_parties` before ever
    /// reaching this function, so this variant should be unreachable in
    /// practice; it exists so a defect in that earlier check surfaces as a
    /// stable, mapped error instead of a raw database error.
    #[error(
        "the party list is structurally invalid (duplicate person or multiple primary contacts)"
    )]
    InvalidParties,
    #[error(transparent)]
    Database(#[from] sqlx::Error),
}

const PERIOD_CONFLICT_CONSTRAINT: &str = "rental_contracts_no_overlapping_occupancy";
const DUPLICATE_PARTY_CONSTRAINT: &str = "rental_contract_parties_contract_person_unique";
const MULTIPLE_PRIMARY_CONTACTS_INDEX: &str =
    "rental_contract_parties_one_primary_contact_per_contract";

fn is_period_conflict(err: &sqlx::Error) -> bool {
    matches!(
        err,
        sqlx::Error::Database(db_err) if db_err.constraint() == Some(PERIOD_CONFLICT_CONSTRAINT)
    )
}

fn map_party_insert_error(err: sqlx::Error) -> CreateContractError {
    match &err {
        sqlx::Error::Database(db_err)
            if matches!(
                db_err.constraint(),
                Some(DUPLICATE_PARTY_CONSTRAINT) | Some(MULTIPLE_PRIMARY_CONTACTS_INDEX)
            ) =>
        {
            CreateContractError::InvalidParties
        }
        _ => CreateContractError::Database(err),
    }
}

/// Locks and checks whether a unit and its parent property are both
/// active, in **property-then-unit** lock order — the same order
/// `properties::archive` uses (property row `FOR UPDATE`, then its units'
/// rows `FOR UPDATE`). [`create_with_parties`] needs this same pair of
/// locks (`FOR SHARE`, so multiple contract operations can proceed
/// concurrently as long as no archive is in progress) but originally
/// acquired them via a single joined query, whose lock order is up to
/// Postgres's query plan rather than this code — that mismatched
/// `properties::archive`'s explicit property-first order and could
/// deadlock the two (reproduced empirically: a concurrent
/// `properties::archive` and `create_with_parties` on the same property
/// occasionally aborted one side with a Postgres deadlock error). Always
/// locking property before unit here removes that lock-order cycle.
/// Returns `None` if the unit does not exist in this workspace.
async fn lock_and_check_unit_and_property(
    conn: &mut sqlx::PgConnection,
    unit_id: Uuid,
    workspace_id: Uuid,
) -> Result<Option<(bool, bool)>, sqlx::Error> {
    let property_id: Option<Uuid> =
        sqlx::query_scalar("SELECT property_id FROM units WHERE id = $1 AND workspace_id = $2")
            .bind(unit_id)
            .bind(workspace_id)
            .fetch_optional(&mut *conn)
            .await?;
    let Some(property_id) = property_id else {
        return Ok(None);
    };

    let property_active: bool = sqlx::query_scalar(
        "SELECT status = 'active' FROM properties WHERE id = $1 AND workspace_id = $2 FOR SHARE",
    )
    .bind(property_id)
    .bind(workspace_id)
    .fetch_one(&mut *conn)
    .await?;

    let unit_active: bool = sqlx::query_scalar(
        "SELECT status = 'active' FROM units WHERE id = $1 AND workspace_id = $2 FOR SHARE",
    )
    .bind(unit_id)
    .bind(workspace_id)
    .fetch_one(&mut *conn)
    .await?;

    Ok(Some((unit_active, property_active)))
}

/// Create a rental contract and every one of its parties atomically:
///
/// 1. Lock and verify the unit (must exist and be active in this
///    workspace) and its parent property (must be active).
/// 2. Verify every `Existing` party resolves to an active person in this
///    workspace.
/// 3. Insert every `New` party's person row.
/// 4. Insert the contract row.
/// 5. Insert every party row (existing and newly-created people alike).
///
/// Callers must run `domain::rental_contract::validate_contract_parties`
/// against `parties` before calling this function — it is not re-validated
/// here. A violation that check should have caught (duplicate person,
/// wrong primary-contact count) is still caught by database constraints,
/// but only maps to [`CreateContractError::InvalidParties`] rather than
/// distinguishing which rule was broken.
///
/// Any failure at any step rolls back the whole transaction — no partial
/// contract, no orphaned inline people. The unit is locked `FOR SHARE` for
/// the duration of the transaction, so this cannot race a concurrent
/// `units::archive`/`properties::archive` (which locks the same row(s)
/// `FOR UPDATE`) into creating a contract under a unit that archives out
/// from under it; see `units::archive`'s doc comment for the other half of
/// this pairing. Overlap with another contract on the same unit is
/// enforced by the database's exclusion constraint and surfaces as
/// [`CreateContractError::PeriodConflict`], not a pre-check here (a
/// pre-check could never fully close that race by itself).
pub async fn create_with_parties(
    pool: &PgPool,
    workspace_id: Uuid,
    contract: &ValidatedRentalContract,
    parties: &[PartyInput],
) -> Result<(RentalContract, Vec<PartyWithPerson>), CreateContractError> {
    let mut tx = pool.begin().await?;

    let unit_row =
        lock_and_check_unit_and_property(&mut tx, contract.unit_id, workspace_id).await?;

    let Some((unit_active, property_active)) = unit_row else {
        return Err(CreateContractError::UnitNotFound);
    };
    if !property_active {
        return Err(CreateContractError::PropertyArchived);
    }
    if !unit_active {
        return Err(CreateContractError::UnitArchived);
    }

    let existing_ids: Vec<Uuid> = parties
        .iter()
        .filter_map(|party| match party.person {
            PartyPersonInput::Existing(id) => Some(id),
            PartyPersonInput::New(_) => None,
        })
        .collect();

    let active_existing: std::collections::HashSet<Uuid> = if existing_ids.is_empty() {
        std::collections::HashSet::new()
    } else {
        sqlx::query_scalar::<_, Uuid>(
            "SELECT id FROM persons WHERE workspace_id = $1 AND id = ANY($2) AND status = 'active' FOR SHARE",
        )
        .bind(workspace_id)
        .bind(&existing_ids)
        .fetch_all(&mut *tx)
        .await?
        .into_iter()
        .collect()
    };

    for (index, party) in parties.iter().enumerate() {
        if let PartyPersonInput::Existing(id) = party.person {
            if !active_existing.contains(&id) {
                let exists_at_all: bool = sqlx::query_scalar(
                    "SELECT EXISTS (SELECT 1 FROM persons WHERE workspace_id = $1 AND id = $2)",
                )
                .bind(workspace_id)
                .bind(id)
                .fetch_one(&mut *tx)
                .await?;
                return Err(if exists_at_all {
                    CreateContractError::PersonArchived { party_index: index }
                } else {
                    CreateContractError::PersonNotFound { party_index: index }
                });
            }
        }
    }

    let mut resolved_person_ids: Vec<Uuid> = Vec::with_capacity(parties.len());
    for party in parties {
        let person_id = match &party.person {
            PartyPersonInput::Existing(id) => *id,
            PartyPersonInput::New(new_person) => {
                people::insert(&mut *tx, workspace_id, new_person).await?.id
            }
        };
        resolved_person_ids.push(person_id);
    }

    let created_contract = sqlx::query_as::<_, RentalContract>(&format!(
        "INSERT INTO rental_contracts
             (workspace_id, unit_id, contract_number, starts_on, ends_on,
              monthly_rent_amount_minor, currency_code, payment_due_day,
              required_deposit_amount_minor, note)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)
         RETURNING {CONTRACT_COLUMNS}"
    ))
    .bind(workspace_id)
    .bind(contract.unit_id)
    .bind(&contract.contract_number)
    .bind(contract.starts_on)
    .bind(contract.ends_on)
    .bind(contract.monthly_rent_amount_minor)
    .bind(&contract.currency_code)
    .bind(contract.payment_due_day)
    .bind(contract.required_deposit_amount_minor)
    .bind(&contract.note)
    .fetch_one(&mut *tx)
    .await
    .map_err(|err| {
        if is_period_conflict(&err) {
            CreateContractError::PeriodConflict
        } else {
            CreateContractError::Database(err)
        }
    })?;

    let mut created_parties = Vec::with_capacity(parties.len());
    for (party, person_id) in parties.iter().zip(resolved_person_ids.iter()) {
        let row = sqlx::query_as::<_, PartyWithPerson>(
            "INSERT INTO rental_contract_parties (workspace_id, contract_id, person_id, is_primary_contact)
             VALUES ($1, $2, $3, $4)
             RETURNING
                 contract_id, person_id,
                 (SELECT first_name FROM persons WHERE id = person_id AND workspace_id = $1) AS first_name,
                 (SELECT last_name FROM persons WHERE id = person_id AND workspace_id = $1) AS last_name,
                 (SELECT status FROM persons WHERE id = person_id AND workspace_id = $1) AS person_status,
                 role, is_primary_contact",
        )
        .bind(workspace_id)
        .bind(created_contract.id)
        .bind(person_id)
        .bind(party.is_primary_contact)
        .fetch_one(&mut *tx)
        .await
        .map_err(map_party_insert_error)?;
        created_parties.push(row);
    }

    tx.commit().await?;
    Ok((created_contract, created_parties))
}

// ---------------------------------------------------------------------
// Reads
// ---------------------------------------------------------------------

/// Which contracts [`list_for_workspace`] returns — the temporal filters
/// are computed in SQL against `CURRENT_DATE` so they scale with the
/// database rather than requiring every row to be loaded into the
/// application first.
///
/// `Current` and `Historical` use the same *effective* occupancy period as
/// [`unit_has_current_or_future_contract`]: a `terminated` contract whose
/// `terminated_on` hasn't passed yet (the tenant gave notice but hasn't
/// moved out) still counts as current, not historical, even though its
/// stored `status` already reads `terminated`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContractListFilter {
    All,
    Current,
    Upcoming,
    Historical,
    Cancelled,
}

fn filter_clause(filter: ContractListFilter) -> &'static str {
    match filter {
        ContractListFilter::All => "",
        ContractListFilter::Current => {
            "AND ((rc.status = 'confirmed' AND rc.starts_on <= CURRENT_DATE \
                   AND (rc.ends_on IS NULL OR rc.ends_on >= CURRENT_DATE)) \
              OR (rc.status = 'terminated' AND rc.terminated_on >= CURRENT_DATE))"
        }
        ContractListFilter::Upcoming => "AND rc.status = 'confirmed' AND rc.starts_on > CURRENT_DATE",
        ContractListFilter::Historical => {
            "AND ((rc.status = 'confirmed' AND rc.ends_on IS NOT NULL AND rc.ends_on < CURRENT_DATE) \
              OR (rc.status = 'terminated' AND rc.terminated_on < CURRENT_DATE))"
        }
        ContractListFilter::Cancelled => "AND rc.status = 'cancelled'",
    }
}

pub async fn list_for_workspace(
    pool: &PgPool,
    workspace_id: Uuid,
    filter: ContractListFilter,
) -> Result<Vec<ContractWithLocation>, sqlx::Error> {
    sqlx::query_as::<_, ContractWithLocation>(&format!(
        "SELECT {CONTRACT_WITH_LOCATION_SELECT}
         WHERE rc.workspace_id = $1 {}
         ORDER BY rc.starts_on DESC",
        filter_clause(filter)
    ))
    .bind(workspace_id)
    .fetch_all(pool)
    .await
}

pub async fn list_for_unit(
    pool: &PgPool,
    unit_id: Uuid,
    workspace_id: Uuid,
) -> Result<Vec<ContractWithLocation>, sqlx::Error> {
    sqlx::query_as::<_, ContractWithLocation>(&format!(
        "SELECT {CONTRACT_WITH_LOCATION_SELECT}
         WHERE rc.unit_id = $1 AND rc.workspace_id = $2
         ORDER BY rc.starts_on DESC"
    ))
    .bind(unit_id)
    .bind(workspace_id)
    .fetch_all(pool)
    .await
}

/// Every contract a person is (or was) a party on — used by the person
/// detail page's current/historical contract summaries.
pub async fn list_for_person(
    pool: &PgPool,
    person_id: Uuid,
    workspace_id: Uuid,
) -> Result<Vec<ContractWithLocation>, sqlx::Error> {
    sqlx::query_as::<_, ContractWithLocation>(&format!(
        "SELECT {CONTRACT_WITH_LOCATION_SELECT}
         WHERE rc.workspace_id = $1
           AND EXISTS (
               SELECT 1 FROM rental_contract_parties rcp
               WHERE rcp.contract_id = rc.id AND rcp.workspace_id = rc.workspace_id
                 AND rcp.person_id = $2
           )
         ORDER BY rc.starts_on DESC"
    ))
    .bind(workspace_id)
    .bind(person_id)
    .fetch_all(pool)
    .await
}

pub async fn find_by_id_and_workspace(
    pool: &PgPool,
    id: Uuid,
    workspace_id: Uuid,
) -> Result<Option<ContractWithLocation>, sqlx::Error> {
    sqlx::query_as::<_, ContractWithLocation>(&format!(
        "SELECT {CONTRACT_WITH_LOCATION_SELECT}
         WHERE rc.id = $1 AND rc.workspace_id = $2"
    ))
    .bind(id)
    .bind(workspace_id)
    .fetch_optional(pool)
    .await
}

/// All parties (with their person's name/status) for every contract id in
/// `contract_ids`, in one query — the batch companion to
/// [`list_for_workspace`]/[`list_for_unit`]/[`list_for_person`] that keeps
/// building a list of contract summaries at one query per list, not one
/// query per contract.
pub async fn list_parties_with_person_for_contracts(
    pool: &PgPool,
    contract_ids: &[Uuid],
    workspace_id: Uuid,
) -> Result<Vec<PartyWithPerson>, sqlx::Error> {
    if contract_ids.is_empty() {
        return Ok(Vec::new());
    }
    sqlx::query_as::<_, PartyWithPerson>(
        "SELECT rcp.contract_id, rcp.person_id, p.first_name, p.last_name, p.status AS person_status,
                rcp.role, rcp.is_primary_contact
         FROM rental_contract_parties rcp
         JOIN persons p ON p.id = rcp.person_id AND p.workspace_id = rcp.workspace_id
         WHERE rcp.workspace_id = $1 AND rcp.contract_id = ANY($2)
         ORDER BY rcp.is_primary_contact DESC, p.last_name, p.first_name",
    )
    .bind(workspace_id)
    .bind(contract_ids)
    .fetch_all(pool)
    .await
}

/// The unit a person currently occupies, if any — one row per person who
/// is a party on a contract that occupies its unit today, in a single
/// query keyed by `person_ids` rather than one query per person. Used by
/// the people list's "current unit" summary column.
///
/// "Occupies today" partly matches [`unit_has_current_or_future_contract`]'s
/// notion of occupancy, not just
/// `domain::rental_contract::ContractTemporalState::Active`: a `terminated`
/// contract whose `terminated_on` is still in the future (the tenant gave
/// notice but hasn't moved out yet) counts here too, for the same reason it
/// still blocks archival — the person really is still living there today,
/// even though the contract's *lifecycle* status and derived temporal label
/// already read "terminated". Unlike that archive-blocking helper, though,
/// this view additionally requires `starts_on <= CURRENT_DATE` on the
/// terminated branch: a contract that was terminated before it ever started
/// still correctly blocks archival (it occupies the unit at some future
/// point), but it must not be reported as who lives there *today*. Ordered
/// (with `rc.id` as a final tiebreak) so a person with (legally possible, if
/// unusual) multiple concurrent contracts — e.g. a flat and a separately
/// rented garage — deterministically reports the same one as `property_name`/
/// `unit_name` rather than whichever the query planner happened to return
/// first; `current_unit_count` (a `COUNT(*) OVER` window, evaluated before
/// the `DISTINCT ON` row is picked) still reflects the true total, so a
/// caller can show "+N more" instead of silently hiding the rest.
#[derive(Debug, Clone, FromRow)]
pub struct CurrentUnitForPerson {
    pub person_id: Uuid,
    pub property_name: String,
    pub unit_name: String,
    pub current_unit_count: i64,
}

pub async fn list_current_units_for_persons(
    pool: &PgPool,
    person_ids: &[Uuid],
    workspace_id: Uuid,
) -> Result<Vec<CurrentUnitForPerson>, sqlx::Error> {
    if person_ids.is_empty() {
        return Ok(Vec::new());
    }
    sqlx::query_as::<_, CurrentUnitForPerson>(
        "SELECT DISTINCT ON (rcp.person_id)
                rcp.person_id, pr.name AS property_name, u.name AS unit_name,
                COUNT(*) OVER (PARTITION BY rcp.person_id) AS current_unit_count
         FROM rental_contract_parties rcp
         JOIN rental_contracts rc ON rc.id = rcp.contract_id AND rc.workspace_id = rcp.workspace_id
         JOIN units u ON u.id = rc.unit_id AND u.workspace_id = rc.workspace_id
         JOIN properties pr ON pr.id = u.property_id AND pr.workspace_id = u.workspace_id
         WHERE rcp.workspace_id = $1 AND rcp.person_id = ANY($2)
           AND (
               (rc.status = 'confirmed' AND rc.starts_on <= CURRENT_DATE
                AND (rc.ends_on IS NULL OR rc.ends_on >= CURRENT_DATE))
               OR (rc.status = 'terminated' AND rc.starts_on <= CURRENT_DATE
                   AND rc.terminated_on >= CURRENT_DATE)
           )
         ORDER BY rcp.person_id, rc.starts_on DESC, rc.id",
    )
    .bind(workspace_id)
    .bind(person_ids)
    .fetch_all(pool)
    .await
}

/// The current tenant of a unit, if any — the primary contact on whichever
/// contract currently occupies the unit. Mirrors
/// [`list_current_units_for_persons`]'s own "occupies today" definition
/// exactly (a `terminated` contract whose `terminated_on` is still in the
/// future still counts — the tenant gave notice but hasn't moved out yet),
/// just keyed by unit instead of by person. At most one row per unit id:
/// `rental_contracts_no_overlapping_occupancy` guarantees a unit can never
/// have two contracts occupying it at once, and every contract has exactly
/// one primary contact, so — unlike that function — there is no
/// `DISTINCT ON`/tiebreak-ordering concern here. Used by the property
/// detail endpoint so a unit's row can show its tenant's name as a derived
/// value, never stored on the unit itself (see CLAUDE.md's "Properties and
/// units" rule).
#[derive(Debug, Clone, FromRow)]
pub struct UnitCurrentTenant {
    pub unit_id: Uuid,
    pub contract_id: Uuid,
    pub first_name: String,
    pub last_name: String,
}

pub async fn list_current_tenants_for_units(
    pool: &PgPool,
    unit_ids: &[Uuid],
    workspace_id: Uuid,
) -> Result<Vec<UnitCurrentTenant>, sqlx::Error> {
    if unit_ids.is_empty() {
        return Ok(Vec::new());
    }
    sqlx::query_as::<_, UnitCurrentTenant>(
        "SELECT rc.unit_id, rc.id AS contract_id, p.first_name, p.last_name
         FROM rental_contracts rc
         JOIN rental_contract_parties rcp
             ON rcp.contract_id = rc.id AND rcp.workspace_id = rc.workspace_id
         JOIN persons p ON p.id = rcp.person_id AND p.workspace_id = rcp.workspace_id
         WHERE rc.workspace_id = $1 AND rc.unit_id = ANY($2) AND rcp.is_primary_contact = true
           AND (
               (rc.status = 'confirmed' AND rc.starts_on <= CURRENT_DATE
                AND (rc.ends_on IS NULL OR rc.ends_on >= CURRENT_DATE))
               OR (rc.status = 'terminated' AND rc.starts_on <= CURRENT_DATE
                   AND rc.terminated_on >= CURRENT_DATE)
           )",
    )
    .bind(workspace_id)
    .bind(unit_ids)
    .fetch_all(pool)
    .await
}

/// Every `confirmed` or `terminated` contract, across **every workspace** —
/// a deliberate, narrow exception to the "always constrain by
/// `workspace_id`" rule (`.agents/architecture.md`'s workspace-isolation
/// rule), which exists to protect a single workspace's data from another
/// tenant's queries, not a background process that legitimately needs to
/// sweep the whole system. Used by exactly one caller:
/// `api::scheduler`'s daily payment-schedule generation sweep — never
/// expose this (or anything built on it) through an HTTP handler, which
/// would leak cross-workspace contract ids to whichever workspace happens
/// to be authenticated. A `cancelled` contract is excluded: its tenancy
/// never started, so it can never have a payment schedule (see
/// `rental_contracts::cancel`'s doc comment).
pub async fn list_ids_for_scheduled_generation(
    pool: &PgPool,
) -> Result<Vec<(Uuid, Uuid)>, sqlx::Error> {
    sqlx::query_as(
        "SELECT id, workspace_id FROM rental_contracts WHERE status IN ('confirmed', 'terminated')",
    )
    .fetch_all(pool)
    .await
}

// ---------------------------------------------------------------------
// Pending contract-term changes (endsOn, paymentDueDay, monthlyRentAmountMinor)
// ---------------------------------------------------------------------

#[derive(Debug, thiserror::Error)]
pub enum ProposeTermChangeError {
    /// The contract is not `confirmed` — only a signed, active contract can
    /// have a pending amendment item; a cancelled/terminated one is closed
    /// history, the same rule every other financial mutation on a
    /// contract (charges, adjustments, deposit transactions) already
    /// enforces.
    #[error("contract is not in a state that can receive a pending term change")]
    InvalidTransition,
    #[error(transparent)]
    Database(#[from] sqlx::Error),
}

#[derive(Debug, thiserror::Error)]
pub enum CancelTermChangeError {
    #[error("contract is not in a state that can have a pending term change cancelled")]
    InvalidTransition,
    #[error(transparent)]
    Database(#[from] sqlx::Error),
}

/// Proposes (or replaces) the contract's single pending `endsOn` change —
/// a not-yet-real value that will only ever be applied by a future,
/// separate "generate amendment" action; `starts_on`/`ends_on` themselves
/// are untouched here, and `monthly_obligations` is never invalidated
/// since nothing about the contract's actual terms changed. Returns
/// `Ok(None)` if the contract does not exist in this workspace.
pub async fn propose_ends_on_change(
    pool: &PgPool,
    id: Uuid,
    workspace_id: Uuid,
    change: &ValidatedProposedEndsOnChange,
) -> Result<Option<RentalContract>, ProposeTermChangeError> {
    let mut tx = pool.begin().await?;

    let status: Option<String> = sqlx::query_scalar(
        "SELECT status FROM rental_contracts WHERE id = $1 AND workspace_id = $2 FOR UPDATE",
    )
    .bind(id)
    .bind(workspace_id)
    .fetch_optional(&mut *tx)
    .await?;
    let Some(status) = status else {
        return Ok(None);
    };
    if status != "confirmed" {
        return Err(ProposeTermChangeError::InvalidTransition);
    }

    let updated = sqlx::query_as::<_, RentalContract>(&format!(
        "UPDATE rental_contracts
         SET pending_ends_on_is_set = TRUE, pending_ends_on = $1,
             pending_ends_on_proposed_at = now(), updated_at = now()
         WHERE id = $2 AND workspace_id = $3
         RETURNING {CONTRACT_COLUMNS}"
    ))
    .bind(change.ends_on)
    .bind(id)
    .bind(workspace_id)
    .fetch_one(&mut *tx)
    .await?;

    tx.commit().await?;
    Ok(Some(updated))
}

/// Cancels the contract's pending `endsOn` change outright — clears the
/// slot back to "no pending change", the same as if it had never been
/// proposed. Idempotent: cancelling with nothing pending just clears
/// already-`NULL` columns again.
pub async fn cancel_pending_ends_on_change(
    pool: &PgPool,
    id: Uuid,
    workspace_id: Uuid,
) -> Result<Option<RentalContract>, CancelTermChangeError> {
    let mut tx = pool.begin().await?;

    let status: Option<String> = sqlx::query_scalar(
        "SELECT status FROM rental_contracts WHERE id = $1 AND workspace_id = $2 FOR UPDATE",
    )
    .bind(id)
    .bind(workspace_id)
    .fetch_optional(&mut *tx)
    .await?;
    let Some(status) = status else {
        return Ok(None);
    };
    if status != "confirmed" {
        return Err(CancelTermChangeError::InvalidTransition);
    }

    let updated = sqlx::query_as::<_, RentalContract>(&format!(
        "UPDATE rental_contracts
         SET pending_ends_on_is_set = FALSE, pending_ends_on = NULL,
             pending_ends_on_proposed_at = NULL, updated_at = now()
         WHERE id = $1 AND workspace_id = $2
         RETURNING {CONTRACT_COLUMNS}"
    ))
    .bind(id)
    .bind(workspace_id)
    .fetch_one(&mut *tx)
    .await?;

    tx.commit().await?;
    Ok(Some(updated))
}

/// Proposes (or replaces) the contract's single pending `paymentDueDay`
/// change — see [`propose_ends_on_change`]'s doc comment for the shared
/// reasoning (not real until a future amendment applies it, no
/// `monthly_obligations` impact).
pub async fn propose_payment_due_day_change(
    pool: &PgPool,
    id: Uuid,
    workspace_id: Uuid,
    change: &ValidatedProposedPaymentDueDayChange,
) -> Result<Option<RentalContract>, ProposeTermChangeError> {
    let mut tx = pool.begin().await?;

    let status: Option<String> = sqlx::query_scalar(
        "SELECT status FROM rental_contracts WHERE id = $1 AND workspace_id = $2 FOR UPDATE",
    )
    .bind(id)
    .bind(workspace_id)
    .fetch_optional(&mut *tx)
    .await?;
    let Some(status) = status else {
        return Ok(None);
    };
    if status != "confirmed" {
        return Err(ProposeTermChangeError::InvalidTransition);
    }

    let updated = sqlx::query_as::<_, RentalContract>(&format!(
        "UPDATE rental_contracts
         SET pending_payment_due_day = $1,
             pending_payment_due_day_proposed_at = now(), updated_at = now()
         WHERE id = $2 AND workspace_id = $3
         RETURNING {CONTRACT_COLUMNS}"
    ))
    .bind(change.payment_due_day)
    .bind(id)
    .bind(workspace_id)
    .fetch_one(&mut *tx)
    .await?;

    tx.commit().await?;
    Ok(Some(updated))
}

/// Cancels the contract's pending `paymentDueDay` change — see
/// [`cancel_pending_ends_on_change`]'s doc comment for the shared
/// reasoning.
pub async fn cancel_pending_payment_due_day_change(
    pool: &PgPool,
    id: Uuid,
    workspace_id: Uuid,
) -> Result<Option<RentalContract>, CancelTermChangeError> {
    let mut tx = pool.begin().await?;

    let status: Option<String> = sqlx::query_scalar(
        "SELECT status FROM rental_contracts WHERE id = $1 AND workspace_id = $2 FOR UPDATE",
    )
    .bind(id)
    .bind(workspace_id)
    .fetch_optional(&mut *tx)
    .await?;
    let Some(status) = status else {
        return Ok(None);
    };
    if status != "confirmed" {
        return Err(CancelTermChangeError::InvalidTransition);
    }

    let updated = sqlx::query_as::<_, RentalContract>(&format!(
        "UPDATE rental_contracts
         SET pending_payment_due_day = NULL,
             pending_payment_due_day_proposed_at = NULL, updated_at = now()
         WHERE id = $1 AND workspace_id = $2
         RETURNING {CONTRACT_COLUMNS}"
    ))
    .bind(id)
    .bind(workspace_id)
    .fetch_one(&mut *tx)
    .await?;

    tx.commit().await?;
    Ok(Some(updated))
}

/// Proposes (or replaces) the contract's single pending
/// `monthlyRentAmountMinor` change — see [`propose_ends_on_change`]'s doc
/// comment for the shared reasoning. Deliberately independent of the
/// `rent`-category recurring charge, which remains the sole mechanism
/// actually pricing what's billed — this slot only ever records a
/// declared intent for the next amendment.
pub async fn propose_monthly_rent_amount_change(
    pool: &PgPool,
    id: Uuid,
    workspace_id: Uuid,
    change: &ValidatedProposedMonthlyRentAmountChange,
) -> Result<Option<RentalContract>, ProposeTermChangeError> {
    let mut tx = pool.begin().await?;

    let status: Option<String> = sqlx::query_scalar(
        "SELECT status FROM rental_contracts WHERE id = $1 AND workspace_id = $2 FOR UPDATE",
    )
    .bind(id)
    .bind(workspace_id)
    .fetch_optional(&mut *tx)
    .await?;
    let Some(status) = status else {
        return Ok(None);
    };
    if status != "confirmed" {
        return Err(ProposeTermChangeError::InvalidTransition);
    }

    let updated = sqlx::query_as::<_, RentalContract>(&format!(
        "UPDATE rental_contracts
         SET pending_monthly_rent_amount_minor = $1,
             pending_monthly_rent_amount_minor_proposed_at = now(), updated_at = now()
         WHERE id = $2 AND workspace_id = $3
         RETURNING {CONTRACT_COLUMNS}"
    ))
    .bind(change.monthly_rent_amount_minor)
    .bind(id)
    .bind(workspace_id)
    .fetch_one(&mut *tx)
    .await?;

    tx.commit().await?;
    Ok(Some(updated))
}

/// Cancels the contract's pending `monthlyRentAmountMinor` change — see
/// [`cancel_pending_ends_on_change`]'s doc comment for the shared
/// reasoning.
pub async fn cancel_pending_monthly_rent_amount_change(
    pool: &PgPool,
    id: Uuid,
    workspace_id: Uuid,
) -> Result<Option<RentalContract>, CancelTermChangeError> {
    let mut tx = pool.begin().await?;

    let status: Option<String> = sqlx::query_scalar(
        "SELECT status FROM rental_contracts WHERE id = $1 AND workspace_id = $2 FOR UPDATE",
    )
    .bind(id)
    .bind(workspace_id)
    .fetch_optional(&mut *tx)
    .await?;
    let Some(status) = status else {
        return Ok(None);
    };
    if status != "confirmed" {
        return Err(CancelTermChangeError::InvalidTransition);
    }

    let updated = sqlx::query_as::<_, RentalContract>(&format!(
        "UPDATE rental_contracts
         SET pending_monthly_rent_amount_minor = NULL,
             pending_monthly_rent_amount_minor_proposed_at = NULL, updated_at = now()
         WHERE id = $1 AND workspace_id = $2
         RETURNING {CONTRACT_COLUMNS}"
    ))
    .bind(id)
    .bind(workspace_id)
    .fetch_one(&mut *tx)
    .await?;

    tx.commit().await?;
    Ok(Some(updated))
}

// ---------------------------------------------------------------------
// Lifecycle: cancel, terminate
// ---------------------------------------------------------------------

#[derive(Debug, thiserror::Error)]
pub enum CancelContractError {
    /// Cancelling an already-terminated contract makes no sense — a
    /// terminated contract is closed history. A contract whose `starts_on`
    /// has already passed is rejected for the same reason: cancelling means
    /// the tenancy never started, so once occupancy has actually begun,
    /// [`terminate`] is the only way to end it early — otherwise the
    /// overlap-prevention exclusion constraint would stop protecting a
    /// period that, in reality, was occupied.
    #[error("a terminated or already-started contract cannot be cancelled")]
    InvalidTransition,
    /// Cancellation makes the ledger read-only, so it cannot leave money
    /// held with no permitted way to return or reverse it.
    #[error("a contract with a non-zero held deposit cannot be cancelled")]
    DepositBalanceNotCleared,
    /// Cancellation means the tenancy never started, so it can never still
    /// have unaccounted-for money recorded against it — the same
    /// "money actually received/held must be dealt with first" rule the
    /// held-deposit check above enforces, applied to `payments` (Phase 3,
    /// PR 3.1). A payment that was itself fully reversed nets to zero and
    /// does not block cancellation.
    #[error("a contract with recorded net payments cannot be cancelled")]
    PaymentsRecorded,
    #[error(transparent)]
    Database(#[from] sqlx::Error),
}

/// Cancels a contract: it stops occupying its unit and is marked
/// `cancelled`, but the row and its parties are preserved. Idempotent:
/// cancelling an already-cancelled contract is a successful no-op.
/// Terminated contracts, and contracts whose `starts_on` has already
/// passed, cannot be cancelled (see
/// [`CancelContractError::InvalidTransition`]) — use [`terminate`] instead.
///
/// Also rejects cancellation while the contract has a non-zero *net*
/// amount recorded in `payments` (Phase 3, PR 3.1) — see
/// [`CancelContractError::PaymentsRecorded`] — the same "money actually
/// received must be dealt with before cancelling" rule the held-deposit
/// check just above already enforces. Unlike the deposit ledger, a
/// payment has no separate "closing" workflow to route a correction
/// through; a landlord who over-recorded a payment against a contract
/// they now want to cancel reverses it first (which nets the total back
/// to zero), then cancels.
///
/// Also deletes every `monthly_obligations` row already generated for
/// this contract, in the same transaction as the status change. A
/// cancelled contract's tenancy never started, so it can never owe an
/// obligation (see `domain::monthly_obligation`'s module doc comment) —
/// without this, obligations generated ahead of time for a future
/// contract would survive its cancellation: `generate_for_period` already
/// refuses to touch a cancelled contract (so a later call can never clear
/// them), and the list endpoint would keep exposing them as billable.
/// Also deletes every `payment_allocations` row for this contract
/// (`db::payment_allocations::delete_all_for_contract`) — already
/// guaranteed to net to zero per period by the `PaymentsRecorded` check
/// above, so this only clears now-pointless bookkeeping pointing at
/// obligations that no longer exist, not a live balance.
///
/// Also clears all three pending-change slots (`endsOn`/`paymentDueDay`/
/// `monthlyRentAmountMinor`) in the same update. Proposing or cancelling a
/// pending change is only ever allowed on a `confirmed` contract (see
/// `propose_ends_on_change` et al.), so without this a proposal made
/// against a since-cancelled contract could never be cleared again —
/// stuck showing an amber "Navrženo: …" preview forever with no way to
/// dismiss it.
pub async fn cancel(
    pool: &PgPool,
    id: Uuid,
    workspace_id: Uuid,
) -> Result<Option<RentalContract>, CancelContractError> {
    let mut tx = pool.begin().await?;

    let existing = sqlx::query_as::<_, RentalContract>(&format!(
        "SELECT {CONTRACT_COLUMNS} FROM rental_contracts WHERE id = $1 AND workspace_id = $2 FOR UPDATE"
    ))
    .bind(id)
    .bind(workspace_id)
    .fetch_optional(&mut *tx)
    .await?;

    let Some(existing) = existing else {
        return Ok(None);
    };
    if existing.status == "cancelled" {
        tx.commit().await?;
        return Ok(Some(existing));
    }
    if existing.status == "terminated" {
        return Err(CancelContractError::InvalidTransition);
    }
    if existing.starts_on <= Utc::now().date_naive() {
        return Err(CancelContractError::InvalidTransition);
    }
    let held_amount_minor: i64 = sqlx::query_scalar(
        "SELECT COALESCE(SUM(amount_minor), 0)::BIGINT\n         FROM deposit_transactions\n         WHERE contract_id = $1 AND workspace_id = $2",
    )
    .bind(id)
    .bind(workspace_id)
    .fetch_one(&mut *tx)
    .await?;
    if held_amount_minor != 0 {
        return Err(CancelContractError::DepositBalanceNotCleared);
    }
    let net_received_payments_minor =
        crate::payments::net_received_amount_minor(&mut *tx, id, workspace_id).await?;
    if net_received_payments_minor != 0 {
        return Err(CancelContractError::PaymentsRecorded);
    }

    let cancelled = sqlx::query_as::<_, RentalContract>(&format!(
        "UPDATE rental_contracts SET status = 'cancelled', updated_at = now(),
             pending_ends_on_is_set = FALSE, pending_ends_on = NULL, pending_ends_on_proposed_at = NULL,
             pending_payment_due_day = NULL, pending_payment_due_day_proposed_at = NULL,
             pending_monthly_rent_amount_minor = NULL, pending_monthly_rent_amount_minor_proposed_at = NULL
         WHERE id = $1 AND workspace_id = $2
         RETURNING {CONTRACT_COLUMNS}"
    ))
    .bind(id)
    .bind(workspace_id)
    .fetch_one(&mut *tx)
    .await?;

    sqlx::query("DELETE FROM monthly_obligations WHERE contract_id = $1 AND workspace_id = $2")
        .bind(id)
        .bind(workspace_id)
        .execute(&mut *tx)
        .await?;
    crate::payment_allocations::delete_all_for_contract(&mut *tx, id, workspace_id).await?;

    // An adjustment's `effectiveOn` only has a lower bound (the contract's
    // own `startsOn`, see `domain::adjustment`'s module doc comment), so
    // one can already exist against a still-upcoming (not yet started)
    // contract — exactly the contract this function only ever cancels.
    // The same "a cancelled tenancy never started, so it can never still
    // appear to owe one" rule `monthly_obligations` above already applies
    // here.
    sqlx::query("DELETE FROM adjustments WHERE contract_id = $1 AND workspace_id = $2")
        .bind(id)
        .bind(workspace_id)
        .execute(&mut *tx)
        .await?;

    tx.commit().await?;
    Ok(Some(cancelled))
}

#[derive(Debug, thiserror::Error)]
pub enum TerminateContractError {
    /// Only a `confirmed` contract can be terminated (an already-terminated
    /// or a cancelled contract cannot be re-terminated).
    #[error("contract is not in a state that can be terminated")]
    InvalidTransition,
    #[error("terminatedOn is invalid for this contract's dates")]
    Validation(Vec<domain::validation::FieldError>),
    #[error(transparent)]
    Database(#[from] sqlx::Error),
}

/// Terminates a confirmed contract as of `terminated_on`: the row's
/// `status` becomes `terminated`, the originally planned `ends_on` is
/// preserved for history, and the exclusion constraint's effective range
/// shortens to `starts_on..=terminated_on` on commit. `terminated_on` is
/// validated against the contract's own `starts_on`/`ends_on` (see
/// `domain::rental_contract::validate_termination`) using the row locked
/// inside this same transaction, so a concurrent update cannot race this
/// check.
///
/// Also deletes every `monthly_obligations` row from the termination
/// month onward, in the same transaction as the status change. Any such
/// row was generated against the contract's *previous* effective end
/// (unbounded or a later `ends_on`); the termination month itself needs
/// re-proration to the shorter occupied window, and every later month is
/// now entirely outside it — see `domain::monthly_obligation`'s module
/// doc comment for that window. Earlier months are unaffected by
/// termination and are left untouched. This mirrors why `cancel` clears
/// a contract's obligations outright: on-demand generation has no way to
/// refresh a row on its own once the terms it was computed from change.
/// The same delete extends to `payment_allocations` from that month
/// onward too (`db::payment_allocations::delete_from_period_onward`) — if
/// the termination month's proration shrinks its expected total below
/// what a payment already allocated to it, that excess would otherwise
/// stay permanently over-counted against a period that no longer owes it,
/// with no way to reallocate it until a future PR builds manual
/// reallocation. Deleting the stale allocation instead surfaces that
/// excess again as the payment's own unallocated remainder.
///
/// Also clears all three pending-change slots in the same update — see
/// [`cancel`]'s doc comment for why: only a `confirmed` contract can ever
/// have one proposed or cancelled, so a proposal against a since-
/// terminated contract would otherwise be stranded forever.
pub async fn terminate(
    pool: &PgPool,
    id: Uuid,
    workspace_id: Uuid,
    terminated_on: NaiveDate,
) -> Result<Option<RentalContract>, TerminateContractError> {
    let mut tx = pool.begin().await?;

    let existing = sqlx::query_as::<_, RentalContract>(&format!(
        "SELECT {CONTRACT_COLUMNS} FROM rental_contracts WHERE id = $1 AND workspace_id = $2 FOR UPDATE"
    ))
    .bind(id)
    .bind(workspace_id)
    .fetch_optional(&mut *tx)
    .await?;

    let Some(existing) = existing else {
        return Ok(None);
    };
    if existing.status != "confirmed" {
        return Err(TerminateContractError::InvalidTransition);
    }

    domain::rental_contract::validate_termination(
        existing.starts_on,
        existing.ends_on,
        terminated_on,
    )
    .map_err(TerminateContractError::Validation)?;

    let terminated = sqlx::query_as::<_, RentalContract>(&format!(
        "UPDATE rental_contracts SET status = 'terminated', terminated_on = $1, updated_at = now(),
             pending_ends_on_is_set = FALSE, pending_ends_on = NULL, pending_ends_on_proposed_at = NULL,
             pending_payment_due_day = NULL, pending_payment_due_day_proposed_at = NULL,
             pending_monthly_rent_amount_minor = NULL, pending_monthly_rent_amount_minor_proposed_at = NULL
         WHERE id = $2 AND workspace_id = $3
         RETURNING {CONTRACT_COLUMNS}"
    ))
    .bind(terminated_on)
    .bind(id)
    .bind(workspace_id)
    .fetch_one(&mut *tx)
    .await?;

    sqlx::query(
        "DELETE FROM monthly_obligations
         WHERE contract_id = $1 AND workspace_id = $2
           AND period_start >= date_trunc('month', $3::date)::date",
    )
    .bind(id)
    .bind(workspace_id)
    .bind(terminated_on)
    .execute(&mut *tx)
    .await?;
    crate::payment_allocations::delete_from_period_onward(
        &mut *tx,
        id,
        workspace_id,
        terminated_on,
    )
    .await?;

    tx.commit().await?;
    Ok(Some(terminated))
}

// ---------------------------------------------------------------------
// Archive-interaction helpers, shared with `units`/`properties`
// ---------------------------------------------------------------------

/// Whether a unit is currently occupied, or will be in the future, by a
/// contract that hasn't effectively ended yet — used by `units::archive`
/// to block archiving. Generic over `PgExecutor` so it can run inside
/// that function's own transaction, sharing its row locks.
///
/// This counts both a `confirmed` contract whose `ends_on` hasn't passed
/// (or is indefinite) AND a `terminated` contract whose `terminated_on` is
/// today or later — a contract terminated *effective in the future* (e.g.
/// "tenant gave notice, moves out in three months") still occupies the
/// unit right now just as much as a confirmed one would; only a
/// `terminated` contract whose effective end is already in the past is
/// pure history and does not block archival.
pub async fn unit_has_current_or_future_contract<'e, E: sqlx::PgExecutor<'e>>(
    executor: E,
    unit_id: Uuid,
    workspace_id: Uuid,
) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT EXISTS (
             SELECT 1 FROM rental_contracts
             WHERE unit_id = $1 AND workspace_id = $2
               AND (
                   (status = 'confirmed' AND (ends_on IS NULL OR ends_on >= CURRENT_DATE))
                   OR (status = 'terminated' AND terminated_on >= CURRENT_DATE)
               )
         )",
    )
    .bind(unit_id)
    .bind(workspace_id)
    .fetch_one(executor)
    .await
}

/// Whether any unit belonging to a property is currently occupied, or
/// will be in the future — used by `properties::archive` to block
/// archiving (even with a cascade confirmation) the moment any contained
/// unit has such a contract. See
/// [`unit_has_current_or_future_contract`]'s doc comment for exactly
/// which contracts count.
pub async fn property_has_current_or_future_contract<'e, E: sqlx::PgExecutor<'e>>(
    executor: E,
    property_id: Uuid,
    workspace_id: Uuid,
) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT EXISTS (
             SELECT 1 FROM rental_contracts rc
             JOIN units u ON u.id = rc.unit_id AND u.workspace_id = rc.workspace_id
             WHERE u.property_id = $1 AND u.workspace_id = $2
               AND (
                   (rc.status = 'confirmed' AND (rc.ends_on IS NULL OR rc.ends_on >= CURRENT_DATE))
                   OR (rc.status = 'terminated' AND rc.terminated_on >= CURRENT_DATE)
               )
         )",
    )
    .bind(property_id)
    .bind(workspace_id)
    .fetch_one(executor)
    .await
}

/// Whether a person is a party on a rental contract that occupies its
/// unit now, or will in the future — used by `people::archive` to block
/// archiving, the same rule [`unit_has_current_or_future_contract`]
/// enforces for units. Archiving a current or upcoming tenant would leave
/// their contact record read-only while they are still, in reality,
/// renting from this workspace. See that function's doc comment for
/// exactly which contracts count.
pub async fn person_has_current_or_future_contract<'e, E: sqlx::PgExecutor<'e>>(
    executor: E,
    person_id: Uuid,
    workspace_id: Uuid,
) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT EXISTS (
             SELECT 1 FROM rental_contract_parties rcp
             JOIN rental_contracts rc ON rc.id = rcp.contract_id AND rc.workspace_id = rcp.workspace_id
             WHERE rcp.person_id = $1 AND rcp.workspace_id = $2
               AND (
                   (rc.status = 'confirmed' AND (rc.ends_on IS NULL OR rc.ends_on >= CURRENT_DATE))
                   OR (rc.status = 'terminated' AND rc.terminated_on >= CURRENT_DATE)
               )
         )",
    )
    .bind(person_id)
    .bind(workspace_id)
    .fetch_one(executor)
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::test_pool;
    use chrono::Datelike;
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

    async fn create_unit(pool: &PgPool, workspace_id: Uuid) -> Uuid {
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
        units[0].id
    }

    fn sample_person(first_name: &str) -> domain::person::ValidatedPerson {
        validate_new_person(NewPerson {
            first_name: first_name.to_string(),
            last_name: "Novak".to_string(),
            email: Some(format!("{first_name}-{}@example.test", Uuid::new_v4())),
            phone: None,
            date_of_birth: None,
            address: None,
            note: None,
        })
        .unwrap()
    }

    fn sample_contract(
        unit_id: Uuid,
        starts_on: NaiveDate,
        ends_on: Option<NaiveDate>,
    ) -> ValidatedRentalContract {
        validate_new_rental_contract(NewRentalContract {
            unit_id,
            contract_number: None,
            starts_on,
            ends_on,
            monthly_rent_amount_minor: 1_450_000,
            currency_code: "CZK".to_string(),
            payment_due_day: 15,
            required_deposit_amount_minor: 2_900_000,
            note: None,
        })
        .unwrap()
    }

    fn one_new_tenant_party() -> Vec<PartyInput> {
        vec![PartyInput {
            person: PartyPersonInput::New(Box::new(sample_person("Jan"))),
            is_primary_contact: true,
        }]
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn creates_a_contract_with_a_brand_new_inline_person() {
        let pool = test_pool().await;
        let workspace_id = create_workspace(&pool).await;
        let unit_id = create_unit(&pool, workspace_id).await;
        let contract = sample_contract(
            unit_id,
            NaiveDate::from_ymd_opt(2027, 1, 1).unwrap(),
            Some(NaiveDate::from_ymd_opt(2027, 12, 31).unwrap()),
        );

        let (created, parties) =
            create_with_parties(&pool, workspace_id, &contract, &one_new_tenant_party())
                .await
                .unwrap();

        assert_eq!(created.workspace_id, workspace_id);
        assert_eq!(created.status, "confirmed");
        assert_eq!(parties.len(), 1);
        assert!(parties[0].is_primary_contact);
        assert_eq!(parties[0].first_name, "Jan");

        // The inline person must actually have been persisted as a real,
        // active person — not just referenced ephemerally.
        let person =
            crate::people::find_by_id_and_workspace(&pool, parties[0].person_id, workspace_id)
                .await
                .unwrap()
                .unwrap();
        assert_eq!(person.status, "active");
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn creates_a_contract_with_an_existing_person() {
        let pool = test_pool().await;
        let workspace_id = create_workspace(&pool).await;
        let unit_id = create_unit(&pool, workspace_id).await;
        let existing = crate::people::create(&pool, workspace_id, &sample_person("Eva"))
            .await
            .unwrap();
        let contract = sample_contract(unit_id, NaiveDate::from_ymd_opt(2027, 1, 1).unwrap(), None);
        let parties = vec![PartyInput {
            person: PartyPersonInput::Existing(existing.id),
            is_primary_contact: true,
        }];

        let (_created, party_rows) = create_with_parties(&pool, workspace_id, &contract, &parties)
            .await
            .unwrap();
        assert_eq!(party_rows.len(), 1);
        assert_eq!(party_rows[0].person_id, existing.id);
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn creates_a_contract_with_multiple_tenants_and_exactly_one_primary_contact() {
        let pool = test_pool().await;
        let workspace_id = create_workspace(&pool).await;
        let unit_id = create_unit(&pool, workspace_id).await;
        let existing = crate::people::create(&pool, workspace_id, &sample_person("Existing"))
            .await
            .unwrap();
        let contract = sample_contract(unit_id, NaiveDate::from_ymd_opt(2027, 1, 1).unwrap(), None);
        let parties = vec![
            PartyInput {
                person: PartyPersonInput::New(Box::new(sample_person("New"))),
                is_primary_contact: true,
            },
            PartyInput {
                person: PartyPersonInput::Existing(existing.id),
                is_primary_contact: false,
            },
        ];

        let (created, party_rows) = create_with_parties(&pool, workspace_id, &contract, &parties)
            .await
            .unwrap();
        assert_eq!(party_rows.len(), 2);
        let primary_count = party_rows.iter().filter(|p| p.is_primary_contact).count();
        assert_eq!(primary_count, 1);

        let parties_in_db =
            list_parties_with_person_for_contracts(&pool, &[created.id], workspace_id)
                .await
                .unwrap();
        assert_eq!(parties_in_db.len(), 2);
    }

    /// `create_with_parties` validates every `Existing` party reference
    /// before inserting any `New` party's person row — cheaper than
    /// inserting first and rolling back, and it means this specific
    /// failure never has anything to roll back in the first place. See
    /// [`rolls_back_the_whole_contract_when_the_contract_insert_fails_on_overlap`]
    /// below for a case that *does* insert something first and proves the
    /// rollback undoes it.
    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn rejects_an_invalid_existing_party_before_persisting_anything() {
        let pool = test_pool().await;
        let workspace_id = create_workspace(&pool).await;
        let unit_id = create_unit(&pool, workspace_id).await;
        let contract = sample_contract(unit_id, NaiveDate::from_ymd_opt(2027, 1, 1).unwrap(), None);
        let parties = vec![
            PartyInput {
                person: PartyPersonInput::New(Box::new(sample_person("New"))),
                is_primary_contact: true,
            },
            PartyInput {
                person: PartyPersonInput::Existing(Uuid::new_v4()),
                is_primary_contact: false,
            },
        ];

        let result = create_with_parties(&pool, workspace_id, &contract, &parties).await;
        assert!(matches!(
            result,
            Err(CreateContractError::PersonNotFound { party_index: 1 })
        ));

        // Nothing must have been persisted: neither the contract nor the
        // inline "New" person from earlier in the same request.
        let contracts = list_for_unit(&pool, unit_id, workspace_id).await.unwrap();
        assert!(contracts.is_empty());
        let people = crate::people::list_for_workspace(
            &pool,
            workspace_id,
            crate::people::PersonStatusFilter::All,
        )
        .await
        .unwrap();
        assert!(people.is_empty());
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn rejects_an_archived_existing_person() {
        let pool = test_pool().await;
        let workspace_id = create_workspace(&pool).await;
        let unit_id = create_unit(&pool, workspace_id).await;
        let archived = crate::people::create(&pool, workspace_id, &sample_person("Archived"))
            .await
            .unwrap();
        crate::people::archive(&pool, archived.id, workspace_id)
            .await
            .unwrap();

        let contract = sample_contract(unit_id, NaiveDate::from_ymd_opt(2027, 1, 1).unwrap(), None);
        let parties = vec![PartyInput {
            person: PartyPersonInput::Existing(archived.id),
            is_primary_contact: true,
        }];

        let result = create_with_parties(&pool, workspace_id, &contract, &parties).await;
        assert!(matches!(
            result,
            Err(CreateContractError::PersonArchived { party_index: 0 })
        ));
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn rolls_back_the_whole_contract_when_the_contract_insert_fails_on_overlap() {
        let pool = test_pool().await;
        let workspace_id = create_workspace(&pool).await;
        let unit_id = create_unit(&pool, workspace_id).await;

        let first = sample_contract(
            unit_id,
            NaiveDate::from_ymd_opt(2027, 1, 1).unwrap(),
            Some(NaiveDate::from_ymd_opt(2027, 12, 31).unwrap()),
        );
        create_with_parties(&pool, workspace_id, &first, &one_new_tenant_party())
            .await
            .unwrap();

        let overlapping = sample_contract(
            unit_id,
            NaiveDate::from_ymd_opt(2027, 6, 1).unwrap(),
            Some(NaiveDate::from_ymd_opt(2028, 6, 1).unwrap()),
        );
        let result =
            create_with_parties(&pool, workspace_id, &overlapping, &one_new_tenant_party()).await;
        assert!(matches!(result, Err(CreateContractError::PeriodConflict)));

        // The second attempt's inline person must not have been persisted
        // either — the whole transaction rolled back.
        let people = crate::people::list_for_workspace(
            &pool,
            workspace_id,
            crate::people::PersonStatusFilter::All,
        )
        .await
        .unwrap();
        assert_eq!(
            people.len(),
            1,
            "only the first contract's tenant must exist"
        );
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn adjacent_contracts_are_accepted_but_overlapping_ones_are_not() {
        let pool = test_pool().await;
        let workspace_id = create_workspace(&pool).await;
        let unit_id = create_unit(&pool, workspace_id).await;

        let first = sample_contract(
            unit_id,
            NaiveDate::from_ymd_opt(2027, 1, 1).unwrap(),
            Some(NaiveDate::from_ymd_opt(2027, 12, 31).unwrap()),
        );
        create_with_parties(&pool, workspace_id, &first, &one_new_tenant_party())
            .await
            .unwrap();

        let adjacent = sample_contract(unit_id, NaiveDate::from_ymd_opt(2028, 1, 1).unwrap(), None);
        let adjacent_result =
            create_with_parties(&pool, workspace_id, &adjacent, &one_new_tenant_party()).await;
        assert!(
            adjacent_result.is_ok(),
            "adjacent contracts must not conflict"
        );
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn an_indefinite_contract_blocks_any_later_overlapping_contract() {
        let pool = test_pool().await;
        let workspace_id = create_workspace(&pool).await;
        let unit_id = create_unit(&pool, workspace_id).await;

        let indefinite =
            sample_contract(unit_id, NaiveDate::from_ymd_opt(2027, 1, 1).unwrap(), None);
        create_with_parties(&pool, workspace_id, &indefinite, &one_new_tenant_party())
            .await
            .unwrap();

        let far_future =
            sample_contract(unit_id, NaiveDate::from_ymd_opt(2099, 1, 1).unwrap(), None);
        let result =
            create_with_parties(&pool, workspace_id, &far_future, &one_new_tenant_party()).await;
        assert!(matches!(result, Err(CreateContractError::PeriodConflict)));
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn a_cancelled_contract_does_not_block_a_new_overlapping_contract() {
        let pool = test_pool().await;
        let workspace_id = create_workspace(&pool).await;
        let unit_id = create_unit(&pool, workspace_id).await;

        let contract = sample_contract(
            unit_id,
            NaiveDate::from_ymd_opt(2027, 1, 1).unwrap(),
            Some(NaiveDate::from_ymd_opt(2027, 12, 31).unwrap()),
        );
        let (created, _) =
            create_with_parties(&pool, workspace_id, &contract, &one_new_tenant_party())
                .await
                .unwrap();
        cancel(&pool, created.id, workspace_id).await.unwrap();

        let overlapping = sample_contract(
            unit_id,
            NaiveDate::from_ymd_opt(2027, 6, 1).unwrap(),
            Some(NaiveDate::from_ymd_opt(2027, 12, 31).unwrap()),
        );
        let result =
            create_with_parties(&pool, workspace_id, &overlapping, &one_new_tenant_party()).await;
        assert!(
            result.is_ok(),
            "a cancelled contract must not block occupancy"
        );
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn a_terminated_contract_blocks_only_its_historical_interval() {
        let pool = test_pool().await;
        let workspace_id = create_workspace(&pool).await;
        let unit_id = create_unit(&pool, workspace_id).await;

        let contract = sample_contract(
            unit_id,
            NaiveDate::from_ymd_opt(2027, 1, 1).unwrap(),
            Some(NaiveDate::from_ymd_opt(2027, 12, 31).unwrap()),
        );
        let (created, _) =
            create_with_parties(&pool, workspace_id, &contract, &one_new_tenant_party())
                .await
                .unwrap();
        terminate(
            &pool,
            created.id,
            workspace_id,
            NaiveDate::from_ymd_opt(2027, 6, 30).unwrap(),
        )
        .await
        .unwrap()
        .unwrap();

        // Starting right after the termination date succeeds...
        let after = sample_contract(
            unit_id,
            NaiveDate::from_ymd_opt(2027, 7, 1).unwrap(),
            Some(NaiveDate::from_ymd_opt(2027, 12, 31).unwrap()),
        );
        assert!(
            create_with_parties(&pool, workspace_id, &after, &one_new_tenant_party())
                .await
                .is_ok()
        );

        // ...but one overlapping the terminated contract's historical
        // interval does not.
        let overlapping_history = sample_contract(
            unit_id,
            NaiveDate::from_ymd_opt(2027, 6, 15).unwrap(),
            Some(NaiveDate::from_ymd_opt(2027, 6, 20).unwrap()),
        );
        let result = create_with_parties(
            &pool,
            workspace_id,
            &overlapping_history,
            &one_new_tenant_party(),
        )
        .await;
        assert!(matches!(result, Err(CreateContractError::PeriodConflict)));
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn concurrent_overlapping_contract_creation_allows_only_one_success() {
        let pool = test_pool().await;
        let workspace_id = create_workspace(&pool).await;
        let unit_id = create_unit(&pool, workspace_id).await;

        let starts_on = NaiveDate::from_ymd_opt(2027, 1, 1).unwrap();
        let ends_on = Some(NaiveDate::from_ymd_opt(2027, 12, 31).unwrap());

        let pool_a = pool.clone();
        let contract_a = sample_contract(unit_id, starts_on, ends_on);
        let parties_a = one_new_tenant_party();
        let task_a = tokio::spawn(async move {
            create_with_parties(&pool_a, workspace_id, &contract_a, &parties_a).await
        });

        let pool_b = pool.clone();
        let contract_b = sample_contract(unit_id, starts_on, ends_on);
        let parties_b = one_new_tenant_party();
        let task_b = tokio::spawn(async move {
            create_with_parties(&pool_b, workspace_id, &contract_b, &parties_b).await
        });

        let (result_a, result_b) = tokio::join!(task_a, task_b);
        let successes = [result_a.unwrap(), result_b.unwrap()]
            .into_iter()
            .filter(|r| r.is_ok())
            .count();
        assert_eq!(
            successes, 1,
            "exactly one of two concurrent overlapping creations must succeed"
        );
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn cancel_is_idempotent_and_preserves_history() {
        let pool = test_pool().await;
        let workspace_id = create_workspace(&pool).await;
        let unit_id = create_unit(&pool, workspace_id).await;
        let contract = sample_contract(unit_id, NaiveDate::from_ymd_opt(2027, 1, 1).unwrap(), None);
        let (created, _) =
            create_with_parties(&pool, workspace_id, &contract, &one_new_tenant_party())
                .await
                .unwrap();

        let first = cancel(&pool, created.id, workspace_id)
            .await
            .unwrap()
            .unwrap();
        let second = cancel(&pool, created.id, workspace_id)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(first.status, "cancelled");
        assert_eq!(second.status, "cancelled");

        let parties = list_parties_with_person_for_contracts(&pool, &[created.id], workspace_id)
            .await
            .unwrap();
        assert_eq!(parties.len(), 1, "cancelling must preserve party rows");
    }

    /// A future contract can have obligations generated ahead of time
    /// before it's ever cancelled — cancelling it must clear them, since
    /// a cancelled tenancy never started and so can never owe one (see
    /// `cancel`'s doc comment; this is the exact scenario a Codex review
    /// on PR #74 flagged).
    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn cancel_clears_obligations_generated_ahead_of_the_contracts_start() {
        let pool = test_pool().await;
        let workspace_id = create_workspace(&pool).await;
        let unit_id = create_unit(&pool, workspace_id).await;
        let future_start = Utc::now().date_naive() + chrono::Duration::days(60);
        let contract = sample_contract(unit_id, future_start, None);
        let (created, _) =
            create_with_parties(&pool, workspace_id, &contract, &one_new_tenant_party())
                .await
                .unwrap();

        let period = NaiveDate::from_ymd_opt(future_start.year(), future_start.month(), 1).unwrap();
        let generated = crate::monthly_obligations::generate_for_period(
            &pool,
            created.id,
            workspace_id,
            period,
        )
        .await
        .unwrap();
        assert!(
            !generated.is_empty(),
            "a future contract still owes a rent fallback"
        );

        cancel(&pool, created.id, workspace_id).await.unwrap();

        let remaining =
            crate::monthly_obligations::list_for_contract(&pool, created.id, workspace_id)
                .await
                .unwrap();
        assert!(
            remaining.is_empty(),
            "a cancelled contract's tenancy never started and can never owe an obligation"
        );
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn cancel_clears_adjustments_created_ahead_of_the_contracts_start() {
        let pool = test_pool().await;
        let workspace_id = create_workspace(&pool).await;
        let unit_id = create_unit(&pool, workspace_id).await;
        let future_start = Utc::now().date_naive() + chrono::Duration::days(60);
        let contract = sample_contract(unit_id, future_start, None);
        let (created, _) =
            create_with_parties(&pool, workspace_id, &contract, &one_new_tenant_party())
                .await
                .unwrap();

        // An adjustment's `effectiveOn` only has a lower bound (the
        // contract's own `startsOn`), so one can already exist against a
        // still-upcoming contract, before it is ever cancelled.
        let adjustment =
            domain::adjustment::validate_new_adjustment(domain::adjustment::NewAdjustment {
                kind: domain::adjustment::AdjustmentKind::Debit,
                amount_minor: 5_000,
                currency_code: "CZK".to_string(),
                effective_on: future_start,
                reason: "Late payment fee".to_string(),
            })
            .unwrap();
        crate::adjustments::create(&pool, created.id, workspace_id, &adjustment)
            .await
            .unwrap();

        cancel(&pool, created.id, workspace_id).await.unwrap();

        let remaining = crate::adjustments::list_for_contract(&pool, created.id, workspace_id)
            .await
            .unwrap();
        assert!(
            remaining.is_empty(),
            "a cancelled contract's tenancy never started and can never owe an adjustment"
        );
    }

    /// A pending change can already exist against a still-upcoming
    /// contract before it is ever cancelled (proposing/cancelling one only
    /// requires `status == "confirmed"`, not that the tenancy has started)
    /// — cancelling must clear all three slots, since a cancelled
    /// contract can never propose or cancel a pending change again (both
    /// paths reject a non-`confirmed` status), so a proposal left behind
    /// would otherwise be stranded forever.
    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn cancel_clears_pending_changes() {
        let pool = test_pool().await;
        let workspace_id = create_workspace(&pool).await;
        let unit_id = create_unit(&pool, workspace_id).await;
        let future_start = Utc::now().date_naive() + chrono::Duration::days(60);
        let contract = sample_contract(unit_id, future_start, None);
        let (created, _) =
            create_with_parties(&pool, workspace_id, &contract, &one_new_tenant_party())
                .await
                .unwrap();

        let ends_on_change = domain::rental_contract::validate_proposed_ends_on_change(
            contract.starts_on,
            contract.ends_on,
            domain::rental_contract::ProposedEndsOnChange {
                ends_on: Some(future_start + chrono::Duration::days(365)),
            },
        )
        .unwrap();
        propose_ends_on_change(&pool, created.id, workspace_id, &ends_on_change)
            .await
            .unwrap();
        let due_day_change = domain::rental_contract::validate_proposed_payment_due_day_change(
            contract.payment_due_day,
            domain::rental_contract::ProposedPaymentDueDayChange {
                payment_due_day: 20,
            },
        )
        .unwrap();
        propose_payment_due_day_change(&pool, created.id, workspace_id, &due_day_change)
            .await
            .unwrap();
        let rent_change = domain::rental_contract::validate_proposed_monthly_rent_amount_change(
            contract.monthly_rent_amount_minor,
            domain::rental_contract::ProposedMonthlyRentAmountChange {
                monthly_rent_amount_minor: 1_600_000,
            },
        )
        .unwrap();
        propose_monthly_rent_amount_change(&pool, created.id, workspace_id, &rent_change)
            .await
            .unwrap();

        let cancelled = cancel(&pool, created.id, workspace_id)
            .await
            .unwrap()
            .unwrap();
        assert!(!cancelled.pending_ends_on_is_set);
        assert_eq!(cancelled.pending_ends_on, None);
        assert!(cancelled.pending_ends_on_proposed_at.is_none());
        assert_eq!(cancelled.pending_payment_due_day, None);
        assert!(cancelled.pending_payment_due_day_proposed_at.is_none());
        assert_eq!(cancelled.pending_monthly_rent_amount_minor, None);
        assert!(cancelled
            .pending_monthly_rent_amount_minor_proposed_at
            .is_none());
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn a_terminated_contract_cannot_be_cancelled() {
        let pool = test_pool().await;
        let workspace_id = create_workspace(&pool).await;
        let unit_id = create_unit(&pool, workspace_id).await;
        let contract = sample_contract(
            unit_id,
            NaiveDate::from_ymd_opt(2027, 1, 1).unwrap(),
            Some(NaiveDate::from_ymd_opt(2027, 12, 31).unwrap()),
        );
        let (created, _) =
            create_with_parties(&pool, workspace_id, &contract, &one_new_tenant_party())
                .await
                .unwrap();
        terminate(
            &pool,
            created.id,
            workspace_id,
            NaiveDate::from_ymd_opt(2027, 6, 30).unwrap(),
        )
        .await
        .unwrap();

        let result = cancel(&pool, created.id, workspace_id).await;
        assert!(matches!(
            result,
            Err(CancelContractError::InvalidTransition)
        ));
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn a_contract_that_has_already_started_cannot_be_cancelled() {
        let pool = test_pool().await;
        let workspace_id = create_workspace(&pool).await;
        let unit_id = create_unit(&pool, workspace_id).await;
        let past_start = Utc::now().date_naive() - chrono::Duration::days(30);
        let contract = sample_contract(unit_id, past_start, None);
        let (created, _) =
            create_with_parties(&pool, workspace_id, &contract, &one_new_tenant_party())
                .await
                .unwrap();

        let result = cancel(&pool, created.id, workspace_id).await;
        assert!(matches!(
            result,
            Err(CancelContractError::InvalidTransition)
        ));

        let still_confirmed = find_by_id_and_workspace(&pool, created.id, workspace_id)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(
            still_confirmed.status, "confirmed",
            "a rejected cancel must not change the contract's status"
        );
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn terminate_rejects_a_date_before_the_contracts_start() {
        let pool = test_pool().await;
        let workspace_id = create_workspace(&pool).await;
        let unit_id = create_unit(&pool, workspace_id).await;
        let contract = sample_contract(unit_id, NaiveDate::from_ymd_opt(2027, 1, 1).unwrap(), None);
        let (created, _) =
            create_with_parties(&pool, workspace_id, &contract, &one_new_tenant_party())
                .await
                .unwrap();

        let result = terminate(
            &pool,
            created.id,
            workspace_id,
            NaiveDate::from_ymd_opt(2026, 1, 1).unwrap(),
        )
        .await;
        assert!(matches!(result, Err(TerminateContractError::Validation(_))));
    }

    /// Obligations generated before termination for the termination month
    /// (which needs re-proration to the shortened window) and for months
    /// entirely after it (which the contract no longer occupies at all)
    /// must not survive — see `terminate`'s doc comment. An earlier
    /// month, unaffected by the termination, is left untouched.
    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn terminate_clears_obligations_from_the_termination_month_onward() {
        let pool = test_pool().await;
        let workspace_id = create_workspace(&pool).await;
        let unit_id = create_unit(&pool, workspace_id).await;
        let contract = sample_contract(unit_id, NaiveDate::from_ymd_opt(2027, 1, 1).unwrap(), None);
        let (created, _) =
            create_with_parties(&pool, workspace_id, &contract, &one_new_tenant_party())
                .await
                .unwrap();

        for period in [
            NaiveDate::from_ymd_opt(2027, 3, 1).unwrap(),
            NaiveDate::from_ymd_opt(2027, 6, 1).unwrap(),
            NaiveDate::from_ymd_opt(2027, 9, 1).unwrap(),
        ] {
            crate::monthly_obligations::generate_for_period(
                &pool,
                created.id,
                workspace_id,
                period,
            )
            .await
            .unwrap();
        }

        terminate(
            &pool,
            created.id,
            workspace_id,
            NaiveDate::from_ymd_opt(2027, 6, 10).unwrap(),
        )
        .await
        .unwrap();

        let remaining =
            crate::monthly_obligations::list_for_contract(&pool, created.id, workspace_id)
                .await
                .unwrap();
        assert_eq!(
            remaining.len(),
            1,
            "only March (before the termination month) should survive"
        );
        assert_eq!(
            remaining[0].period_start,
            NaiveDate::from_ymd_opt(2027, 3, 1).unwrap()
        );

        // Regenerating June now correctly prorates to the shortened window.
        let regenerated = crate::monthly_obligations::generate_for_period(
            &pool,
            created.id,
            workspace_id,
            NaiveDate::from_ymd_opt(2027, 6, 1).unwrap(),
        )
        .await
        .unwrap();
        assert_eq!(regenerated.len(), 1);
        assert!(regenerated[0].is_prorated);
    }

    /// The exact scenario a stale allocation would strand money in: a
    /// payment fully allocates June's un-prorated total, then the
    /// contract is terminated mid-June, shrinking June's expected total
    /// well below what's already allocated to it. Without also deleting
    /// `payment_allocations` alongside `monthly_obligations`, that excess
    /// would stay permanently locked against a period that no longer owes
    /// it — this test proves it's cleared instead, leaving the money
    /// visible again as the payment's own unallocated remainder.
    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn terminate_clears_stranded_payment_allocations_from_the_termination_month_onward() {
        let pool = test_pool().await;
        let workspace_id = create_workspace(&pool).await;
        let unit_id = create_unit(&pool, workspace_id).await;
        let contract = sample_contract(unit_id, NaiveDate::from_ymd_opt(2027, 1, 1).unwrap(), None);
        let (created, _) =
            create_with_parties(&pool, workspace_id, &contract, &one_new_tenant_party())
                .await
                .unwrap();
        let june = NaiveDate::from_ymd_opt(2027, 6, 1).unwrap();
        crate::monthly_obligations::generate_for_period(&pool, created.id, workspace_id, june)
            .await
            .unwrap();

        let payment = domain::payment::validate_new_payment(
            domain::payment::NewPayment {
                amount_minor: 1_450_000,
                currency_code: "CZK".to_string(),
                received_on: NaiveDate::from_ymd_opt(2027, 6, 1).unwrap(),
                method: domain::payment::PaymentMethod::BankTransfer,
                reference: None,
                note: None,
            },
            NaiveDate::from_ymd_opt(2027, 6, 1).unwrap(),
        )
        .unwrap();
        let (recorded, allocations_before) =
            crate::payments::create(&pool, created.id, workspace_id, &payment)
                .await
                .unwrap();
        assert_eq!(allocations_before.len(), 1);
        assert_eq!(allocations_before[0].amount_minor, 1_450_000);

        terminate(
            &pool,
            created.id,
            workspace_id,
            NaiveDate::from_ymd_opt(2027, 6, 10).unwrap(),
        )
        .await
        .unwrap();

        let allocations_after =
            crate::payment_allocations::list_for_payment(&pool, recorded.id, workspace_id)
                .await
                .unwrap();
        assert!(
            allocations_after.is_empty(),
            "the stale June allocation must be cleared alongside its obligation"
        );

        crate::monthly_obligations::generate_for_period(&pool, created.id, workspace_id, june)
            .await
            .unwrap();
        let periods = crate::payment_allocations::outstanding_periods_for_contract(
            &pool,
            created.id,
            workspace_id,
        )
        .await
        .unwrap();
        let june_balance = periods.iter().find(|p| p.period_start == june).unwrap();
        assert!(
            june_balance.expected_amount_minor < 1_450_000,
            "June's prorated total must be less than the full month it was terminated mid-way through"
        );
        assert_eq!(
            june_balance.already_allocated_amount_minor, 0,
            "the cleared allocation must not still count toward the reprorated period"
        );
    }

    /// See `cancel_clears_pending_changes`'s doc comment for why this
    /// matters — `terminate` is the other path that can permanently lock
    /// a contract out of `propose_*_change`/`cancel_pending_*_change`
    /// (both require `status == "confirmed"`), so it must clear the same
    /// three slots.
    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn terminate_clears_pending_changes() {
        let pool = test_pool().await;
        let workspace_id = create_workspace(&pool).await;
        let unit_id = create_unit(&pool, workspace_id).await;
        let contract = sample_contract(unit_id, NaiveDate::from_ymd_opt(2027, 1, 1).unwrap(), None);
        let (created, _) =
            create_with_parties(&pool, workspace_id, &contract, &one_new_tenant_party())
                .await
                .unwrap();

        let due_day_change = domain::rental_contract::validate_proposed_payment_due_day_change(
            contract.payment_due_day,
            domain::rental_contract::ProposedPaymentDueDayChange {
                payment_due_day: 20,
            },
        )
        .unwrap();
        propose_payment_due_day_change(&pool, created.id, workspace_id, &due_day_change)
            .await
            .unwrap();
        let rent_change = domain::rental_contract::validate_proposed_monthly_rent_amount_change(
            contract.monthly_rent_amount_minor,
            domain::rental_contract::ProposedMonthlyRentAmountChange {
                monthly_rent_amount_minor: 1_600_000,
            },
        )
        .unwrap();
        propose_monthly_rent_amount_change(&pool, created.id, workspace_id, &rent_change)
            .await
            .unwrap();

        let terminated = terminate(
            &pool,
            created.id,
            workspace_id,
            NaiveDate::from_ymd_opt(2027, 6, 10).unwrap(),
        )
        .await
        .unwrap()
        .unwrap();
        assert_eq!(terminated.pending_payment_due_day, None);
        assert!(terminated.pending_payment_due_day_proposed_at.is_none());
        assert_eq!(terminated.pending_monthly_rent_amount_minor, None);
        assert!(terminated
            .pending_monthly_rent_amount_minor_proposed_at
            .is_none());
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn terminate_and_cancel_are_isolated_by_workspace() {
        let pool = test_pool().await;
        let workspace_a = create_workspace(&pool).await;
        let workspace_b = create_workspace(&pool).await;
        let unit_id = create_unit(&pool, workspace_a).await;
        let contract = sample_contract(unit_id, NaiveDate::from_ymd_opt(2027, 1, 1).unwrap(), None);
        let (created, _) =
            create_with_parties(&pool, workspace_a, &contract, &one_new_tenant_party())
                .await
                .unwrap();

        assert!(cancel(&pool, created.id, workspace_b)
            .await
            .unwrap()
            .is_none());
        assert!(terminate(
            &pool,
            created.id,
            workspace_b,
            NaiveDate::from_ymd_opt(2027, 6, 1).unwrap()
        )
        .await
        .unwrap()
        .is_none());

        let still_confirmed = find_by_id_and_workspace(&pool, created.id, workspace_a)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(still_confirmed.status, "confirmed");
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn propose_ends_on_change_sets_and_replaces_the_pending_slot() {
        let pool = test_pool().await;
        let workspace_id = create_workspace(&pool).await;
        let unit_id = create_unit(&pool, workspace_id).await;
        let contract = sample_contract(
            unit_id,
            NaiveDate::from_ymd_opt(2027, 1, 1).unwrap(),
            Some(NaiveDate::from_ymd_opt(2027, 12, 31).unwrap()),
        );
        let (created, _) =
            create_with_parties(&pool, workspace_id, &contract, &one_new_tenant_party())
                .await
                .unwrap();

        let change = domain::rental_contract::validate_proposed_ends_on_change(
            contract.starts_on,
            contract.ends_on,
            domain::rental_contract::ProposedEndsOnChange {
                ends_on: Some(NaiveDate::from_ymd_opt(2028, 12, 31).unwrap()),
            },
        )
        .unwrap();
        let updated = propose_ends_on_change(&pool, created.id, workspace_id, &change)
            .await
            .unwrap()
            .unwrap();
        assert!(updated.pending_ends_on_is_set);
        assert_eq!(
            updated.pending_ends_on,
            Some(NaiveDate::from_ymd_opt(2028, 12, 31).unwrap())
        );
        assert!(updated.pending_ends_on_proposed_at.is_some());

        // Proposing again replaces the slot rather than accumulating
        // history — a contract only ever has one live proposal per field.
        let replacement = domain::rental_contract::validate_proposed_ends_on_change(
            contract.starts_on,
            contract.ends_on,
            domain::rental_contract::ProposedEndsOnChange { ends_on: None },
        )
        .unwrap();
        let replaced = propose_ends_on_change(&pool, created.id, workspace_id, &replacement)
            .await
            .unwrap()
            .unwrap();
        assert!(replaced.pending_ends_on_is_set);
        assert_eq!(replaced.pending_ends_on, None);
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn cancel_pending_ends_on_change_clears_the_slot() {
        let pool = test_pool().await;
        let workspace_id = create_workspace(&pool).await;
        let unit_id = create_unit(&pool, workspace_id).await;
        let contract = sample_contract(unit_id, NaiveDate::from_ymd_opt(2027, 1, 1).unwrap(), None);
        let (created, _) =
            create_with_parties(&pool, workspace_id, &contract, &one_new_tenant_party())
                .await
                .unwrap();

        let change = domain::rental_contract::validate_proposed_ends_on_change(
            contract.starts_on,
            contract.ends_on,
            domain::rental_contract::ProposedEndsOnChange {
                ends_on: Some(NaiveDate::from_ymd_opt(2028, 12, 31).unwrap()),
            },
        )
        .unwrap();
        propose_ends_on_change(&pool, created.id, workspace_id, &change)
            .await
            .unwrap();

        let cancelled = cancel_pending_ends_on_change(&pool, created.id, workspace_id)
            .await
            .unwrap()
            .unwrap();
        assert!(!cancelled.pending_ends_on_is_set);
        assert_eq!(cancelled.pending_ends_on, None);
        assert!(cancelled.pending_ends_on_proposed_at.is_none());
    }

    /// Cancelling with nothing pending is a documented no-op (see
    /// `cancel_pending_ends_on_change`'s doc comment) — a landlord
    /// re-clicking "Zrušit" (or a retried request) must not error just
    /// because the slot was already empty.
    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn cancelling_a_pending_change_with_nothing_pending_is_a_no_op() {
        let pool = test_pool().await;
        let workspace_id = create_workspace(&pool).await;
        let unit_id = create_unit(&pool, workspace_id).await;
        let contract = sample_contract(unit_id, NaiveDate::from_ymd_opt(2027, 1, 1).unwrap(), None);
        let (created, _) =
            create_with_parties(&pool, workspace_id, &contract, &one_new_tenant_party())
                .await
                .unwrap();

        let ends_on_result = cancel_pending_ends_on_change(&pool, created.id, workspace_id)
            .await
            .unwrap()
            .unwrap();
        assert!(!ends_on_result.pending_ends_on_is_set);

        let due_day_result = cancel_pending_payment_due_day_change(&pool, created.id, workspace_id)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(due_day_result.pending_payment_due_day, None);

        let rent_result =
            cancel_pending_monthly_rent_amount_change(&pool, created.id, workspace_id)
                .await
                .unwrap()
                .unwrap();
        assert_eq!(rent_result.pending_monthly_rent_amount_minor, None);
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn propose_ends_on_change_rejects_a_non_confirmed_contract() {
        let pool = test_pool().await;
        let workspace_id = create_workspace(&pool).await;
        let unit_id = create_unit(&pool, workspace_id).await;
        // Cancellation requires starts_on to still be in the future
        // relative to today.
        let future_start = Utc::now().date_naive() + chrono::Duration::days(60);
        let contract = sample_contract(unit_id, future_start, None);
        let (created, _) =
            create_with_parties(&pool, workspace_id, &contract, &one_new_tenant_party())
                .await
                .unwrap();
        cancel(&pool, created.id, workspace_id).await.unwrap();

        let change = domain::rental_contract::validate_proposed_ends_on_change(
            contract.starts_on,
            contract.ends_on,
            domain::rental_contract::ProposedEndsOnChange {
                ends_on: Some(future_start + chrono::Duration::days(365)),
            },
        )
        .unwrap();
        let result = propose_ends_on_change(&pool, created.id, workspace_id, &change).await;
        assert!(matches!(
            result,
            Err(ProposeTermChangeError::InvalidTransition)
        ));
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn propose_and_cancel_ends_on_change_are_isolated_by_workspace() {
        let pool = test_pool().await;
        let workspace_a = create_workspace(&pool).await;
        let workspace_b = create_workspace(&pool).await;
        let unit_id = create_unit(&pool, workspace_a).await;
        let contract = sample_contract(unit_id, NaiveDate::from_ymd_opt(2027, 1, 1).unwrap(), None);
        let (created, _) =
            create_with_parties(&pool, workspace_a, &contract, &one_new_tenant_party())
                .await
                .unwrap();

        let change = domain::rental_contract::validate_proposed_ends_on_change(
            contract.starts_on,
            contract.ends_on,
            domain::rental_contract::ProposedEndsOnChange {
                ends_on: Some(NaiveDate::from_ymd_opt(2028, 1, 1).unwrap()),
            },
        )
        .unwrap();
        let propose_result = propose_ends_on_change(&pool, created.id, workspace_b, &change)
            .await
            .unwrap();
        assert!(propose_result.is_none());

        let cancel_result = cancel_pending_ends_on_change(&pool, created.id, workspace_b)
            .await
            .unwrap();
        assert!(cancel_result.is_none());
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn propose_payment_due_day_change_sets_and_replaces_the_pending_slot() {
        let pool = test_pool().await;
        let workspace_id = create_workspace(&pool).await;
        let unit_id = create_unit(&pool, workspace_id).await;
        let contract = sample_contract(unit_id, NaiveDate::from_ymd_opt(2027, 1, 1).unwrap(), None);
        let (created, _) =
            create_with_parties(&pool, workspace_id, &contract, &one_new_tenant_party())
                .await
                .unwrap();

        let change = domain::rental_contract::validate_proposed_payment_due_day_change(
            contract.payment_due_day,
            domain::rental_contract::ProposedPaymentDueDayChange {
                payment_due_day: 20,
            },
        )
        .unwrap();
        let updated = propose_payment_due_day_change(&pool, created.id, workspace_id, &change)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(updated.pending_payment_due_day, Some(20));
        assert!(updated.pending_payment_due_day_proposed_at.is_some());

        let replacement = domain::rental_contract::validate_proposed_payment_due_day_change(
            contract.payment_due_day,
            domain::rental_contract::ProposedPaymentDueDayChange {
                payment_due_day: 25,
            },
        )
        .unwrap();
        let replaced =
            propose_payment_due_day_change(&pool, created.id, workspace_id, &replacement)
                .await
                .unwrap()
                .unwrap();
        assert_eq!(replaced.pending_payment_due_day, Some(25));
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn cancel_pending_payment_due_day_change_clears_the_slot() {
        let pool = test_pool().await;
        let workspace_id = create_workspace(&pool).await;
        let unit_id = create_unit(&pool, workspace_id).await;
        let contract = sample_contract(unit_id, NaiveDate::from_ymd_opt(2027, 1, 1).unwrap(), None);
        let (created, _) =
            create_with_parties(&pool, workspace_id, &contract, &one_new_tenant_party())
                .await
                .unwrap();

        let change = domain::rental_contract::validate_proposed_payment_due_day_change(
            contract.payment_due_day,
            domain::rental_contract::ProposedPaymentDueDayChange {
                payment_due_day: 20,
            },
        )
        .unwrap();
        propose_payment_due_day_change(&pool, created.id, workspace_id, &change)
            .await
            .unwrap();

        let cancelled = cancel_pending_payment_due_day_change(&pool, created.id, workspace_id)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(cancelled.pending_payment_due_day, None);
        assert!(cancelled.pending_payment_due_day_proposed_at.is_none());
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn propose_payment_due_day_change_rejects_a_non_confirmed_contract() {
        let pool = test_pool().await;
        let workspace_id = create_workspace(&pool).await;
        let unit_id = create_unit(&pool, workspace_id).await;
        let future_start = Utc::now().date_naive() + chrono::Duration::days(60);
        let contract = sample_contract(unit_id, future_start, None);
        let (created, _) =
            create_with_parties(&pool, workspace_id, &contract, &one_new_tenant_party())
                .await
                .unwrap();
        cancel(&pool, created.id, workspace_id).await.unwrap();

        let change = domain::rental_contract::validate_proposed_payment_due_day_change(
            contract.payment_due_day,
            domain::rental_contract::ProposedPaymentDueDayChange {
                payment_due_day: 20,
            },
        )
        .unwrap();
        let result = propose_payment_due_day_change(&pool, created.id, workspace_id, &change).await;
        assert!(matches!(
            result,
            Err(ProposeTermChangeError::InvalidTransition)
        ));
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn propose_monthly_rent_amount_change_sets_and_replaces_the_pending_slot() {
        let pool = test_pool().await;
        let workspace_id = create_workspace(&pool).await;
        let unit_id = create_unit(&pool, workspace_id).await;
        let contract = sample_contract(unit_id, NaiveDate::from_ymd_opt(2027, 1, 1).unwrap(), None);
        let (created, _) =
            create_with_parties(&pool, workspace_id, &contract, &one_new_tenant_party())
                .await
                .unwrap();

        let change = domain::rental_contract::validate_proposed_monthly_rent_amount_change(
            contract.monthly_rent_amount_minor,
            domain::rental_contract::ProposedMonthlyRentAmountChange {
                monthly_rent_amount_minor: 1_600_000,
            },
        )
        .unwrap();
        let updated = propose_monthly_rent_amount_change(&pool, created.id, workspace_id, &change)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(updated.pending_monthly_rent_amount_minor, Some(1_600_000));
        assert!(updated
            .pending_monthly_rent_amount_minor_proposed_at
            .is_some());

        let replacement = domain::rental_contract::validate_proposed_monthly_rent_amount_change(
            contract.monthly_rent_amount_minor,
            domain::rental_contract::ProposedMonthlyRentAmountChange {
                monthly_rent_amount_minor: 1_700_000,
            },
        )
        .unwrap();
        let replaced =
            propose_monthly_rent_amount_change(&pool, created.id, workspace_id, &replacement)
                .await
                .unwrap()
                .unwrap();
        assert_eq!(replaced.pending_monthly_rent_amount_minor, Some(1_700_000));
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn cancel_pending_monthly_rent_amount_change_clears_the_slot() {
        let pool = test_pool().await;
        let workspace_id = create_workspace(&pool).await;
        let unit_id = create_unit(&pool, workspace_id).await;
        let contract = sample_contract(unit_id, NaiveDate::from_ymd_opt(2027, 1, 1).unwrap(), None);
        let (created, _) =
            create_with_parties(&pool, workspace_id, &contract, &one_new_tenant_party())
                .await
                .unwrap();

        let change = domain::rental_contract::validate_proposed_monthly_rent_amount_change(
            contract.monthly_rent_amount_minor,
            domain::rental_contract::ProposedMonthlyRentAmountChange {
                monthly_rent_amount_minor: 1_600_000,
            },
        )
        .unwrap();
        propose_monthly_rent_amount_change(&pool, created.id, workspace_id, &change)
            .await
            .unwrap();

        let cancelled = cancel_pending_monthly_rent_amount_change(&pool, created.id, workspace_id)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(cancelled.pending_monthly_rent_amount_minor, None);
        assert!(cancelled
            .pending_monthly_rent_amount_minor_proposed_at
            .is_none());
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn propose_monthly_rent_amount_change_rejects_a_non_confirmed_contract() {
        let pool = test_pool().await;
        let workspace_id = create_workspace(&pool).await;
        let unit_id = create_unit(&pool, workspace_id).await;
        let future_start = Utc::now().date_naive() + chrono::Duration::days(60);
        let contract = sample_contract(unit_id, future_start, None);
        let (created, _) =
            create_with_parties(&pool, workspace_id, &contract, &one_new_tenant_party())
                .await
                .unwrap();
        cancel(&pool, created.id, workspace_id).await.unwrap();

        let change = domain::rental_contract::validate_proposed_monthly_rent_amount_change(
            contract.monthly_rent_amount_minor,
            domain::rental_contract::ProposedMonthlyRentAmountChange {
                monthly_rent_amount_minor: 1_600_000,
            },
        )
        .unwrap();
        let result =
            propose_monthly_rent_amount_change(&pool, created.id, workspace_id, &change).await;
        assert!(matches!(
            result,
            Err(ProposeTermChangeError::InvalidTransition)
        ));
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn list_and_find_are_isolated_by_workspace() {
        let pool = test_pool().await;
        let workspace_a = create_workspace(&pool).await;
        let workspace_b = create_workspace(&pool).await;
        let unit_id = create_unit(&pool, workspace_a).await;
        let contract = sample_contract(unit_id, NaiveDate::from_ymd_opt(2027, 1, 1).unwrap(), None);
        let (created, _) =
            create_with_parties(&pool, workspace_a, &contract, &one_new_tenant_party())
                .await
                .unwrap();

        assert!(find_by_id_and_workspace(&pool, created.id, workspace_b)
            .await
            .unwrap()
            .is_none());
        assert!(
            list_for_workspace(&pool, workspace_b, ContractListFilter::All)
                .await
                .unwrap()
                .is_empty()
        );
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn current_and_historical_filters_follow_the_effective_occupancy_period() {
        let pool = test_pool().await;
        let workspace_id = create_workspace(&pool).await;
        let today = Utc::now().date_naive();
        let past_start = today - chrono::Duration::days(60);

        // Terminated, but the effective end is still in the future: this
        // must be reported as current, not historical (the tenant gave
        // notice but hasn't moved out yet).
        let still_occupying_unit = create_unit(&pool, workspace_id).await;
        let still_occupying = sample_contract(still_occupying_unit, past_start, None);
        let (still_occupying_created, _) = create_with_parties(
            &pool,
            workspace_id,
            &still_occupying,
            &one_new_tenant_party(),
        )
        .await
        .unwrap();
        terminate(
            &pool,
            still_occupying_created.id,
            workspace_id,
            today + chrono::Duration::days(30),
        )
        .await
        .unwrap();

        // Terminated with an effective end already in the past: genuinely
        // historical.
        let moved_out_unit = create_unit(&pool, workspace_id).await;
        let moved_out = sample_contract(moved_out_unit, past_start, None);
        let (moved_out_created, _) =
            create_with_parties(&pool, workspace_id, &moved_out, &one_new_tenant_party())
                .await
                .unwrap();
        terminate(
            &pool,
            moved_out_created.id,
            workspace_id,
            today - chrono::Duration::days(10),
        )
        .await
        .unwrap();

        let current_ids: Vec<Uuid> =
            list_for_workspace(&pool, workspace_id, ContractListFilter::Current)
                .await
                .unwrap()
                .into_iter()
                .map(|c| c.id)
                .collect();
        assert!(current_ids.contains(&still_occupying_created.id));
        assert!(!current_ids.contains(&moved_out_created.id));

        let historical_ids: Vec<Uuid> =
            list_for_workspace(&pool, workspace_id, ContractListFilter::Historical)
                .await
                .unwrap()
                .into_iter()
                .map(|c| c.id)
                .collect();
        assert!(!historical_ids.contains(&still_occupying_created.id));
        assert!(historical_ids.contains(&moved_out_created.id));
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn contract_creation_rejects_an_archived_unit_and_property() {
        let pool = test_pool().await;
        let workspace_id = create_workspace(&pool).await;
        let unit_id = create_unit(&pool, workspace_id).await;
        crate::units::archive(&pool, unit_id, workspace_id)
            .await
            .unwrap();

        let contract = sample_contract(unit_id, NaiveDate::from_ymd_opt(2027, 1, 1).unwrap(), None);
        let result =
            create_with_parties(&pool, workspace_id, &contract, &one_new_tenant_party()).await;
        assert!(matches!(result, Err(CreateContractError::UnitArchived)));
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn active_and_future_confirmed_contracts_block_unit_and_property_archival() {
        let pool = test_pool().await;
        let workspace_id = create_workspace(&pool).await;
        let unit_id = create_unit(&pool, workspace_id).await;
        let unit = crate::units::find_by_id_and_workspace(&pool, unit_id, workspace_id)
            .await
            .unwrap()
            .unwrap();

        // A future contract already blocks archival.
        let future = sample_contract(unit_id, NaiveDate::from_ymd_opt(2099, 1, 1).unwrap(), None);
        create_with_parties(&pool, workspace_id, &future, &one_new_tenant_party())
            .await
            .unwrap();

        let unit_archive_result = crate::units::archive(&pool, unit_id, workspace_id).await;
        assert!(matches!(
            unit_archive_result,
            Err(crate::units::ArchiveUnitError::HasCurrentOrFutureContract)
        ));

        let property_archive_result =
            crate::properties::archive(&pool, unit.property_id, workspace_id, true).await;
        assert!(matches!(
            property_archive_result,
            Err(crate::properties::ArchivePropertyError::HasCurrentOrFutureContract)
        ));
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn historical_contracts_do_not_block_unit_or_property_archival() {
        let pool = test_pool().await;
        let workspace_id = create_workspace(&pool).await;
        let unit_id = create_unit(&pool, workspace_id).await;
        let unit = crate::units::find_by_id_and_workspace(&pool, unit_id, workspace_id)
            .await
            .unwrap()
            .unwrap();

        let ended = sample_contract(
            unit_id,
            NaiveDate::from_ymd_opt(2020, 1, 1).unwrap(),
            Some(NaiveDate::from_ymd_opt(2020, 12, 31).unwrap()),
        );
        create_with_parties(&pool, workspace_id, &ended, &one_new_tenant_party())
            .await
            .unwrap();

        assert!(crate::units::archive(&pool, unit_id, workspace_id)
            .await
            .is_ok());
        assert!(
            crate::properties::archive(&pool, unit.property_id, workspace_id, false)
                .await
                .is_ok()
        );
    }

    /// A tenant who gave notice today but is contractually still in the
    /// unit for a few more months (a `terminated` contract whose
    /// `terminated_on` is in the future) must still block archival — only
    /// once `terminated_on` itself is in the past does the contract stop
    /// blocking.
    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn a_terminated_contract_with_a_future_termination_date_still_blocks_archival() {
        let pool = test_pool().await;
        let workspace_id = create_workspace(&pool).await;
        let unit_id = create_unit(&pool, workspace_id).await;
        let unit = crate::units::find_by_id_and_workspace(&pool, unit_id, workspace_id)
            .await
            .unwrap()
            .unwrap();

        let far_future_end = Utc::now().date_naive() + chrono::Duration::days(365);
        let contract = sample_contract(
            unit_id,
            NaiveDate::from_ymd_opt(2020, 1, 1).unwrap(),
            Some(far_future_end),
        );
        let (created, _) =
            create_with_parties(&pool, workspace_id, &contract, &one_new_tenant_party())
                .await
                .unwrap();

        let future_termination = Utc::now().date_naive() + chrono::Duration::days(30);
        terminate(&pool, created.id, workspace_id, future_termination)
            .await
            .unwrap();

        let unit_archive_result = crate::units::archive(&pool, unit_id, workspace_id).await;
        assert!(matches!(
            unit_archive_result,
            Err(crate::units::ArchiveUnitError::HasCurrentOrFutureContract)
        ));

        let property_archive_result =
            crate::properties::archive(&pool, unit.property_id, workspace_id, false).await;
        assert!(matches!(
            property_archive_result,
            Err(crate::properties::ArchivePropertyError::HasCurrentOrFutureContract)
        ));
    }

    /// The mirror case: once the termination date is in the past, the
    /// contract is pure history and no longer blocks archival.
    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn a_terminated_contract_with_a_past_termination_date_does_not_block_archival() {
        let pool = test_pool().await;
        let workspace_id = create_workspace(&pool).await;
        let unit_id = create_unit(&pool, workspace_id).await;

        let contract = sample_contract(
            unit_id,
            NaiveDate::from_ymd_opt(2020, 1, 1).unwrap(),
            Some(NaiveDate::from_ymd_opt(2025, 12, 31).unwrap()),
        );
        let (created, _) =
            create_with_parties(&pool, workspace_id, &contract, &one_new_tenant_party())
                .await
                .unwrap();
        terminate(
            &pool,
            created.id,
            workspace_id,
            NaiveDate::from_ymd_opt(2020, 6, 30).unwrap(),
        )
        .await
        .unwrap();

        assert!(crate::units::archive(&pool, unit_id, workspace_id)
            .await
            .is_ok());
    }

    /// Defense in depth: even if a caller skips
    /// `domain::rental_contract::validate_contract_parties`, the database's
    /// own constraints still reject a duplicate person and more than one
    /// primary contact, mapped to a stable error rather than a raw
    /// database error.
    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn database_constraints_reject_a_duplicate_party_and_multiple_primary_contacts() {
        let pool = test_pool().await;
        let workspace_id = create_workspace(&pool).await;

        let unit_id = create_unit(&pool, workspace_id).await;
        let existing = crate::people::create(&pool, workspace_id, &sample_person("Dup"))
            .await
            .unwrap();
        let duplicate_parties = vec![
            PartyInput {
                person: PartyPersonInput::Existing(existing.id),
                is_primary_contact: true,
            },
            PartyInput {
                person: PartyPersonInput::Existing(existing.id),
                is_primary_contact: false,
            },
        ];
        let contract = sample_contract(unit_id, NaiveDate::from_ymd_opt(2027, 1, 1).unwrap(), None);
        let result = create_with_parties(&pool, workspace_id, &contract, &duplicate_parties).await;
        assert!(matches!(result, Err(CreateContractError::InvalidParties)));

        let unit_id_2 = create_unit(&pool, workspace_id).await;
        let two_primary_contacts = vec![
            PartyInput {
                person: PartyPersonInput::New(Box::new(sample_person("First"))),
                is_primary_contact: true,
            },
            PartyInput {
                person: PartyPersonInput::New(Box::new(sample_person("Second"))),
                is_primary_contact: true,
            },
        ];
        let contract_2 = sample_contract(
            unit_id_2,
            NaiveDate::from_ymd_opt(2027, 1, 1).unwrap(),
            None,
        );
        let result_2 =
            create_with_parties(&pool, workspace_id, &contract_2, &two_primary_contacts).await;
        assert!(matches!(result_2, Err(CreateContractError::InvalidParties)));
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn list_ids_for_scheduled_generation_spans_workspaces_and_excludes_cancelled() {
        let pool = test_pool().await;
        let workspace_a = create_workspace(&pool).await;
        let workspace_b = create_workspace(&pool).await;

        let unit_a = create_unit(&pool, workspace_a).await;
        let confirmed_contract =
            sample_contract(unit_a, NaiveDate::from_ymd_opt(2027, 1, 1).unwrap(), None);
        let (confirmed, _) = create_with_parties(
            &pool,
            workspace_a,
            &confirmed_contract,
            &one_new_tenant_party(),
        )
        .await
        .unwrap();

        let unit_b = create_unit(&pool, workspace_b).await;
        let future_start = Utc::now().date_naive() + chrono::Duration::days(60);
        let cancelled_contract = sample_contract(unit_b, future_start, None);
        let (cancelled, _) = create_with_parties(
            &pool,
            workspace_b,
            &cancelled_contract,
            &one_new_tenant_party(),
        )
        .await
        .unwrap();
        cancel(&pool, cancelled.id, workspace_b).await.unwrap();

        let ids = list_ids_for_scheduled_generation(&pool).await.unwrap();
        assert!(ids.contains(&(confirmed.id, workspace_a)));
        assert!(!ids.iter().any(|(id, _)| *id == cancelled.id));
    }
}
