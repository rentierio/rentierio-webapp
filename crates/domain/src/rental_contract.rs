//! Rental contract domain types and validation.
//!
//! A rental contract links a [`crate::unit`] to one or more people (see
//! [`crate::person`]) through contract-party rows (see
//! [`NewContractParty`]) — never a direct reference from the unit to a
//! person, per `CLAUDE.md`'s "Properties and units" section: `Person ->
//! contract party -> RentalContract -> Unit`.
//!
//! ## Lifecycle vs. temporal state
//!
//! [`ContractStatus`] is the only status stored in the database
//! (`confirmed`/`cancelled`/`terminated`) — a small, stable set that never
//! needs a scheduled job to keep correct. Whether a confirmed contract is
//! "upcoming", "active", or "ended" is a *derived* fact, computed on read
//! from `status`/`starts_on`/`ends_on`/`terminated_on` and the current date
//! by [`derive_temporal_state`] — see that function's doc comment for the
//! exact rules.
//!
//! ## Rental-period semantics
//!
//! `starts_on` is the first day of the rental period. `ends_on`, if set, is
//! the *last inclusive day* of the agreed period — a contract with
//! `starts_on = 2027-01-01` and `ends_on = 2027-12-31` is valid through all
//! of December 31, 2027, and a following contract may begin on
//! `2028-01-01` without overlapping. A `None` `ends_on` means an indefinite
//! contract. `terminated_on` (only set once `status` is `terminated`)
//! shortens the *effective* occupied interval to `starts_on ..=
//! terminated_on`, while `ends_on` continues to record the originally
//! planned end date for history.

use chrono::NaiveDate;
use uuid::Uuid;

use crate::validation::{push_optional, FieldError};

pub const CONTRACT_NUMBER_MAX_LEN: usize = 50;
pub const NOTE_MAX_LEN: usize = 2000;

pub const MIN_PAYMENT_DUE_DAY: i32 = 1;
pub const MAX_PAYMENT_DUE_DAY: i32 = 31;

/// A generous upper bound on any single monetary amount this PR accepts
/// (100,000,000.00 in a two-decimal currency) — far beyond a small
/// landlord's real contracts, just a sanity ceiling against typos/overflow.
pub const MAX_AMOUNT_MINOR: i64 = 10_000_000_000;

/// Currency codes this PR's validation accepts. Only `CZK` is exposed in
/// the frontend for now (see `CLAUDE.md`'s money-in-minor-units rule
/// section), but the backend representation (a three-letter code plus
/// integer minor units) is currency-agnostic and ready for more —
/// extending this list is the only change a future currency would need
/// here. No currency conversion is implemented.
pub const SUPPORTED_CURRENCY_CODES: &[&str] = &["CZK", "EUR", "USD"];

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("unsupported rental contract status")]
pub struct ContractStatusParseError;

/// The stored contract lifecycle. Deliberately small and mutated only by
/// explicit actions (cancel, terminate) — never by a scheduled job. See
/// the module doc comment for how this differs from the derived temporal
/// state shown to users.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ContractStatus {
    Confirmed,
    Cancelled,
    Terminated,
}

impl ContractStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            ContractStatus::Confirmed => "confirmed",
            ContractStatus::Cancelled => "cancelled",
            ContractStatus::Terminated => "terminated",
        }
    }
}

impl std::fmt::Display for ContractStatus {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

impl std::str::FromStr for ContractStatus {
    type Err = ContractStatusParseError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "confirmed" => Ok(ContractStatus::Confirmed),
            "cancelled" => Ok(ContractStatus::Cancelled),
            "terminated" => Ok(ContractStatus::Terminated),
            _ => Err(ContractStatusParseError),
        }
    }
}

/// The derived, user-facing temporal state of a contract — never stored,
/// always computed from [`ContractStatus`] plus dates and "today". See
/// [`derive_temporal_state`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ContractTemporalState {
    Upcoming,
    Active,
    Ended,
    Terminated,
    Cancelled,
}

impl ContractTemporalState {
    pub fn as_str(self) -> &'static str {
        match self {
            ContractTemporalState::Upcoming => "upcoming",
            ContractTemporalState::Active => "active",
            ContractTemporalState::Ended => "ended",
            ContractTemporalState::Terminated => "terminated",
            ContractTemporalState::Cancelled => "cancelled",
        }
    }
}

