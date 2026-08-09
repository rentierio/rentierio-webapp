//! Recurring charge domain types and validation.
//!
//! A recurring charge is a versioned, effective-dated term attached to a
//! [`crate::rental_contract::ValidatedRentalContract`] (referenced here only
//! by its `contract_id` — the `db` crate resolves and locks the actual
//! contract row): "this contract owes `amount_minor` `currency_code` for
//! `category`, due on `due_day` of the month, from `valid_from` (until
//! `valid_to`, or indefinitely)". Rent, every supported utility/service
//! category, and a free-form `custom` category all share this one shape —
//! see [`ChargeCategory`].
//!
//! ## Single source of truth for base rent
//!
//! [`crate::rental_contract::ValidatedRentalContract::monthly_rent_amount_minor`]
//! remains the contractual rent *as agreed at signing* — like
//! `required_deposit_amount_minor`, it is a historical term of the contract
//! and this PR does not change how or when it is written. Once a contract
//! has recurring charges, however, the [`ChargeCategory::Rent`] charge
//! effective on a given date (via [`is_effective_on`]) is the single source
//! of truth for what rent is actually due on that date — not the contract's
//! stored field. Rent changes over the life of a contract (e.g. an
//! indexation increase) are expressed as a new `Rent` charge version with
//! its own `valid_from`/`valid_to`, never by mutating the contract row or an
//! already-closed charge version. Any later phase that needs "the current
//! monthly rent" (the monthly-obligation engine, settlements, dashboards)
//! must read the effective `Rent` charge as of the relevant date once one
//! exists, and fall back to the contract's own field whenever *no* `Rent`
//! charge is effective on that specific date — whether because the
//! contract has none at all yet, its first version starts later than the
//! date in question, or an uncovered gap exists between two versions'
//! `valid_from..=valid_to` ranges. This PR only establishes that rule and
//! the type that carries it; creating, listing, and superseding charge
//! versions is the `db`-crate repository work planned for the next PR
//! (`.agents/roadmap.md`'s PR 2.2), and is also where "every contract has a
//! `Rent` charge" or "no gaps between a contract's `Rent` versions" would
//! be enforced, if either ever needs to be.
//!
//! This module deliberately has no notion of "the same charge definition
//! across versions" (e.g. preventing two `Rent` versions on the same
//! contract from having overlapping `valid_from..=valid_to` ranges) — that
//! invariant belongs to PR 2.2, which is what actually persists and
//! supersedes versions.
//!
//! ## Update PR 2.2: creating, superseding, and ending versions
//!
//! [`validate_new_recurring_charge`] validates a charge definition's first
//! version (identity — `contract_id`/[`ChargeCategory`]/`custom_label` —
//! plus terms). Changing an *existing* charge going forward never mutates
//! a version in place (see the module's opening paragraph): a caller
//! either supersedes it — [`validate_new_recurring_charge_version`]
//! validates the new terms, [`validate_supersession`] checks the new
//! version's `valid_from` against the version it replaces — or ends it
//! outright with no replacement ([`validate_charge_end`]). The `db` crate
//! (`db::recurring_charges`) is what actually loads the version being
//! superseded/ended, closes its `valid_to`, and — for a supersession —
//! inserts the new row, inside one transaction; non-overlapping effective
//! periods per charge definition are additionally enforced by a PostgreSQL
//! exclusion constraint, not just these application-level checks.
//!
//! ## Update PR X: billing periods
//!
//! A charge's rate never changes partway through a billing period — one
//! calendar month, starting on the same day-of-month as the contract's own
//! `starts_on` (clamped to a shorter month's last day exactly like
//! [`crate::monthly_obligation`]'s `clamp_due_day` clamps a charge's
//! `due_day`). Every new `valid_from` must therefore be a period start
//! ([`validate_valid_from_is_period_start`]), and every new `valid_to`
//! (whether from `create`'s optional bound or `end`'s `ending_valid_to`)
//! must be a period end ([`validate_valid_to_is_period_end`]) — checked on
//! every write (`create`, `supersede`, `end`), never retroactively against
//! rows written before this rule existed. Existing non-conforming rows are
//! deliberately left as-is (displayed using whatever date they actually
//! have) — there is no migration and no backfill for this rule.
//!
//! ## Update PR Y: editing a not-yet-effective planned change
//!
//! A narrow, explicit exception to "a version is never overwritten in
//! place": a version whose `valid_from` is still in the future has never
//! been the basis for any predicted obligation or settlement, so it may be
//! edited in place or deleted outright instead of only ever superseded —
//! see [`validate_planned_edit`]. This only ever applies to a charge
//! definition's *currently open* version (`valid_to IS NULL`) that also
//! hasn't started yet; a version that has already become effective (its
//! `valid_from` is today or earlier) remains supersede-only, forever. The
//! `db` crate (`db::recurring_charges::edit_planned`/`delete_planned`) is
//! what actually re-checks this against "today" under the row's lock (to
//! close the race where the version becomes effective between the user
//! opening the edit dialog and submitting it), and what reopens/re-bounds
//! the immediately preceding version so cancelling or moving a planned
//! change never leaves a gap or a permanently "phantom" entry behind.

use chrono::{Datelike, NaiveDate};
use uuid::Uuid;

use crate::rental_contract::{MAX_AMOUNT_MINOR, SUPPORTED_CURRENCY_CODES};
use crate::validation::{push_optional, FieldError};

pub const CUSTOM_LABEL_MAX_LEN: usize = 100;