/// Derive a contract's user-facing temporal state:
///
/// - `cancelled` is always shown as cancelled (it never occupies the unit);
/// - `terminated` is always shown as terminated;
/// - a `confirmed` contract whose `starts_on` is after `today` is upcoming;
/// - a `confirmed` contract whose inclusive `ends_on` is before `today` is
///   ended;
/// - otherwise a `confirmed` contract is active (this includes an
///   indefinite contract, i.e. `ends_on.is_none()`, once it has started).
pub fn derive_temporal_state(
    status: ContractStatus,
    starts_on: NaiveDate,
    ends_on: Option<NaiveDate>,
    today: NaiveDate,
) -> ContractTemporalState {
    match status {
        ContractStatus::Cancelled => ContractTemporalState::Cancelled,
        ContractStatus::Terminated => ContractTemporalState::Terminated,
        ContractStatus::Confirmed => {
            if starts_on > today {
                ContractTemporalState::Upcoming
            } else if ends_on.is_some_and(|ends_on| ends_on < today) {
                ContractTemporalState::Ended
            } else {
                ContractTemporalState::Active
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("unsupported contract party role")]
pub struct ContractPartyRoleParseError;

/// A contract party's role. Only `tenant` is used by this PR — every party
/// a contract can have right now is a tenant, distinguished from each
/// other only by [`NewContractParty::is_primary_contact`], not by a
/// separate "co_tenant" role.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ContractPartyRole {
    Tenant,
}

impl ContractPartyRole {
    pub fn as_str(self) -> &'static str {
        match self {
            ContractPartyRole::Tenant => "tenant",
        }
    }
}

impl std::fmt::Display for ContractPartyRole {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

impl std::str::FromStr for ContractPartyRole {
    type Err = ContractPartyRoleParseError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "tenant" => Ok(ContractPartyRole::Tenant),
            _ => Err(ContractPartyRoleParseError),
        }
    }
}

/// Raw, unvalidated rental-contract fields as received from an API
/// request. `unit_id` is not itself validated here (it's already a
/// well-formed UUID by the time it reaches this type) — its existence,
/// workspace, and active status are checked by the `db` layer inside the
/// creation transaction.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewRentalContract {
    pub unit_id: Uuid,
    pub contract_number: Option<String>,
    pub starts_on: NaiveDate,
    pub ends_on: Option<NaiveDate>,
    pub monthly_rent_amount_minor: i64,
    pub currency_code: String,
    pub payment_due_day: i32,
    pub required_deposit_amount_minor: i64,
    pub note: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValidatedRentalContract {
    pub unit_id: Uuid,
    pub contract_number: Option<String>,
    pub starts_on: NaiveDate,
    pub ends_on: Option<NaiveDate>,
    pub monthly_rent_amount_minor: i64,
    pub currency_code: String,
    pub payment_due_day: i32,
    pub required_deposit_amount_minor: i64,
    pub note: Option<String>,
}

/// Validate and normalize a rental contract's own fields (period,
/// financial terms) — this does not validate contract parties (see
/// [`validate_contract_parties`]) or check the unit/property/overlap,
/// which need database access.
pub fn validate_new_rental_contract(
    input: NewRentalContract,
) -> Result<ValidatedRentalContract, Vec<FieldError>> {
    let mut errors: Vec<FieldError> = Vec::new();

    let contract_number = push_optional(
        &mut errors,
        "contractNumber",
        input.contract_number.as_deref(),
        CONTRACT_NUMBER_MAX_LEN,
    );

    if let Some(ends_on) = input.ends_on {
        if ends_on < input.starts_on {
            errors.push(FieldError::new(
                "endsOn",
                "before_start",
                "endsOn must not be before startsOn.",
            ));
        }
    }

    if input.monthly_rent_amount_minor <= 0 {
        errors.push(FieldError::new(
            "monthlyRentAmountMinor",
            "out_of_range",
            "monthlyRentAmountMinor must be a positive amount.",
        ));
    } else if input.monthly_rent_amount_minor > MAX_AMOUNT_MINOR {
        errors.push(FieldError::new(
            "monthlyRentAmountMinor",
            "out_of_range",
            format!("monthlyRentAmountMinor must be at most {MAX_AMOUNT_MINOR}."),
        ));
    }

    if input.required_deposit_amount_minor < 0 {
        errors.push(FieldError::new(
            "requiredDepositAmountMinor",
            "out_of_range",
            "requiredDepositAmountMinor must not be negative.",
        ));
    } else if input.required_deposit_amount_minor > MAX_AMOUNT_MINOR {
        errors.push(FieldError::new(
            "requiredDepositAmountMinor",
            "out_of_range",
            format!("requiredDepositAmountMinor must be at most {MAX_AMOUNT_MINOR}."),
        ));
    }

    let currency_code = {
        let upper = input.currency_code.trim().to_ascii_uppercase();
        if SUPPORTED_CURRENCY_CODES.contains(&upper.as_str()) {
            Some(upper)
        } else {
            errors.push(FieldError::new(
                "currencyCode",
                "invalid_choice",
                format!(
                    "currencyCode must be one of: {}.",
                    SUPPORTED_CURRENCY_CODES.join(", ")
                ),
            ));
            None
        }
    };

    if !(MIN_PAYMENT_DUE_DAY..=MAX_PAYMENT_DUE_DAY).contains(&input.payment_due_day) {
        errors.push(FieldError::new(
            "paymentDueDay",
            "out_of_range",
            format!(
                "paymentDueDay must be between {MIN_PAYMENT_DUE_DAY} and {MAX_PAYMENT_DUE_DAY}."
            ),
        ));
    }

    let note = push_optional(&mut errors, "note", input.note.as_deref(), NOTE_MAX_LEN);

    if !errors.is_empty() {
        return Err(errors);
    }

    Ok(ValidatedRentalContract {
        unit_id: input.unit_id,
        contract_number: contract_number.expect("validated above: errors is empty"),
        starts_on: input.starts_on,
        ends_on: input.ends_on,
        monthly_rent_amount_minor: input.monthly_rent_amount_minor,
        currency_code: currency_code.expect("validated above: errors is empty"),
        payment_due_day: input.payment_due_day,
        required_deposit_amount_minor: input.required_deposit_amount_minor,
        note: note.expect("validated above: errors is empty"),
    })
}