/// Reuses the same day-of-month bounds as
/// `rental_contract::{MIN,MAX}_PAYMENT_DUE_DAY` — a charge's due day is the
/// same "day of month, 1-31" concept, just scoped to one charge rather than
/// a whole contract's rent. What a value of 29-31 resolves to in a shorter
/// month is deliberately left undefined by this PR (no code here reads or
/// interprets `due_day` at all) — deciding and documenting that calendar
/// behavior is explicitly PR 2.4's job once a monthly-obligation engine
/// exists to need the answer (`.agents/roadmap.md`: "Define ... due-day
/// behavior for short months"). The range is not restricted to a
/// same-in-every-month value (e.g. 1-28) because a due day of 30 or 31 is
/// a real, common billing choice, the same reason
/// `rental_contract::MAX_PAYMENT_DUE_DAY` already allows it.
pub const MIN_DUE_DAY: i32 = 1;
pub const MAX_DUE_DAY: i32 = 31;

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("unsupported charge category")]
pub struct ChargeCategoryParseError;

/// The kind of recurring charge. `Custom` is the only category paired with
/// a free-text label (see [`NewRecurringCharge::custom_label`]) — every
/// other category is already a stable, named concept on its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChargeCategory {
    Rent,
    Water,
    Electricity,
    Gas,
    Heating,
    Waste,
    Cleaning,
    CommonAreaElectricity,
    Internet,
    Custom,
}

impl ChargeCategory {
    pub fn as_str(self) -> &'static str {
        match self {
            ChargeCategory::Rent => "rent",
            ChargeCategory::Water => "water",
            ChargeCategory::Electricity => "electricity",
            ChargeCategory::Gas => "gas",
            ChargeCategory::Heating => "heating",
            ChargeCategory::Waste => "waste",
            ChargeCategory::Cleaning => "cleaning",
            ChargeCategory::CommonAreaElectricity => "common_area_electricity",
            ChargeCategory::Internet => "internet",
            ChargeCategory::Custom => "custom",
        }
    }

    pub fn is_custom(self) -> bool {
        matches!(self, ChargeCategory::Custom)
    }
}

impl std::fmt::Display for ChargeCategory {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

impl std::str::FromStr for ChargeCategory {
    type Err = ChargeCategoryParseError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "rent" => Ok(ChargeCategory::Rent),
            "water" => Ok(ChargeCategory::Water),
            "electricity" => Ok(ChargeCategory::Electricity),
            "gas" => Ok(ChargeCategory::Gas),
            "heating" => Ok(ChargeCategory::Heating),
            "waste" => Ok(ChargeCategory::Waste),
            "cleaning" => Ok(ChargeCategory::Cleaning),
            "common_area_electricity" => Ok(ChargeCategory::CommonAreaElectricity),
            "internet" => Ok(ChargeCategory::Internet),
            "custom" => Ok(ChargeCategory::Custom),
            _ => Err(ChargeCategoryParseError),
        }
    }
}

/// Raw, unvalidated recurring-charge fields as received from an API
/// request. `contract_id` is not itself validated here (it's already a
/// well-formed UUID by the time it reaches this type) — its existence,
/// workspace, and status are checked by the `db` layer, same as
/// `NewRentalContract::unit_id`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewRecurringCharge {
    pub contract_id: Uuid,
    pub category: String,
    /// Required (non-blank) if and only if `category` parses to
    /// [`ChargeCategory::Custom`] — every other category already has a
    /// stable name and must not carry one. See
    /// [`validate_new_recurring_charge`].
    pub custom_label: Option<String>,
    pub amount_minor: i64,
    pub currency_code: String,
    pub valid_from: NaiveDate,
    pub valid_to: Option<NaiveDate>,
    pub due_day: i32,
    pub participates_in_settlement: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValidatedRecurringCharge {
    pub contract_id: Uuid,
    pub category: ChargeCategory,
    pub custom_label: Option<String>,
    pub amount_minor: i64,
    pub currency_code: String,
    pub valid_from: NaiveDate,
    pub valid_to: Option<NaiveDate>,
    pub due_day: i32,
    pub participates_in_settlement: bool,
}

/// The terms shared by a charge's first version ([`NewRecurringCharge`])
/// and every version that later supersedes it
/// ([`NewRecurringChargeVersion`]) — everything except the identity fields
/// (`contract_id`/category/`custom_label`) that stay fixed for the life of
/// a charge definition. Validated together by [`validate_terms`] so the
/// two callers can never drift out of sync on amount/currency/period/
/// due-day rules.
struct RawTerms {
    amount_minor: i64,
    currency_code: String,
    valid_from: NaiveDate,
    valid_to: Option<NaiveDate>,
    due_day: i32,
}

struct ValidatedTerms {
    amount_minor: i64,
    currency_code: String,
    due_day: i32,
}

/// Validates `amount_minor`, `currency_code`, `valid_from`/`valid_to`
/// ordering, and `due_day` — the fields both [`validate_new_recurring_charge`]
/// and [`validate_new_recurring_charge_version`] need. Pushes onto the
/// caller's shared `errors` list rather than returning its own, so a
/// caller can combine these errors with identity-field errors (category,
/// `custom_label`) before deciding whether the whole input is valid.
fn validate_terms(errors: &mut Vec<FieldError>, input: &RawTerms) -> Option<ValidatedTerms> {
    let amount_valid = if input.amount_minor <= 0 {
        errors.push(FieldError::new(
            "amountMinor",
            "out_of_range",
            "amountMinor must be a positive amount.",
        ));
        false
    } else if input.amount_minor > MAX_AMOUNT_MINOR {
        errors.push(FieldError::new(
            "amountMinor",
            "out_of_range",
            format!("amountMinor must be at most {MAX_AMOUNT_MINOR}."),
        ));
        false
    } else {
        true
    };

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

    if let Some(valid_to) = input.valid_to {
        if valid_to < input.valid_from {
            errors.push(FieldError::new(
                "validTo",
                "before_valid_from",
                "validTo must not be before validFrom.",
            ));
        }
    }

    let due_day_valid = (MIN_DUE_DAY..=MAX_DUE_DAY).contains(&input.due_day);
    if !due_day_valid {
        errors.push(FieldError::new(
            "dueDay",
            "out_of_range",
            format!("dueDay must be between {MIN_DUE_DAY} and {MAX_DUE_DAY}."),
        ));
    }

    match (amount_valid, currency_code, due_day_valid) {
        (true, Some(currency_code), true) => Some(ValidatedTerms {
            amount_minor: input.amount_minor,
            currency_code,
            due_day: input.due_day,
        }),
        _ => None,
    }
}

/// Validate and normalize a single recurring charge's fields. This does not
/// check the contract's existence/workspace/status, or any other charge
/// already effective on the same contract — both need database access and
/// belong to the `db` layer (see the module doc comment).
pub fn validate_new_recurring_charge(
    input: NewRecurringCharge,
) -> Result<ValidatedRecurringCharge, Vec<FieldError>> {
    let mut errors: Vec<FieldError> = Vec::new();

    let category = match input.category.trim().parse::<ChargeCategory>() {
        Ok(category) => Some(category),
        Err(_) => {
            errors.push(FieldError::new(
                "category",
                "invalid_choice",
                "category must be one of: rent, water, electricity, gas, heating, waste, \
                 cleaning, common_area_electricity, internet, custom.",
            ));
            None
        }
    };

    // `push_optional` returns the outer `None` only when it already pushed
    // its own `too_long` error — in that case the category/label pairing
    // below must not run at all, or a too-long label would additionally
    // (and wrongly) be reported as "required"/"not_allowed" on top of
    // "too_long". Only a `Some(_)` (normalization succeeded, blank treated
    // as absent) is a real "was a label given or not" signal.
    let custom_label = push_optional(
        &mut errors,
        "customLabel",
        input.custom_label.as_deref(),
        CUSTOM_LABEL_MAX_LEN,
    );
    if let Some(custom_label_value) = &custom_label {
        match (category, custom_label_value) {
            (Some(ChargeCategory::Custom), None) => {
                errors.push(FieldError::new(
                    "customLabel",
                    "required",
                    "customLabel is required when category is custom.",
                ));
            }
            (Some(category), Some(_)) if !category.is_custom() => {
                errors.push(FieldError::new(
                    "customLabel",
                    "not_allowed",
                    "customLabel is only allowed when category is custom.",
                ));
            }
            _ => {}
        }
    }

    let terms = validate_terms(
        &mut errors,
        &RawTerms {
            amount_minor: input.amount_minor,
            currency_code: input.currency_code,
            valid_from: input.valid_from,
            valid_to: input.valid_to,
            due_day: input.due_day,
        },
    );

    if !errors.is_empty() {
        return Err(errors);
    }
    let terms = terms.expect("validated above: errors is empty");

    Ok(ValidatedRecurringCharge {
        contract_id: input.contract_id,
        category: category.expect("validated above: errors is empty"),
        custom_label: custom_label.expect("validated above: errors is empty"),
        amount_minor: terms.amount_minor,
        currency_code: terms.currency_code,
        valid_from: input.valid_from,
        valid_to: input.valid_to,
        due_day: terms.due_day,
        participates_in_settlement: input.participates_in_settlement,
    })
}

/// Terms for a new version that supersedes a charge definition's currently
/// open version — every field an existing charge can change going forward,
/// excluding its identity (`contract_id`/category/`custom_label`), which
/// stays fixed for the life of the definition. See
/// [`validate_new_recurring_charge_version`] and [`validate_supersession`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewRecurringChargeVersion {
    pub amount_minor: i64,
    pub currency_code: String,
    pub valid_from: NaiveDate,
    pub valid_to: Option<NaiveDate>,
    pub due_day: i32,
    pub participates_in_settlement: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValidatedRecurringChargeVersion {
    pub amount_minor: i64,
    pub currency_code: String,
    pub valid_from: NaiveDate,
    pub valid_to: Option<NaiveDate>,
    pub due_day: i32,
    pub participates_in_settlement: bool,
}

/// Validate a new version's own terms — the same amount/currency/period/
/// due-day rules [`validate_new_recurring_charge`] applies, minus the
/// identity fields a supersession never changes. Does not check the
/// version it would replace; see [`validate_supersession`] for that.
pub fn validate_new_recurring_charge_version(
    input: NewRecurringChargeVersion,
) -> Result<ValidatedRecurringChargeVersion, Vec<FieldError>> {
    let mut errors: Vec<FieldError> = Vec::new();

    let terms = validate_terms(
        &mut errors,
        &RawTerms {
            amount_minor: input.amount_minor,
            currency_code: input.currency_code,
            valid_from: input.valid_from,
            valid_to: input.valid_to,
            due_day: input.due_day,
        },
    );

    if !errors.is_empty() {
        return Err(errors);
    }
    let terms = terms.expect("validated above: errors is empty");

    Ok(ValidatedRecurringChargeVersion {
        amount_minor: terms.amount_minor,
        currency_code: terms.currency_code,
        valid_from: input.valid_from,
        valid_to: input.valid_to,
        due_day: terms.due_day,
        participates_in_settlement: input.participates_in_settlement,
    })
}