/// A proposed change to a confirmed contract's lease duration
/// (`ends_on`) — see CLAUDE.md's "People and rental contracts" section.
/// Once a contract is signed, `ends_on` can no longer be rewritten
/// directly; this is the only way to record an intended future change
/// before it's folded into a later amendment. `None` proposes making the
/// contract indefinite, the same convention `NewRentalContract::ends_on`
/// already uses. Deliberately carries no reason/note — an earlier version
/// of this struct required one, but a proposal explaining itself turned
/// out to be unwanted friction; the proposed value and its own existence
/// are the whole record.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProposedEndsOnChange {
    pub ends_on: Option<NaiveDate>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ValidatedProposedEndsOnChange {
    pub ends_on: Option<NaiveDate>,
}

/// Validates a proposed `endsOn` change against the contract's own
/// `startsOn` (same lower bound `validate_new_rental_contract` enforces
/// for create) and against its *current* `endsOn` (a proposal identical to
/// what's already agreed is meaningless — reject it rather than silently
/// accepting a no-op "change").
pub fn validate_proposed_ends_on_change(
    contract_starts_on: NaiveDate,
    current_ends_on: Option<NaiveDate>,
    input: ProposedEndsOnChange,
) -> Result<ValidatedProposedEndsOnChange, Vec<FieldError>> {
    let mut errors: Vec<FieldError> = Vec::new();

    if let Some(ends_on) = input.ends_on {
        if ends_on < contract_starts_on {
            errors.push(FieldError::new(
                "endsOn",
                "before_start",
                "endsOn must not be before startsOn.",
            ));
        }
    }

    if input.ends_on == current_ends_on {
        errors.push(FieldError::new(
            "endsOn",
            "unchanged",
            "endsOn must differ from the contract's current endsOn.",
        ));
    }

    if !errors.is_empty() {
        return Err(errors);
    }

    Ok(ValidatedProposedEndsOnChange {
        ends_on: input.ends_on,
    })
}

/// A proposed change to a confirmed contract's `paymentDueDay` — the same
/// narrow exception [`ProposedEndsOnChange`] describes, for another locked
/// field.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProposedPaymentDueDayChange {
    pub payment_due_day: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ValidatedProposedPaymentDueDayChange {
    pub payment_due_day: i32,
}

/// Validates a proposed `paymentDueDay` change: within the same
/// `MIN_PAYMENT_DUE_DAY..=MAX_PAYMENT_DUE_DAY` bound `validate_new_rental_contract`
/// already enforces for create, and must differ from the contract's
/// *current* `paymentDueDay` — see
/// [`validate_proposed_ends_on_change`]'s doc comment for why the latter
/// rule exists.
pub fn validate_proposed_payment_due_day_change(
    current_payment_due_day: i32,
    input: ProposedPaymentDueDayChange,
) -> Result<ValidatedProposedPaymentDueDayChange, Vec<FieldError>> {
    let mut errors: Vec<FieldError> = Vec::new();

    if !(MIN_PAYMENT_DUE_DAY..=MAX_PAYMENT_DUE_DAY).contains(&input.payment_due_day) {
        errors.push(FieldError::new(
            "paymentDueDay",
            "out_of_range",
            format!(
                "paymentDueDay must be between {MIN_PAYMENT_DUE_DAY} and {MAX_PAYMENT_DUE_DAY}."
            ),
        ));
    }

    if input.payment_due_day == current_payment_due_day {
        errors.push(FieldError::new(
            "paymentDueDay",
            "unchanged",
            "paymentDueDay must differ from the contract's current paymentDueDay.",
        ));
    }

    if !errors.is_empty() {
        return Err(errors);
    }

    Ok(ValidatedProposedPaymentDueDayChange {
        payment_due_day: input.payment_due_day,
    })
}