/// Validate that a new version may supersede the currently open version
/// starting at `existing_valid_from`: the new version's `valid_from` must
/// be strictly after it, so the version being replaced always keeps at
/// least one day of effective history rather than being backdated over
/// entirely. The `db` crate is what actually loads `existing_valid_from`
/// (from the row being superseded, locked inside the same transaction that
/// closes it and inserts the new one) — this function only checks the two
/// dates against each other.
pub fn validate_supersession(
    existing_valid_from: NaiveDate,
    new_valid_from: NaiveDate,
) -> Result<(), Vec<FieldError>> {
    if new_valid_from <= existing_valid_from {
        Err(vec![FieldError::new(
            "validFrom",
            "not_after_current_version",
            "validFrom must be strictly after the current version's validFrom.",
        )])
    } else {
        Ok(())
    }
}

/// Validate a request to end a charge definition's currently open version
/// as of `ending_valid_to`, with no replacement version — the charge
/// definition simply stops applying from that date on. Mirrors
/// [`crate::rental_contract::validate_termination`]'s single bound check;
/// unlike a contract, a charge version has no separate "originally
/// planned end" to preserve, so there is nothing else to validate against.
pub fn validate_charge_end(
    existing_valid_from: NaiveDate,
    ending_valid_to: NaiveDate,
) -> Result<(), Vec<FieldError>> {
    if ending_valid_to < existing_valid_from {
        Err(vec![FieldError::new(
            "validTo",
            "before_valid_from",
            "validTo must not be before the current version's validFrom.",
        )])
    } else {
        Ok(())
    }
}

/// Validate that a version being edited or deleted in place (see the module
/// doc comment's "Update PR Y" section) genuinely hasn't taken effect yet —
/// `valid_from` strictly after `today`. A version whose `valid_from` is
/// today counts as already effective (inclusive, mirroring
/// [`is_effective_on`]'s own inclusive lower bound): "hasn't started" means
/// nothing has ever been priced against it yet, and today's billing period
/// has already begun. The `db` crate calls this twice for an edit — once
/// against the existing row's own `valid_from` (has it become effective
/// since the edit dialog was opened?) and once against the submitted new
/// `valid_from` (a caller must not be able to use this path to backdate a
/// version into being "already effective" retroactively) — and once for a
/// delete, against the existing row's `valid_from` only.
pub fn validate_planned_edit(
    valid_from: NaiveDate,
    today: NaiveDate,
) -> Result<(), Vec<FieldError>> {
    if valid_from <= today {
        Err(vec![FieldError::new(
            "validFrom",
            "already_effective",
            "This version has already taken effect and can no longer be edited or removed \
             directly — change it with a new version starting from a later period instead.",
        )])
    } else {
        Ok(())
    }
}

/// Validate that a charge's currency matches its parent contract's own
/// `currency_code` — every other financial term on a tenancy (rent,
/// deposit) already shares one currency, and a charge (also a financial
/// term on that same contract) must not be able to introduce a second
/// one, which later phases (obligations, settlements) would otherwise
/// have to sum across incompatible currencies. Applies to both a brand
/// new charge and a version superseding an existing one — the `db` crate
/// is what actually loads `contract_currency_code` (from the contract row
/// locked inside the same transaction as the insert).
pub fn validate_charge_currency_matches_contract(
    contract_currency_code: &str,
    charge_currency_code: &str,
) -> Result<(), Vec<FieldError>> {
    if charge_currency_code == contract_currency_code {
        Ok(())
    } else {
        Err(vec![FieldError::new(
            "currencyCode",
            "must_match_contract_currency",
            format!("currencyCode must match the contract's currency ({contract_currency_code})."),
        )])
    }
}

/// Validate that a brand new charge's `valid_from` is not before its
/// parent contract's own `starts_on` — a charge cannot take effect before
/// the tenancy it belongs to has even begun. Only meant for a charge's
/// first version (called from the `db` crate's `recurring_charges::create`):
/// a version superseding an existing one is already constrained to start
/// after that version's own `valid_from` ([`validate_supersession`]),
/// which is itself already on or after the contract's `starts_on` by
/// induction, so re-checking there would be redundant. Deliberately does
/// not bound the *upper* end (the contract's `endsOn`/`terminatedOn`) —
/// see `.agents/roadmap.md`'s PR 2.4, which decides how a charge period
/// interacts with the end of a tenancy once the monthly-obligation engine
/// actually needs the answer.
pub fn validate_new_charge_starts_on_or_after_contract(
    contract_starts_on: NaiveDate,
    charge_valid_from: NaiveDate,
) -> Result<(), Vec<FieldError>> {
    if charge_valid_from < contract_starts_on {
        Err(vec![FieldError::new(
            "validFrom",
            "before_contract_start",
            "validFrom must not be before the contract's startsOn.",
        )])
    } else {
        Ok(())
    }
}

/// The billing-period start within `year`/`month` a contract starting on
/// `contract_starts_on` establishes — the same day-of-month, clamped to a
/// shorter month's actual last day exactly like
/// [`crate::monthly_obligation`]'s own `clamp_due_day` clamps a charge's
/// `due_day`, just anchored to the contract's own start day instead. A
/// contract starting on the 31st therefore has a period starting on
/// February's 28th (or 29th), not a rollover into March — the same
/// short-month behavior `clamp_due_day`'s doc comment already establishes
/// for due days.
fn period_start_in_month(contract_starts_on: NaiveDate, year: i32, month: u32) -> NaiveDate {
    let month_anchor = NaiveDate::from_ymd_opt(year, month, 1)
        .expect("year/month taken from an existing valid NaiveDate stays in range");
    let last_day = crate::monthly_obligation::days_in_month(month_anchor) as u32;
    let day = contract_starts_on.day().min(last_day);
    NaiveDate::from_ymd_opt(year, month, day).expect("day is clamped within this month's own range")
}

/// Whether `candidate` is the start of one of `contract_starts_on`'s
/// billing periods — see the module doc comment's "Update PR X: billing
/// periods" section. Each calendar month has exactly one such date, so
/// this reduces to recomputing it for `candidate`'s own month and checking
/// equality, without needing to walk forward from `contract_starts_on`
/// itself.
pub fn is_period_start(contract_starts_on: NaiveDate, candidate: NaiveDate) -> bool {
    candidate == period_start_in_month(contract_starts_on, candidate.year(), candidate.month())
}

/// Validate that a new or superseding version's `valid_from` lands exactly
/// on one of the contract's billing-period boundaries — a charge's rate
/// never changes partway through a period (see the module doc comment), so
/// any date that isn't itself a period start can never be a legitimate
/// `valid_from`. Deliberately does not look at any existing data: rows
/// written before this rule existed may not satisfy it, and are left alone
/// (displayed as-is) rather than migrated — this only ever gates a new
/// write.
pub fn validate_valid_from_is_period_start(
    contract_starts_on: NaiveDate,
    valid_from: NaiveDate,
) -> Result<(), Vec<FieldError>> {
    if is_period_start(contract_starts_on, valid_from) {
        Ok(())
    } else {
        Err(vec![FieldError::new(
            "validFrom",
            "not_period_start",
            "validFrom must be the start of a billing period.",
        )])
    }
}

/// Validate that a `valid_to` lands exactly on the end of one of the
/// contract's billing periods — the day before the next period's start.
/// Mirrors [`validate_valid_from_is_period_start`] for the closing end of a
/// charge's coverage (`create`'s optional `valid_to`, or `end`'s
/// `ending_valid_to`), for the same reason: a rate can't stop applying
/// partway through a period either.
pub fn validate_valid_to_is_period_end(
    contract_starts_on: NaiveDate,
    valid_to: NaiveDate,
) -> Result<(), Vec<FieldError>> {
    // `succ_opt()` only returns `None` at `NaiveDate::MAX`, far beyond any
    // realistic `valid_to` — treated as "not a period end" rather than
    // panicking, the same defensive style `supersede`'s own `pred_opt()`
    // handling in the `db` crate uses for the opposite direction.
    let is_period_end = valid_to
        .succ_opt()
        .is_some_and(|next_day| is_period_start(contract_starts_on, next_day));
    if is_period_end {
        Ok(())
    } else {
        Err(vec![FieldError::new(
            "validTo",
            "not_period_end",
            "validTo must be the end of a billing period.",
        )])
    }
}