/// A proposed change to a confirmed contract's own `monthlyRentAmountMinor`
/// — the same narrow exception [`ProposedEndsOnChange`] describes, for a
/// third locked field. Deliberately independent of the `rent`-category
/// recurring charge (which remains the sole mechanism actually pricing
/// what's billed, see "Recurring charges" in CLAUDE.md): this only ever
/// records a landlord's declared intent for the next amendment, the same
/// as the other two pending-change fields, and never feeds into billing on
/// its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProposedMonthlyRentAmountChange {
    pub monthly_rent_amount_minor: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ValidatedProposedMonthlyRentAmountChange {
    pub monthly_rent_amount_minor: i64,
}

/// Validates a proposed `monthlyRentAmountMinor` change: the same
/// `1..=MAX_AMOUNT_MINOR` bound `validate_new_rental_contract` already
/// enforces for create, and must differ from the contract's *current*
/// `monthlyRentAmountMinor` — see [`validate_proposed_ends_on_change`]'s
/// doc comment for why the latter rule exists.
pub fn validate_proposed_monthly_rent_amount_change(
    current_monthly_rent_amount_minor: i64,
    input: ProposedMonthlyRentAmountChange,
) -> Result<ValidatedProposedMonthlyRentAmountChange, Vec<FieldError>> {
    let mut errors: Vec<FieldError> = Vec::new();

    if input.monthly_rent_amount_minor <= 0 {
        errors.push(FieldError::new(
            "monthlyRentAmountMinor",
            "out_of_range",
            "monthlyRentAmountMinor must be a positive amount.",
        ));
    } else if input.monthly_rent_amount_minor > MAX_AMOUNT_MINOR {
        errors.push(FieldError::new(
            "monthlyRentAmountMinor",
            "out_of_range",
            format!("monthlyRentAmountMinor must be at most {MAX_AMOUNT_MINOR}."),
        ));
    }

    if input.monthly_rent_amount_minor == current_monthly_rent_amount_minor {
        errors.push(FieldError::new(
            "monthlyRentAmountMinor",
            "unchanged",
            "monthlyRentAmountMinor must differ from the contract's current monthlyRentAmountMinor.",
        ));
    }

    if !errors.is_empty() {
        return Err(errors);
    }

    Ok(ValidatedProposedMonthlyRentAmountChange {
        monthly_rent_amount_minor: input.monthly_rent_amount_minor,
    })
}

/// Validate a termination request against the contract's existing dates.
/// `terminated_on` must be on or after `starts_on`, and must not exceed
/// the planned `ends_on` when the contract has one.
pub fn validate_termination(
    starts_on: NaiveDate,
    ends_on: Option<NaiveDate>,
    terminated_on: NaiveDate,
) -> Result<(), Vec<FieldError>> {
    let mut errors: Vec<FieldError> = Vec::new();

    if terminated_on < starts_on {
        errors.push(FieldError::new(
            "terminatedOn",
            "before_start",
            "terminatedOn must not be before the contract's start date.",
        ));
    }
    if let Some(ends_on) = ends_on {
        if terminated_on > ends_on {
            errors.push(FieldError::new(
                "terminatedOn",
                "after_planned_end",
                "terminatedOn must not be after the contract's planned end date.",
            ));
        }
    }

    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors)
    }
}

/// Identifies which person a contract party refers to, before any of it is
/// persisted: either an existing person by id, or the index of a "new
/// inline person" elsewhere in the same request (see the `api` crate's
/// tagged-union request shape).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PartyPersonRef {
    Existing(Uuid),
    New(usize),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NewContractParty {
    pub person_ref: PartyPersonRef,
    pub is_primary_contact: bool,
}

/// A generous upper bound on how many parties a single contract can have —
/// far beyond any real household, just a sanity ceiling against a request
/// that would otherwise insert an unbounded number of rows (and hold the
/// unit/property locks in `create_with_parties`) in one transaction.
pub const MAX_PARTIES: usize = 20;