/// Whether a charge version with this `valid_from`/`valid_to` is the
/// effective one on `on_date` — inclusive on both ends, mirroring
/// [`crate::rental_contract`]'s inclusive `starts_on..=ends_on` semantics. A
/// `None` `valid_to` means the version has no planned end yet. This is the
/// mechanism the module doc comment's "single source of truth for base
/// rent" rule refers to: a caller looking for "the rent due on date X"
/// filters a contract's `Rent`-category charges down to the one where this
/// returns `true` for `X`.
pub fn is_effective_on(
    valid_from: NaiveDate,
    valid_to: Option<NaiveDate>,
    on_date: NaiveDate,
) -> bool {
    valid_from <= on_date && valid_to.is_none_or(|valid_to| on_date <= valid_to)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn valid_input() -> NewRecurringCharge {
        NewRecurringCharge {
            contract_id: Uuid::new_v4(),
            category: "water".to_string(),
            custom_label: None,
            amount_minor: 25_000,
            currency_code: "czk".to_string(),
            valid_from: NaiveDate::from_ymd_opt(2027, 1, 1).unwrap(),
            valid_to: None,
            due_day: 15,
            participates_in_settlement: true,
        }
    }

    #[test]
    fn round_trips_every_category_through_str() {
        for category in [
            ChargeCategory::Rent,
            ChargeCategory::Water,
            ChargeCategory::Electricity,
            ChargeCategory::Gas,
            ChargeCategory::Heating,
            ChargeCategory::Waste,
            ChargeCategory::Cleaning,
            ChargeCategory::CommonAreaElectricity,
            ChargeCategory::Internet,
            ChargeCategory::Custom,
        ] {
            assert_eq!(
                category.as_str().parse::<ChargeCategory>().unwrap(),
                category
            );
        }
    }

    #[test]
    fn rejects_an_unknown_category() {
        assert!("rates".parse::<ChargeCategory>().is_err());
    }

    #[test]
    fn serde_representation_matches_as_str() {
        for category in [ChargeCategory::Rent, ChargeCategory::CommonAreaElectricity] {
            let json = serde_json::to_string(&category).unwrap();
            assert_eq!(json, format!("\"{}\"", category.as_str()));
        }
    }

    #[test]
    fn accepts_valid_input_and_normalizes_currency() {
        let validated = validate_new_recurring_charge(valid_input()).unwrap();
        assert_eq!(validated.currency_code, "CZK");
        assert_eq!(validated.category, ChargeCategory::Water);
    }

    #[test]
    fn rejects_an_invalid_category() {
        let mut input = valid_input();
        input.category = "rates".to_string();
        let errors = validate_new_recurring_charge(input).unwrap_err();
        assert!(errors.iter().any(|e| e.field == "category"));
    }

    #[test]
    fn requires_a_custom_label_when_category_is_custom() {
        let mut input = valid_input();
        input.category = "custom".to_string();
        input.custom_label = None;
        let errors = validate_new_recurring_charge(input).unwrap_err();
        assert!(errors
            .iter()
            .any(|e| e.field == "customLabel" && e.code == "required"));
    }

    #[test]
    fn accepts_a_custom_category_with_a_label() {
        let mut input = valid_input();
        input.category = "custom".to_string();
        input.custom_label = Some("Parking".to_string());
        let validated = validate_new_recurring_charge(input).unwrap();
        assert_eq!(validated.category, ChargeCategory::Custom);
        assert_eq!(validated.custom_label, Some("Parking".to_string()));
    }

    #[test]
    fn rejects_a_custom_label_on_a_non_custom_category() {
        let mut input = valid_input();
        input.custom_label = Some("Parking".to_string());
        let errors = validate_new_recurring_charge(input).unwrap_err();
        assert!(errors
            .iter()
            .any(|e| e.field == "customLabel" && e.code == "not_allowed"));
    }

    #[test]
    fn a_blank_custom_label_is_treated_as_absent() {
        let mut input = valid_input();
        input.category = "custom".to_string();
        input.custom_label = Some("   ".to_string());
        let errors = validate_new_recurring_charge(input).unwrap_err();
        assert!(errors
            .iter()
            .any(|e| e.field == "customLabel" && e.code == "required"));
    }

    /// A too-long label on a `custom` charge must be reported once, as
    /// `too_long` — not also as `required` (a label *was* supplied, just
    /// an invalid one; treating the failed normalization as "absent" would
    /// wrongly add a second, contradictory error).
    #[test]
    fn a_too_long_custom_label_reports_only_too_long_not_also_required() {
        let mut input = valid_input();
        input.category = "custom".to_string();
        input.custom_label = Some("a".repeat(CUSTOM_LABEL_MAX_LEN + 1));
        let errors = validate_new_recurring_charge(input).unwrap_err();
        assert!(errors
            .iter()
            .any(|e| e.field == "customLabel" && e.code == "too_long"));
        assert!(!errors
            .iter()
            .any(|e| e.field == "customLabel" && e.code == "required"));
    }

    #[test]
    fn rejects_non_positive_amount() {
        for bad in [0, -100] {
            let mut input = valid_input();
            input.amount_minor = bad;
            let errors = validate_new_recurring_charge(input).unwrap_err();
            assert!(errors.iter().any(|e| e.field == "amountMinor"));
        }
    }

    #[test]
    fn rejects_amount_over_the_upper_bound() {
        let mut input = valid_input();
        input.amount_minor = MAX_AMOUNT_MINOR + 1;
        let errors = validate_new_recurring_charge(input).unwrap_err();
        assert!(errors.iter().any(|e| e.field == "amountMinor"));
    }

    #[test]
    fn rejects_an_unsupported_currency() {
        let mut input = valid_input();
        input.currency_code = "XYZ".to_string();
        let errors = validate_new_recurring_charge(input).unwrap_err();
        assert!(errors.iter().any(|e| e.field == "currencyCode"));
    }

    #[test]
    fn rejects_valid_to_before_valid_from() {
        let mut input = valid_input();
        input.valid_to = Some(NaiveDate::from_ymd_opt(2026, 12, 31).unwrap());
        let errors = validate_new_recurring_charge(input).unwrap_err();
        assert!(errors
            .iter()
            .any(|e| e.field == "validTo" && e.code == "before_valid_from"));
    }

    #[test]
    fn accepts_an_open_ended_charge_and_one_with_a_valid_to_on_or_after_valid_from() {
        let mut input = valid_input();
        input.valid_to = None;
        assert!(validate_new_recurring_charge(input).is_ok());

        let mut input = valid_input();
        input.valid_to = Some(input.valid_from);
        assert!(validate_new_recurring_charge(input).is_ok());
    }

    #[test]
    fn rejects_due_day_out_of_range() {
        for bad in [0, 32] {
            let mut input = valid_input();
            input.due_day = bad;
            let errors = validate_new_recurring_charge(input).unwrap_err();
            assert!(errors.iter().any(|e| e.field == "dueDay"));
        }
    }

    #[test]
    fn accepts_due_day_boundaries() {
        for boundary in [MIN_DUE_DAY, MAX_DUE_DAY] {
            let mut input = valid_input();
            input.due_day = boundary;
            assert!(validate_new_recurring_charge(input).is_ok());
        }
    }

    #[test]
    fn is_effective_on_bounds_checks_a_closed_version_inclusively() {
        let valid_from = NaiveDate::from_ymd_opt(2027, 1, 1).unwrap();
        let valid_to_date = NaiveDate::from_ymd_opt(2027, 6, 30).unwrap();
        let valid_to = Some(valid_to_date);

        assert!(!is_effective_on(
            valid_from,
            valid_to,
            NaiveDate::from_ymd_opt(2026, 12, 31).unwrap()
        ));
        assert!(is_effective_on(valid_from, valid_to, valid_from));
        assert!(is_effective_on(
            valid_from,
            valid_to,
            NaiveDate::from_ymd_opt(2027, 3, 15).unwrap()
        ));
        assert!(is_effective_on(valid_from, valid_to, valid_to_date));
        assert!(!is_effective_on(
            valid_from,
            valid_to,
            NaiveDate::from_ymd_opt(2027, 7, 1).unwrap()
        ));
    }

    #[test]
    fn is_effective_on_an_open_ended_version_is_effective_indefinitely_after_it_starts() {
        let valid_from = NaiveDate::from_ymd_opt(2027, 1, 1).unwrap();
        assert!(is_effective_on(valid_from, None, valid_from));
        assert!(is_effective_on(
            valid_from,
            None,
            NaiveDate::from_ymd_opt(2099, 1, 1).unwrap()
        ));
        assert!(!is_effective_on(
            valid_from,
            None,
            NaiveDate::from_ymd_opt(2026, 12, 31).unwrap()
        ));
    }

    // -----------------------------------------------------------------
    // validate_new_recurring_charge_version
    // -----------------------------------------------------------------

    fn valid_version_input() -> NewRecurringChargeVersion {
        NewRecurringChargeVersion {
            amount_minor: 27_500,
            currency_code: "czk".to_string(),
            valid_from: NaiveDate::from_ymd_opt(2027, 7, 1).unwrap(),
            valid_to: None,
            due_day: 15,
            participates_in_settlement: true,
        }
    }

    #[test]
    fn version_accepts_valid_input_and_normalizes_currency() {
        let validated = validate_new_recurring_charge_version(valid_version_input()).unwrap();
        assert_eq!(validated.currency_code, "CZK");
        assert_eq!(validated.amount_minor, 27_500);
    }

    #[test]
    fn version_rejects_non_positive_amount() {
        for bad in [0, -100] {
            let mut input = valid_version_input();
            input.amount_minor = bad;
            let errors = validate_new_recurring_charge_version(input).unwrap_err();
            assert!(errors.iter().any(|e| e.field == "amountMinor"));
        }
    }

    #[test]
    fn version_rejects_an_unsupported_currency() {
        let mut input = valid_version_input();
        input.currency_code = "XYZ".to_string();
        let errors = validate_new_recurring_charge_version(input).unwrap_err();
        assert!(errors.iter().any(|e| e.field == "currencyCode"));
    }

    #[test]
    fn version_rejects_valid_to_before_valid_from() {
        let mut input = valid_version_input();
        input.valid_to = Some(NaiveDate::from_ymd_opt(2027, 1, 1).unwrap());
        let errors = validate_new_recurring_charge_version(input).unwrap_err();
        assert!(errors
            .iter()
            .any(|e| e.field == "validTo" && e.code == "before_valid_from"));
    }

    #[test]
    fn version_rejects_due_day_out_of_range() {
        for bad in [0, 32] {
            let mut input = valid_version_input();
            input.due_day = bad;
            let errors = validate_new_recurring_charge_version(input).unwrap_err();
            assert!(errors.iter().any(|e| e.field == "dueDay"));
        }
    }

    #[test]
    fn version_reports_every_invalid_field_at_once() {
        let mut input = valid_version_input();
        input.amount_minor = 0;
        input.currency_code = "XYZ".to_string();
        input.due_day = 99;
        let errors = validate_new_recurring_charge_version(input).unwrap_err();
        assert!(errors.iter().any(|e| e.field == "amountMinor"));
        assert!(errors.iter().any(|e| e.field == "currencyCode"));
        assert!(errors.iter().any(|e| e.field == "dueDay"));
    }

    // -----------------------------------------------------------------
    // validate_supersession
    // -----------------------------------------------------------------

    #[test]
    fn supersession_requires_the_new_version_to_start_strictly_after_the_old_one() {
        let existing_valid_from = NaiveDate::from_ymd_opt(2027, 1, 1).unwrap();

        assert!(validate_supersession(
            existing_valid_from,
            NaiveDate::from_ymd_opt(2027, 1, 2).unwrap()
        )
        .is_ok());

        let same_day = validate_supersession(existing_valid_from, existing_valid_from).unwrap_err();
        assert!(same_day
            .iter()
            .any(|e| e.field == "validFrom" && e.code == "not_after_current_version"));

        let earlier = validate_supersession(
            existing_valid_from,
            NaiveDate::from_ymd_opt(2026, 12, 31).unwrap(),
        )
        .unwrap_err();
        assert!(earlier
            .iter()
            .any(|e| e.field == "validFrom" && e.code == "not_after_current_version"));
    }

    // -----------------------------------------------------------------
    // validate_charge_end
    // -----------------------------------------------------------------

    #[test]
    fn charge_end_accepts_a_date_on_or_after_valid_from() {
        let valid_from = NaiveDate::from_ymd_opt(2027, 1, 1).unwrap();
        assert!(validate_charge_end(valid_from, valid_from).is_ok());
        assert!(
            validate_charge_end(valid_from, NaiveDate::from_ymd_opt(2027, 6, 30).unwrap()).is_ok()
        );
    }

    #[test]
    fn charge_end_rejects_a_date_before_valid_from() {
        let valid_from = NaiveDate::from_ymd_opt(2027, 1, 1).unwrap();
        let errors =
            validate_charge_end(valid_from, NaiveDate::from_ymd_opt(2026, 12, 31).unwrap())
                .unwrap_err();
        assert!(errors
            .iter()
            .any(|e| e.field == "validTo" && e.code == "before_valid_from"));
    }

    // -----------------------------------------------------------------
    // validate_planned_edit
    // -----------------------------------------------------------------

    #[test]
    fn planned_edit_rejects_a_valid_from_yesterday() {
        let today = NaiveDate::from_ymd_opt(2027, 1, 15).unwrap();
        let errors = validate_planned_edit(today.pred_opt().unwrap(), today).unwrap_err();
        assert!(errors
            .iter()
            .any(|e| e.field == "validFrom" && e.code == "already_effective"));
    }

    #[test]
    fn planned_edit_rejects_a_valid_from_of_today_itself() {
        let today = NaiveDate::from_ymd_opt(2027, 1, 15).unwrap();
        let errors = validate_planned_edit(today, today).unwrap_err();
        assert!(errors
            .iter()
            .any(|e| e.field == "validFrom" && e.code == "already_effective"));
    }

    #[test]
    fn planned_edit_accepts_a_valid_from_tomorrow() {
        let today = NaiveDate::from_ymd_opt(2027, 1, 15).unwrap();
        assert!(validate_planned_edit(today.succ_opt().unwrap(), today).is_ok());
    }

    // -----------------------------------------------------------------
    // validate_charge_currency_matches_contract
    // -----------------------------------------------------------------

    #[test]
    fn currency_matching_the_contract_is_accepted() {
        assert!(validate_charge_currency_matches_contract("CZK", "CZK").is_ok());
    }

    #[test]
    fn currency_not_matching_the_contract_is_rejected() {
        let errors = validate_charge_currency_matches_contract("CZK", "EUR").unwrap_err();
        assert!(errors
            .iter()
            .any(|e| e.field == "currencyCode" && e.code == "must_match_contract_currency"));
    }

    // -----------------------------------------------------------------
    // validate_new_charge_starts_on_or_after_contract
    // -----------------------------------------------------------------

    #[test]
    fn a_valid_from_on_or_after_the_contracts_start_is_accepted() {
        let starts_on = NaiveDate::from_ymd_opt(2027, 1, 1).unwrap();
        assert!(validate_new_charge_starts_on_or_after_contract(starts_on, starts_on).is_ok());
        assert!(validate_new_charge_starts_on_or_after_contract(
            starts_on,
            NaiveDate::from_ymd_opt(2027, 6, 1).unwrap()
        )
        .is_ok());
    }

    #[test]
    fn a_valid_from_before_the_contracts_start_is_rejected() {
        let starts_on = NaiveDate::from_ymd_opt(2027, 1, 1).unwrap();
        let errors = validate_new_charge_starts_on_or_after_contract(
            starts_on,
            NaiveDate::from_ymd_opt(2026, 12, 31).unwrap(),
        )
        .unwrap_err();
        assert!(errors
            .iter()
            .any(|e| e.field == "validFrom" && e.code == "before_contract_start"));
    }

    // -----------------------------------------------------------------
    // is_period_start / validate_valid_from_is_period_start /
    // validate_valid_to_is_period_end
    // -----------------------------------------------------------------

    #[test]
    fn a_day_one_anchor_treats_the_first_of_every_month_as_a_period_start() {
        let starts_on = NaiveDate::from_ymd_opt(2027, 1, 1).unwrap();
        assert!(is_period_start(
            starts_on,
            NaiveDate::from_ymd_opt(2027, 1, 1).unwrap()
        ));
        assert!(is_period_start(
            starts_on,
            NaiveDate::from_ymd_opt(2027, 7, 1).unwrap()
        ));
        assert!(!is_period_start(
            starts_on,
            NaiveDate::from_ymd_opt(2027, 7, 2).unwrap()
        ));
    }

    #[test]
    fn a_day_31_anchor_clamps_to_the_last_day_of_a_shorter_month() {
        let starts_on = NaiveDate::from_ymd_opt(2027, 1, 31).unwrap();
        // February 2027 (not a leap year) has 28 days.
        assert!(is_period_start(
            starts_on,
            NaiveDate::from_ymd_opt(2027, 2, 28).unwrap()
        ));
        assert!(!is_period_start(
            starts_on,
            NaiveDate::from_ymd_opt(2027, 2, 27).unwrap()
        ));
        // March has 31 days again, back to the anchor day itself.
        assert!(is_period_start(
            starts_on,
            NaiveDate::from_ymd_opt(2027, 3, 31).unwrap()
        ));
        // A leap February (2028) has 29 days.
        assert!(is_period_start(
            starts_on,
            NaiveDate::from_ymd_opt(2028, 2, 29).unwrap()
        ));
    }

    #[test]
    fn validate_valid_from_is_period_start_accepts_and_rejects() {
        let starts_on = NaiveDate::from_ymd_opt(2027, 8, 7).unwrap();
        assert!(validate_valid_from_is_period_start(
            starts_on,
            NaiveDate::from_ymd_opt(2027, 10, 7).unwrap()
        )
        .is_ok());

        let errors = validate_valid_from_is_period_start(
            starts_on,
            NaiveDate::from_ymd_opt(2027, 10, 8).unwrap(),
        )
        .unwrap_err();
        assert!(errors
            .iter()
            .any(|e| e.field == "validFrom" && e.code == "not_period_start"));
    }

    #[test]
    fn validate_valid_to_is_period_end_accepts_and_rejects() {
        let starts_on = NaiveDate::from_ymd_opt(2027, 8, 7).unwrap();
        // The day before the 7th of the next month is a period end.
        assert!(validate_valid_to_is_period_end(
            starts_on,
            NaiveDate::from_ymd_opt(2027, 10, 6).unwrap()
        )
        .is_ok());

        let errors = validate_valid_to_is_period_end(
            starts_on,
            NaiveDate::from_ymd_opt(2027, 10, 7).unwrap(),
        )
        .unwrap_err();
        assert!(errors
            .iter()
            .any(|e| e.field == "validTo" && e.code == "not_period_end"));
    }

    #[test]
    fn every_period_start_minus_one_day_is_a_period_end_and_vice_versa() {
        let starts_on = NaiveDate::from_ymd_opt(2027, 1, 31).unwrap();
        let period_start = NaiveDate::from_ymd_opt(2027, 2, 28).unwrap();
        let period_end = period_start.pred_opt().unwrap();
        assert!(validate_valid_to_is_period_end(starts_on, period_end).is_ok());
        assert!(validate_valid_from_is_period_start(starts_on, period_start).is_ok());
    }
}