/// Validate a contract's full party list: at least one party, at most
/// [`MAX_PARTIES`], exactly one primary contact, and no person referenced
/// more than once. This only checks the shape of the request —
/// cross-workspace/archived-person checks happen in the `db` layer, which
/// has the data to check them against.
pub fn validate_contract_parties(parties: &[NewContractParty]) -> Result<(), Vec<FieldError>> {
    let mut errors: Vec<FieldError> = Vec::new();

    if parties.is_empty() {
        errors.push(FieldError::new(
            "parties",
            "required",
            "At least one tenant is required.",
        ));
    } else if parties.len() > MAX_PARTIES {
        errors.push(FieldError::new(
            "parties",
            "too_many",
            format!("A contract may have at most {MAX_PARTIES} parties."),
        ));
    }

    let primary_count = parties.iter().filter(|p| p.is_primary_contact).count();
    if !parties.is_empty() {
        if primary_count == 0 {
            errors.push(FieldError::new(
                "parties",
                "primary_contact_required",
                "Exactly one party must be marked as the primary contact.",
            ));
        } else if primary_count > 1 {
            errors.push(FieldError::new(
                "parties",
                "multiple_primary_contacts",
                "Only one party may be marked as the primary contact.",
            ));
        }
    }

    // Each existing person id, and each new-inline-person index, must
    // appear as at most one party — a repeated `New(idx)` would mean two
    // parties both claiming to be the same not-yet-created person, which
    // is exactly as invalid as reusing the same existing person id twice.
    let mut seen_existing = std::collections::HashSet::new();
    let mut seen_new = std::collections::HashSet::new();
    for party in parties {
        match party.person_ref {
            PartyPersonRef::Existing(id) => {
                if !seen_existing.insert(id) {
                    errors.push(FieldError::new(
                        "parties",
                        "duplicate_person",
                        format!("Person {id} is selected more than once."),
                    ));
                }
            }
            PartyPersonRef::New(index) => {
                if !seen_new.insert(index) {
                    errors.push(FieldError::new(
                        "parties",
                        "duplicate_person",
                        format!("New person at index {index} is selected more than once."),
                    ));
                }
            }
        }
    }

    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn valid_input() -> NewRentalContract {
        NewRentalContract {
            unit_id: Uuid::new_v4(),
            contract_number: Some("2027-001".to_string()),
            starts_on: NaiveDate::from_ymd_opt(2027, 1, 1).unwrap(),
            ends_on: Some(NaiveDate::from_ymd_opt(2027, 12, 31).unwrap()),
            monthly_rent_amount_minor: 1_450_000,
            currency_code: "czk".to_string(),
            payment_due_day: 15,
            required_deposit_amount_minor: 2_900_000,
            note: None,
        }
    }

    #[test]
    fn round_trips_status_through_str() {
        for status in [
            ContractStatus::Confirmed,
            ContractStatus::Cancelled,
            ContractStatus::Terminated,
        ] {
            assert_eq!(status.as_str().parse::<ContractStatus>().unwrap(), status);
        }
    }

    #[test]
    fn accepts_valid_input_and_normalizes_currency() {
        let validated = validate_new_rental_contract(valid_input()).unwrap();
        assert_eq!(validated.currency_code, "CZK");
    }

    #[test]
    fn rejects_end_before_start() {
        let mut input = valid_input();
        input.ends_on = Some(NaiveDate::from_ymd_opt(2026, 1, 1).unwrap());
        let errors = validate_new_rental_contract(input).unwrap_err();
        assert!(errors.iter().any(|e| e.field == "endsOn"));
    }

    #[test]
    fn accepts_an_indefinite_contract() {
        let mut input = valid_input();
        input.ends_on = None;
        assert!(validate_new_rental_contract(input).is_ok());
    }

    #[test]
    fn rejects_non_positive_rent() {
        for bad in [0, -100] {
            let mut input = valid_input();
            input.monthly_rent_amount_minor = bad;
            let errors = validate_new_rental_contract(input).unwrap_err();
            assert!(errors.iter().any(|e| e.field == "monthlyRentAmountMinor"));
        }
    }

    #[test]
    fn rejects_rent_over_the_upper_bound() {
        let mut input = valid_input();
        input.monthly_rent_amount_minor = MAX_AMOUNT_MINOR + 1;
        let errors = validate_new_rental_contract(input).unwrap_err();
        assert!(errors.iter().any(|e| e.field == "monthlyRentAmountMinor"));
    }

    #[test]
    fn accepts_a_zero_deposit_but_rejects_a_negative_one() {
        let mut input = valid_input();
        input.required_deposit_amount_minor = 0;
        assert!(validate_new_rental_contract(input).is_ok());

        let mut input = valid_input();
        input.required_deposit_amount_minor = -1;
        let errors = validate_new_rental_contract(input).unwrap_err();
        assert!(errors
            .iter()
            .any(|e| e.field == "requiredDepositAmountMinor"));
    }

    #[test]
    fn rejects_an_unsupported_currency() {
        let mut input = valid_input();
        input.currency_code = "XYZ".to_string();
        let errors = validate_new_rental_contract(input).unwrap_err();
        assert!(errors.iter().any(|e| e.field == "currencyCode"));
    }

    #[test]
    fn rejects_payment_due_day_out_of_range() {
        for bad in [0, 32] {
            let mut input = valid_input();
            input.payment_due_day = bad;
            let errors = validate_new_rental_contract(input).unwrap_err();
            assert!(errors.iter().any(|e| e.field == "paymentDueDay"));
        }
    }

    #[test]
    fn accepts_payment_due_day_boundaries() {
        for boundary in [MIN_PAYMENT_DUE_DAY, MAX_PAYMENT_DUE_DAY] {
            let mut input = valid_input();
            input.payment_due_day = boundary;
            assert!(validate_new_rental_contract(input).is_ok());
        }
    }

    #[test]
    fn derives_upcoming_for_a_future_confirmed_contract() {
        let today = NaiveDate::from_ymd_opt(2027, 1, 1).unwrap();
        let starts_on = NaiveDate::from_ymd_opt(2027, 6, 1).unwrap();
        assert_eq!(
            derive_temporal_state(ContractStatus::Confirmed, starts_on, None, today),
            ContractTemporalState::Upcoming
        );
    }

    #[test]
    fn derives_active_for_a_current_confirmed_contract_including_indefinite() {
        let today = NaiveDate::from_ymd_opt(2027, 6, 15).unwrap();
        let starts_on = NaiveDate::from_ymd_opt(2027, 1, 1).unwrap();
        assert_eq!(
            derive_temporal_state(ContractStatus::Confirmed, starts_on, None, today),
            ContractTemporalState::Active
        );
        let ends_on = Some(NaiveDate::from_ymd_opt(2027, 12, 31).unwrap());
        assert_eq!(
            derive_temporal_state(ContractStatus::Confirmed, starts_on, ends_on, today),
            ContractTemporalState::Active
        );
    }

    #[test]
    fn derives_ended_when_the_inclusive_end_date_has_passed() {
        let today = NaiveDate::from_ymd_opt(2028, 1, 1).unwrap();
        let starts_on = NaiveDate::from_ymd_opt(2027, 1, 1).unwrap();
        let ends_on = Some(NaiveDate::from_ymd_opt(2027, 12, 31).unwrap());
        assert_eq!(
            derive_temporal_state(ContractStatus::Confirmed, starts_on, ends_on, today),
            ContractTemporalState::Ended
        );
    }

    #[test]
    fn the_inclusive_end_date_itself_is_still_active() {
        let ends_on_date = NaiveDate::from_ymd_opt(2027, 12, 31).unwrap();
        let starts_on = NaiveDate::from_ymd_opt(2027, 1, 1).unwrap();
        assert_eq!(
            derive_temporal_state(
                ContractStatus::Confirmed,
                starts_on,
                Some(ends_on_date),
                ends_on_date
            ),
            ContractTemporalState::Active
        );
    }

    #[test]
    fn terminated_and_cancelled_always_win_regardless_of_dates() {
        let today = NaiveDate::from_ymd_opt(2027, 6, 15).unwrap();
        let starts_on = NaiveDate::from_ymd_opt(2020, 1, 1).unwrap();
        assert_eq!(
            derive_temporal_state(ContractStatus::Terminated, starts_on, None, today),
            ContractTemporalState::Terminated
        );
        assert_eq!(
            derive_temporal_state(ContractStatus::Cancelled, starts_on, None, today),
            ContractTemporalState::Cancelled
        );
    }

    #[test]
    fn proposed_ends_on_change_accepts_a_later_date_and_indefinite() {
        let starts_on = NaiveDate::from_ymd_opt(2027, 1, 1).unwrap();
        let current_ends_on = Some(NaiveDate::from_ymd_opt(2027, 12, 31).unwrap());

        let extended = validate_proposed_ends_on_change(
            starts_on,
            current_ends_on,
            ProposedEndsOnChange {
                ends_on: Some(NaiveDate::from_ymd_opt(2028, 12, 31).unwrap()),
            },
        )
        .unwrap();
        assert_eq!(
            extended.ends_on,
            Some(NaiveDate::from_ymd_opt(2028, 12, 31).unwrap())
        );

        let indefinite = validate_proposed_ends_on_change(
            starts_on,
            current_ends_on,
            ProposedEndsOnChange { ends_on: None },
        )
        .unwrap();
        assert_eq!(indefinite.ends_on, None);
    }

    #[test]
    fn proposed_ends_on_change_rejects_before_start() {
        let starts_on = NaiveDate::from_ymd_opt(2027, 1, 1).unwrap();
        let errors = validate_proposed_ends_on_change(
            starts_on,
            None,
            ProposedEndsOnChange {
                ends_on: Some(NaiveDate::from_ymd_opt(2026, 12, 31).unwrap()),
            },
        )
        .unwrap_err();
        assert!(errors
            .iter()
            .any(|e| e.field == "endsOn" && e.code == "before_start"));
    }

    #[test]
    fn proposed_ends_on_change_rejects_a_value_identical_to_the_current_one() {
        let starts_on = NaiveDate::from_ymd_opt(2027, 1, 1).unwrap();
        let current_ends_on = Some(NaiveDate::from_ymd_opt(2027, 12, 31).unwrap());
        let errors = validate_proposed_ends_on_change(
            starts_on,
            current_ends_on,
            ProposedEndsOnChange {
                ends_on: current_ends_on,
            },
        )
        .unwrap_err();
        assert!(errors
            .iter()
            .any(|e| e.field == "endsOn" && e.code == "unchanged"));

        // An indefinite contract proposing "still indefinite" is equally a
        // no-op.
        let errors = validate_proposed_ends_on_change(
            starts_on,
            None,
            ProposedEndsOnChange { ends_on: None },
        )
        .unwrap_err();
        assert!(errors
            .iter()
            .any(|e| e.field == "endsOn" && e.code == "unchanged"));
    }

    #[test]
    fn proposed_payment_due_day_change_accepts_a_different_valid_day() {
        let changed = validate_proposed_payment_due_day_change(
            15,
            ProposedPaymentDueDayChange {
                payment_due_day: 20,
            },
        )
        .unwrap();
        assert_eq!(changed.payment_due_day, 20);
    }

    #[test]
    fn proposed_payment_due_day_change_rejects_out_of_range() {
        for bad in [0, 32] {
            let errors = validate_proposed_payment_due_day_change(
                15,
                ProposedPaymentDueDayChange {
                    payment_due_day: bad,
                },
            )
            .unwrap_err();
            assert!(errors
                .iter()
                .any(|e| e.field == "paymentDueDay" && e.code == "out_of_range"));
        }
    }

    #[test]
    fn proposed_payment_due_day_change_rejects_the_current_value() {
        let errors = validate_proposed_payment_due_day_change(
            15,
            ProposedPaymentDueDayChange {
                payment_due_day: 15,
            },
        )
        .unwrap_err();
        assert!(errors
            .iter()
            .any(|e| e.field == "paymentDueDay" && e.code == "unchanged"));
    }

    #[test]
    fn proposed_monthly_rent_amount_change_accepts_a_different_valid_amount() {
        let changed = validate_proposed_monthly_rent_amount_change(
            1_450_000,
            ProposedMonthlyRentAmountChange {
                monthly_rent_amount_minor: 1_600_000,
            },
        )
        .unwrap();
        assert_eq!(changed.monthly_rent_amount_minor, 1_600_000);
    }

    #[test]
    fn proposed_monthly_rent_amount_change_rejects_non_positive_and_over_the_maximum() {
        for bad in [0, -100, MAX_AMOUNT_MINOR + 1] {
            let errors = validate_proposed_monthly_rent_amount_change(
                1_450_000,
                ProposedMonthlyRentAmountChange {
                    monthly_rent_amount_minor: bad,
                },
            )
            .unwrap_err();
            assert!(errors
                .iter()
                .any(|e| e.field == "monthlyRentAmountMinor" && e.code == "out_of_range"));
        }
    }

    #[test]
    fn proposed_monthly_rent_amount_change_rejects_the_current_value() {
        let errors = validate_proposed_monthly_rent_amount_change(
            1_450_000,
            ProposedMonthlyRentAmountChange {
                monthly_rent_amount_minor: 1_450_000,
            },
        )
        .unwrap_err();
        assert!(errors
            .iter()
            .any(|e| e.field == "monthlyRentAmountMinor" && e.code == "unchanged"));
    }

    #[test]
    fn validates_termination_date_bounds() {
        let starts_on = NaiveDate::from_ymd_opt(2027, 1, 1).unwrap();
        let ends_on = Some(NaiveDate::from_ymd_opt(2027, 12, 31).unwrap());

        assert!(validate_termination(
            starts_on,
            ends_on,
            NaiveDate::from_ymd_opt(2027, 6, 1).unwrap()
        )
        .is_ok());

        let before_start = validate_termination(
            starts_on,
            ends_on,
            NaiveDate::from_ymd_opt(2026, 12, 31).unwrap(),
        )
        .unwrap_err();
        assert!(before_start
            .iter()
            .any(|e| e.field == "terminatedOn" && e.code == "before_start"));

        let after_end = validate_termination(
            starts_on,
            ends_on,
            NaiveDate::from_ymd_opt(2028, 1, 1).unwrap(),
        )
        .unwrap_err();
        assert!(after_end
            .iter()
            .any(|e| e.field == "terminatedOn" && e.code == "after_planned_end"));
    }

    #[test]
    fn rejects_an_empty_party_list() {
        let errors = validate_contract_parties(&[]).unwrap_err();
        assert!(errors
            .iter()
            .any(|e| e.field == "parties" && e.code == "required"));
    }

    #[test]
    fn rejects_more_than_the_maximum_number_of_parties() {
        let one_primary = std::iter::once(NewContractParty {
            person_ref: PartyPersonRef::New(0),
            is_primary_contact: true,
        });
        let rest = (1..=MAX_PARTIES).map(|i| NewContractParty {
            person_ref: PartyPersonRef::New(i),
            is_primary_contact: false,
        });
        let too_many: Vec<_> = one_primary.chain(rest).collect();
        assert_eq!(too_many.len(), MAX_PARTIES + 1);

        let errors = validate_contract_parties(&too_many).unwrap_err();
        assert!(errors
            .iter()
            .any(|e| e.field == "parties" && e.code == "too_many"));
    }

    #[test]
    fn accepts_exactly_the_maximum_number_of_parties() {
        let parties: Vec<_> = (0..MAX_PARTIES)
            .map(|i| NewContractParty {
                person_ref: PartyPersonRef::New(i),
                is_primary_contact: i == 0,
            })
            .collect();
        assert!(validate_contract_parties(&parties).is_ok());
    }

    #[test]
    fn requires_exactly_one_primary_contact() {
        let no_primary = [
            NewContractParty {
                person_ref: PartyPersonRef::New(0),
                is_primary_contact: false,
            },
            NewContractParty {
                person_ref: PartyPersonRef::New(1),
                is_primary_contact: false,
            },
        ];
        let errors = validate_contract_parties(&no_primary).unwrap_err();
        assert!(errors.iter().any(|e| e.code == "primary_contact_required"));

        let two_primary = [
            NewContractParty {
                person_ref: PartyPersonRef::New(0),
                is_primary_contact: true,
            },
            NewContractParty {
                person_ref: PartyPersonRef::New(1),
                is_primary_contact: true,
            },
        ];
        let errors = validate_contract_parties(&two_primary).unwrap_err();
        assert!(errors.iter().any(|e| e.code == "multiple_primary_contacts"));

        let one_primary = [
            NewContractParty {
                person_ref: PartyPersonRef::New(0),
                is_primary_contact: true,
            },
            NewContractParty {
                person_ref: PartyPersonRef::New(1),
                is_primary_contact: false,
            },
        ];
        assert!(validate_contract_parties(&one_primary).is_ok());
    }

    #[test]
    fn rejects_the_same_existing_person_selected_twice() {
        let id = Uuid::new_v4();
        let parties = [
            NewContractParty {
                person_ref: PartyPersonRef::Existing(id),
                is_primary_contact: true,
            },
            NewContractParty {
                person_ref: PartyPersonRef::Existing(id),
                is_primary_contact: false,
            },
        ];
        let errors = validate_contract_parties(&parties).unwrap_err();
        assert!(errors.iter().any(|e| e.code == "duplicate_person"));
    }

    #[test]
    fn rejects_the_same_new_person_index_referenced_twice() {
        let parties = [
            NewContractParty {
                person_ref: PartyPersonRef::New(0),
                is_primary_contact: true,
            },
            NewContractParty {
                person_ref: PartyPersonRef::New(0),
                is_primary_contact: false,
            },
        ];
        let errors = validate_contract_parties(&parties).unwrap_err();
        assert!(errors.iter().any(|e| e.code == "duplicate_person"));
    }

    #[test]
    fn distinct_new_person_indices_and_a_mix_with_existing_people_are_accepted() {
        let parties = [
            NewContractParty {
                person_ref: PartyPersonRef::New(0),
                is_primary_contact: true,
            },
            NewContractParty {
                person_ref: PartyPersonRef::New(1),
                is_primary_contact: false,
            },
            NewContractParty {
                person_ref: PartyPersonRef::Existing(Uuid::new_v4()),
                is_primary_contact: false,
            },
        ];
        assert!(validate_contract_parties(&parties).is_ok());
    }
}
