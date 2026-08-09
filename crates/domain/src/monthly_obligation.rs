//! Monthly obligation calculation — Phase 2, PR 2.4 (see `.agents/roadmap.md`).
//!
//! A monthly obligation is a materialized, billable row: "for this
//! contract, for calendar month M, charge definition C, the tenant owes
//! `amount_minor` due on `due_on`". It is derived entirely from a
//! contract's own bounds and its [`crate::recurring_charge`] versions —
//! nothing here is user input, so there is no `NewXxx`/`ValidatedXxx` pair
//! like the other domain modules; [`generate_obligations_for_period`] is a
//! pure function that always succeeds (an out-of-range or otherwise
//! obligation-free period simply produces an empty list, never an error).
//! Only the period itself needs boundary validation — see
//! [`validate_period_start`].
//!
//! ## Design decisions this PR makes (previously deferred)
//!
//! - **A charge's period is bounded by the contract's own effective
//!   occupied interval when generating obligations**, even though
//!   `domain::recurring_charge::validate_new_charge_starts_on_or_after_contract`
//!   only ever bounds a charge's *lower* end (`validFrom`) against the
//!   contract's `startsOn` — its `validTo` is deliberately left free to
//!   extend past a contract's `endsOn`/`terminatedOn` (see that module's
//!   doc comment). This is exactly the "how a charge period interacts
//!   with the end of a tenancy" decision that comment deferred here: the
//!   contract's own effective window —
//!   `starts_on..=terminated_on` once terminated, `starts_on..=ends_on`
//!   otherwise (unbounded above when `ends_on` is `None`) — mirrors
//!   `rental_contracts_no_overlapping_occupancy`'s own `CASE WHEN status =
//!   'terminated' THEN terminated_on ELSE ends_on END` exactly, and every
//!   charge's overlap with a requested period is additionally clamped to
//!   it. A `cancelled` contract occupies nothing, ever (see
//!   `rental_contracts::cancel`'s doc comment) — the `db` crate rejects
//!   generation for one outright rather than ever calling into this
//!   module for it, so this module has no `cancelled` branch to get
//!   wrong.
//! - **Partial first/last month behavior is proration by calendar days**,
//!   relative to the *full* month's day count, not the clipped window's —
//!   "10 of March's 31 days occupied" bills 10/31 of the full monthly
//!   amount, the standard convention, computed by [`prorate`] entirely in
//!   integer minor units (never a float) with round-half-up on ties. A
//!   charge version that covers the requested month in full (its overlap
//!   with the contract's window spans the whole month) is billed at its
//!   exact `amount_minor`, never a 31/31 "proration" that could drift a
//!   minor unit from rounding.
//! - **due-day behavior for short months is calendar clamping**: a
//!   `due_day` of 29-31 resolves to the month's actual last day in a
//!   shorter month (`clamp_due_day`) — feels like "rent is due on the last
//!   day of February" rather than rolling into the next month or skipping
//!   the charge entirely, and needs no special case for a due day that
//!   already fits.
//! - **The contractual-rent fallback
//!   (`domain::recurring_charge`'s module doc comment; `CLAUDE.md`'s
//!   "Recurring charges" section) is evaluated per gap, not per month.**
//!   A month with a `rent`-category charge covering only part of it (the
//!   charge started or ended mid-month, or two versions leave a gap
//!   between them) still owes the contract's own `monthly_rent_amount_minor`
//!   for the *uncovered* days specifically — never the whole month just
//!   because *a* rent charge existed somewhere in it, and never omitted
//!   just because *some* rent charge did too. [`rent_coverage_gaps`]
//!   computes exactly those uncovered day-ranges within the contract's own
//!   window.

use chrono::{Datelike, NaiveDate};
use uuid::Uuid;

use crate::validation::FieldError;

/// A charge category's own free-text label, and the contract's own rent
/// as agreed at signing, both matter for what to call and how to price a
/// fallback rent row — mirrored here to the exact string this codebase
/// already uses everywhere else. There is no `ChargeCategory::from_str`
/// dependency here: this module only ever needs to recognize "rent" by
/// value, not parse or round-trip every category.
const RENT_CATEGORY: &str = "rent";

/// The bounds and base-rent terms of a rental contract this module needs
/// to compute obligations for — a narrow view onto
/// `domain::rental_contract`'s own types, not a duplicate of them. The
/// caller (the `db` crate) is expected to have already rejected a
/// `cancelled` contract before ever constructing one of these; nothing
/// here re-checks that.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContractObligationContext {
    pub contract_id: Uuid,
    pub starts_on: NaiveDate,
    /// The contract's *effective* end for occupancy purposes — already
    /// resolved by the caller to `terminated_on` for a terminated
    /// contract or `ends_on` for a confirmed one (`None` meaning
    /// unbounded), exactly mirroring
    /// `rental_contracts_no_overlapping_occupancy`'s own `CASE`
    /// expression. Passing the wrong one of `terminated_on`/`ends_on` in
    /// is a caller bug this module has no way to detect.
    pub effective_end: Option<NaiveDate>,
    pub monthly_rent_amount_minor: i64,
    pub currency_code: String,
    pub payment_due_day: i32,
}

/// A single recurring charge version, as already persisted — the fields
/// [`generate_obligations_for_period`] needs to price and attribute an
/// obligation row to it. Corresponds 1:1 to a `db::recurring_charges
/// ::RecurringCharge` row (or, in a wider slice, exactly the rows
/// `domain::recurring_charge::ValidatedRecurringChargeVersion` already
/// validated on the way in) — this module never re-validates any of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChargeVersionForObligation {
    pub id: Uuid,
    pub category: String,
    pub custom_label: Option<String>,
    pub amount_minor: i64,
    pub currency_code: String,
    pub valid_from: NaiveDate,
    pub valid_to: Option<NaiveDate>,
    pub due_day: i32,
    pub participates_in_settlement: bool,
}

/// One materialized obligation row, ready for the `db` crate to persist.
/// `recurring_charge_id` is `None` exactly for a contractual-rent-fallback
/// row (no explicit `rent` charge covered these particular days) — every
/// other field is still fully populated in that case, sourced from the
/// contract's own terms instead of a charge version.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GeneratedObligation {
    pub recurring_charge_id: Option<Uuid>,
    pub category: String,
    pub custom_label: Option<String>,
    pub amount_minor: i64,
    pub currency_code: String,
    pub period_start: NaiveDate,
    pub due_on: NaiveDate,
    pub participates_in_settlement: bool,
    /// Whether this row reflects a partial-month proration (the covered
    /// days are a strict subset of the calendar month) rather than the
    /// charge's/contract's exact full-month amount.
    pub is_prorated: bool,
}

/// A generous but finite band around any realistic business date this
/// application will ever see — far wider than any real contract's dates,
/// but bounded, unlike `chrono`'s own range (`NaiveDate::MIN`/`MAX` span
/// roughly ±262,000 years). Without this bound, a `period` near
/// `NaiveDate::MAX` reaches [`end_of_month`]'s `.expect()` (adding a
/// month would overflow the representable range) — a real, HTTP-reachable
/// panic, not just a theoretical one, since the only other check here is
/// "is this the first of a month".
const MIN_PERIOD_YEAR: i32 = 1900;
const MAX_PERIOD_YEAR: i32 = 2200;

/// Validates that `period_start` is actually the first day of a calendar
/// month within [`MIN_PERIOD_YEAR`]/[`MAX_PERIOD_YEAR`] — the only shape
/// [`generate_obligations_for_period`] accepts, so this is checked once
/// at the API boundary rather than defensively inside the (otherwise
/// infallible) calculation itself.
pub fn validate_period_start(period_start: NaiveDate) -> Result<(), Vec<FieldError>> {
    if period_start.day() != 1 {
        return Err(vec![FieldError::new(
            "period",
            "not_first_of_month",
            "period must be the first day of a calendar month.",
        )]);
    }
    if !(MIN_PERIOD_YEAR..=MAX_PERIOD_YEAR).contains(&period_start.year()) {
        return Err(vec![FieldError::new(
            "period",
            "out_of_range",
            "period is outside the supported date range.",
        )]);
    }
    Ok(())
}

/// The last day of the calendar month `date` falls in. `pub(crate)` so
/// `recurring_charge`'s billing-period alignment check can reuse the exact
/// same short-month clamping this module already established for `due_day`,
/// rather than duplicating it.
pub(crate) fn end_of_month(date: NaiveDate) -> NaiveDate {
    let (next_year, next_month) = if date.month() == 12 {
        (date.year() + 1, 1)
    } else {
        (date.year(), date.month() + 1)
    };
    NaiveDate::from_ymd_opt(next_year, next_month, 1)
        .expect("adding one month to a valid date stays in range")
        .pred_opt()
        .expect("the first of any month has a predecessor")
}

/// The number of days in the calendar month `period_start` (which must be
/// the first of that month — see [`validate_period_start`]) falls in.
/// `pub(crate)` for the same reason as [`end_of_month`].
pub(crate) fn days_in_month(period_start: NaiveDate) -> i64 {
    (end_of_month(period_start) - period_start).num_days() + 1
}

/// `due_day` (1-31) resolved to an actual date within the month
/// `period_start` falls in, clamped to that month's real last day when
/// `due_day` exceeds it — the "due-day behavior for short months" the
/// `recurring_charges` migration explicitly deferred to this module. A
/// `due_day` of 31 in April therefore resolves to April 30th, not May 1st
/// or a skipped charge. `due_day` is always already validated to
/// `1..=31` before it reaches here (`recurring_charges.due_day`/
/// `rental_contracts.payment_due_day`'s own CHECK constraints) — clamped
/// to `1` on the low end anyway, since `ContractObligationContext`/
/// `ChargeVersionForObligation` are public with public fields and a
/// day of `0` would otherwise ask for a date that doesn't exist.
fn clamp_due_day(due_day: i32, period_start: NaiveDate) -> NaiveDate {
    let last_day = days_in_month(period_start) as u32;
    let day = due_day.clamp(1, last_day as i32) as u32;
    NaiveDate::from_ymd_opt(period_start.year(), period_start.month(), day)
        .expect("day is clamped within this month's own range")
}

/// Rounds `amount_minor * numerator_days / denominator_days` to the
/// nearest whole minor unit, ties rounding up — entirely in `i64`
/// arithmetic (never a float, per `CLAUDE.md`'s money rule). Equivalent
/// to `round(a / b)` via the standard `(2a + b) / (2b)` integer identity;
/// safe from overflow since `amount_minor` is bounded well under
/// `i64::MAX` (see `domain::rental_contract::MAX_AMOUNT_MINOR`) and
/// `numerator_days` is at most 31.
fn prorate(amount_minor: i64, numerator_days: i64, denominator_days: i64) -> i64 {
    (amount_minor * numerator_days * 2 + denominator_days) / (denominator_days * 2)
}

/// The inclusive overlap of two inclusive day ranges, or `None` if they
/// don't overlap at all. `end_a` of `None` means unbounded above; `end_b`
/// is always a concrete date at both call sites below (a period's own
/// end, always known), so it takes no such `Option` — two unbounded-above
/// ranges would always overlap, a case this function would otherwise have
/// no way to express a finite result for.
fn overlap(
    start_a: NaiveDate,
    end_a: Option<NaiveDate>,
    start_b: NaiveDate,
    end_b: NaiveDate,
) -> Option<(NaiveDate, NaiveDate)> {
    let start = start_a.max(start_b);
    let end = end_a.map_or(end_b, |a| a.min(end_b));
    if start > end {
        None
    } else {
        Some((start, end))
    }
}

/// The uncovered gaps within `window` once `covered` (assumed already
/// sorted by start and mutually non-overlapping — true of any one
/// contract's `rent`-category charge versions, enforced by
/// `recurring_charges_no_overlapping_effective_period`) is subtracted out.
/// This is what makes the contractual-rent fallback apply per gap rather
/// than per month: a `rent` charge covering only part of `window` still
/// leaves the rest of it here, to be billed at the contract's own rate.
fn rent_coverage_gaps(
    window: (NaiveDate, NaiveDate),
    covered: &[(NaiveDate, NaiveDate)],
) -> Vec<(NaiveDate, NaiveDate)> {
    let (window_start, window_end) = window;
    let mut gaps = Vec::new();
    let mut cursor = window_start;

    for &(covered_start, covered_end) in covered {
        if cursor < covered_start {
            gaps.push((
                cursor,
                covered_start.pred_opt().expect("cursor < covered_start"),
            ));
        }
        if covered_end >= cursor {
            // `succ_opt` only returns `None` for `NaiveDate::MAX`, which no
            // date in this domain ever reaches (`covered_end` is always
            // bounded by a real calendar month's `window_end`).
            cursor = covered_end
                .succ_opt()
                .expect("covered_end is far below NaiveDate::MAX");
        }
        if cursor > window_end {
            return gaps;
        }
    }
    if cursor <= window_end {
        gaps.push((cursor, window_end));
    }
    gaps
}

/// Generates every monthly obligation row a contract owes for calendar
/// month `period_start` (which must be the first of that month —
/// [`validate_period_start`]), given all of its recurring charge versions
/// (every category, every historical and currently open one — exactly
/// what `db::recurring_charges::list_for_contract` returns; this function
/// itself filters down to the ones actually relevant to this period).
/// Always succeeds: a period entirely outside the contract's effective
/// occupied window (before `starts_on`, or after its effective end)
/// simply produces an empty list, the same as a period the contract
/// occupied but had literally no charges (not even an implicit rent
/// charge, since the fallback still applies) — no, that last case is
/// exactly what the contractual-rent fallback exists to prevent; see the
/// module doc comment.
pub fn generate_obligations_for_period(
    contract: &ContractObligationContext,
    charges: &[ChargeVersionForObligation],
    period_start: NaiveDate,
) -> Vec<GeneratedObligation> {
    let period_end = end_of_month(period_start);
    let total_days = days_in_month(period_start);

    let Some(window) = overlap(
        contract.starts_on,
        contract.effective_end,
        period_start,
        period_end,
    ) else {
        return Vec::new();
    };
    let (window_start, window_end) = window;

    let mut obligations = Vec::new();
    let mut rent_covered: Vec<(NaiveDate, NaiveDate)> = Vec::new();

    let mut sorted_charges = charges.iter().collect::<Vec<_>>();
    sorted_charges.sort_by_key(|charge| charge.valid_from);

    for charge in sorted_charges {
        let Some((overlap_start, overlap_end)) =
            overlap(charge.valid_from, charge.valid_to, window_start, window_end)
        else {
            continue;
        };

        if charge.category == RENT_CATEGORY {
            rent_covered.push((overlap_start, overlap_end));
        }

        let covered_days = (overlap_end - overlap_start).num_days() + 1;
        let is_prorated = covered_days != total_days;
        let amount_minor = if is_prorated {
            prorate(charge.amount_minor, covered_days, total_days)
        } else {
            charge.amount_minor
        };

        obligations.push(GeneratedObligation {
            recurring_charge_id: Some(charge.id),
            category: charge.category.clone(),
            custom_label: charge.custom_label.clone(),
            amount_minor,
            currency_code: charge.currency_code.clone(),
            period_start,
            due_on: clamp_due_day(charge.due_day, period_start),
            participates_in_settlement: charge.participates_in_settlement,
            is_prorated,
        });
    }

    for (gap_start, gap_end) in rent_coverage_gaps((window_start, window_end), &rent_covered) {
        let covered_days = (gap_end - gap_start).num_days() + 1;
        let is_prorated = covered_days != total_days;
        let amount_minor = if is_prorated {
            prorate(contract.monthly_rent_amount_minor, covered_days, total_days)
        } else {
            contract.monthly_rent_amount_minor
        };

        obligations.push(GeneratedObligation {
            recurring_charge_id: None,
            category: RENT_CATEGORY.to_string(),
            custom_label: None,
            amount_minor,
            currency_code: contract.currency_code.clone(),
            period_start,
            due_on: clamp_due_day(contract.payment_due_day, period_start),
            // The contract's own base rent is a fixed contractual term,
            // never a settled advance — matching the frontend's identical
            // treatment of this same fallback (RecurringChargesSection.tsx).
            participates_in_settlement: false,
            is_prorated,
        });
    }

    obligations
}

#[cfg(test)]
mod tests {
    use super::*;

    fn date(year: i32, month: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(year, month, day).unwrap()
    }

    fn contract(
        starts_on: NaiveDate,
        effective_end: Option<NaiveDate>,
    ) -> ContractObligationContext {
        ContractObligationContext {
            contract_id: Uuid::new_v4(),
            starts_on,
            effective_end,
            monthly_rent_amount_minor: 1_500_000,
            currency_code: "CZK".to_string(),
            payment_due_day: 15,
        }
    }

    fn rent_charge(
        valid_from: NaiveDate,
        valid_to: Option<NaiveDate>,
        amount_minor: i64,
    ) -> ChargeVersionForObligation {
        ChargeVersionForObligation {
            id: Uuid::new_v4(),
            category: "rent".to_string(),
            custom_label: None,
            amount_minor,
            currency_code: "CZK".to_string(),
            valid_from,
            valid_to,
            due_day: 15,
            participates_in_settlement: false,
        }
    }

    #[test]
    fn rejects_a_period_start_that_is_not_the_first_of_a_month() {
        let errors = validate_period_start(date(2027, 3, 2)).unwrap_err();
        assert!(errors.iter().any(|e| e.field == "period"));
        assert!(validate_period_start(date(2027, 3, 1)).is_ok());
    }

    #[test]
    fn end_of_month_handles_december_and_a_leap_february() {
        assert_eq!(end_of_month(date(2027, 12, 1)), date(2027, 12, 31));
        assert_eq!(end_of_month(date(2028, 2, 1)), date(2028, 2, 29)); // 2028 is a leap year
        assert_eq!(end_of_month(date(2027, 2, 1)), date(2027, 2, 28));
    }

    #[test]
    fn clamps_a_due_day_of_31_to_a_shorter_months_actual_last_day() {
        assert_eq!(clamp_due_day(31, date(2027, 4, 1)), date(2027, 4, 30));
        assert_eq!(clamp_due_day(31, date(2027, 2, 1)), date(2027, 2, 28));
        assert_eq!(clamp_due_day(31, date(2027, 1, 1)), date(2027, 1, 31));
        assert_eq!(clamp_due_day(15, date(2027, 2, 1)), date(2027, 2, 15));
    }

    #[test]
    fn prorate_rounds_half_up() {
        assert_eq!(prorate(100_000, 15, 30), 50_000);
        assert_eq!(prorate(100_000, 10, 31), 32_258);
        assert_eq!(prorate(100_000, 16, 31), 51_613);
        assert_eq!(prorate(100_000, 31, 31), 100_000);
    }

    #[test]
    fn a_full_month_rent_charge_is_billed_at_its_exact_amount_unprorated() {
        let c = contract(date(2027, 1, 1), None);
        let charges = [rent_charge(date(2027, 1, 1), None, 1_500_000)];

        let obligations = generate_obligations_for_period(&c, &charges, date(2027, 3, 1));
        assert_eq!(obligations.len(), 1);
        let o = &obligations[0];
        assert_eq!(o.amount_minor, 1_500_000);
        assert!(!o.is_prorated);
        assert_eq!(o.due_on, date(2027, 3, 15));
        assert_eq!(o.recurring_charge_id, Some(charges[0].id));
    }

    /// Partial first month: the contract (and its rent charge) starts
    /// mid-month, so only the remaining days of that month are owed.
    #[test]
    fn prorates_a_contracts_first_partial_month() {
        let starts_on = date(2027, 3, 20);
        let c = contract(starts_on, None);
        let charges = [rent_charge(starts_on, None, 1_500_000)];

        let obligations = generate_obligations_for_period(&c, &charges, date(2027, 3, 1));
        assert_eq!(obligations.len(), 1);
        let o = &obligations[0];
        // March has 31 days; the 20th through the 31st is 12 days.
        assert!(o.is_prorated);
        assert_eq!(o.amount_minor, prorate(1_500_000, 12, 31));
    }

    /// Partial last month: the contract terminates mid-month, even though
    /// its rent charge's own `valid_to` is left open — the contract's
    /// effective end must still bound the obligation.
    #[test]
    fn prorates_a_contracts_last_partial_month_on_termination() {
        let c = contract(date(2027, 1, 1), Some(date(2027, 6, 10)));
        let charges = [rent_charge(date(2027, 1, 1), None, 1_500_000)];

        let obligations = generate_obligations_for_period(&c, &charges, date(2027, 6, 1));
        assert_eq!(obligations.len(), 1);
        let o = &obligations[0];
        assert!(o.is_prorated);
        assert_eq!(o.amount_minor, prorate(1_500_000, 10, 30));
    }

    #[test]
    fn produces_nothing_for_a_period_entirely_before_the_contract_starts() {
        let c = contract(date(2027, 6, 1), None);
        let charges = [rent_charge(date(2027, 6, 1), None, 1_500_000)];
        assert!(generate_obligations_for_period(&c, &charges, date(2027, 3, 1)).is_empty());
    }

    #[test]
    fn produces_nothing_for_a_period_entirely_after_the_contract_ended() {
        let c = contract(date(2020, 1, 1), Some(date(2027, 1, 31)));
        let charges = [rent_charge(
            date(2020, 1, 1),
            Some(date(2027, 1, 31)),
            1_500_000,
        )];
        assert!(generate_obligations_for_period(&c, &charges, date(2027, 3, 1)).is_empty());
    }

    /// No `rent`-category charge exists at all: the contractual rent
    /// fallback covers the entire requested month.
    #[test]
    fn falls_back_to_the_contracts_own_rent_when_no_rent_charge_exists() {
        let c = contract(date(2027, 1, 1), None);
        let obligations = generate_obligations_for_period(&c, &[], date(2027, 3, 1));

        assert_eq!(obligations.len(), 1);
        let o = &obligations[0];
        assert_eq!(o.recurring_charge_id, None);
        assert_eq!(o.category, "rent");
        assert_eq!(o.amount_minor, 1_500_000);
        assert!(!o.is_prorated);
        assert!(!o.participates_in_settlement);
    }

    /// A gap between two rent charge versions (the first ended, the
    /// second hasn't started yet) still owes the contract's own rent for
    /// exactly the uncovered days — not the whole month, and not zero.
    #[test]
    fn falls_back_for_a_gap_between_two_rent_charge_versions() {
        let c = contract(date(2027, 1, 1), None);
        let charges = [
            rent_charge(date(2027, 1, 1), Some(date(2027, 3, 10)), 1_400_000),
            rent_charge(date(2027, 3, 21), None, 1_600_000),
        ];

        let mut obligations = generate_obligations_for_period(&c, &charges, date(2027, 3, 1));
        obligations.sort_by_key(|o| o.due_on.day()); // stable order for assertions below
        obligations.sort_by(|a, b| {
            a.recurring_charge_id
                .is_none()
                .cmp(&b.recurring_charge_id.is_none())
        });

        assert_eq!(
            obligations.len(),
            3,
            "two charge-based rows plus one gap fallback"
        );

        let fallback = obligations
            .iter()
            .find(|o| o.recurring_charge_id.is_none())
            .expect("a fallback row for the gap");
        // March 11 through March 20 inclusive is 10 days.
        assert_eq!(fallback.amount_minor, prorate(1_500_000, 10, 31));

        let first = obligations
            .iter()
            .find(|o| o.recurring_charge_id == Some(charges[0].id))
            .unwrap();
        assert_eq!(first.amount_minor, prorate(1_400_000, 10, 31)); // Mar 1-10

        let second = obligations
            .iter()
            .find(|o| o.recurring_charge_id == Some(charges[1].id))
            .unwrap();
        assert_eq!(second.amount_minor, prorate(1_600_000, 11, 31)); // Mar 21-31
    }

    /// A `rent` charge covering only the tail of the month (it started
    /// mid-month) still needs the fallback for the days before it.
    #[test]
    fn falls_back_before_a_rent_charges_own_valid_from() {
        let c = contract(date(2027, 1, 1), None);
        let charges = [rent_charge(date(2027, 3, 16), None, 1_600_000)];

        let obligations = generate_obligations_for_period(&c, &charges, date(2027, 3, 1));
        assert_eq!(obligations.len(), 2);

        let fallback = obligations
            .iter()
            .find(|o| o.recurring_charge_id.is_none())
            .unwrap();
        assert_eq!(fallback.amount_minor, prorate(1_500_000, 15, 31)); // Mar 1-15

        let charge_based = obligations
            .iter()
            .find(|o| o.recurring_charge_id.is_some())
            .unwrap();
        assert_eq!(charge_based.amount_minor, prorate(1_600_000, 16, 31)); // Mar 16-31
    }

    #[test]
    fn a_non_rent_category_never_gets_a_fallback_for_its_own_gap() {
        let c = contract(date(2027, 1, 1), None);
        let charges = [ChargeVersionForObligation {
            id: Uuid::new_v4(),
            category: "water".to_string(),
            custom_label: None,
            amount_minor: 65_000,
            currency_code: "CZK".to_string(),
            valid_from: date(2027, 3, 1),
            valid_to: Some(date(2027, 3, 10)),
            due_day: 15,
            participates_in_settlement: true,
        }];

        let obligations = generate_obligations_for_period(&c, &charges, date(2027, 3, 1));
        // Just the water charge's own 10 days — the rent fallback still
        // applies separately (no rent charge exists at all here), but
        // nothing fills in the water charge's own uncovered days 11-31.
        assert_eq!(obligations.len(), 2);
        let water = obligations.iter().find(|o| o.category == "water").unwrap();
        assert_eq!(water.amount_minor, prorate(65_000, 10, 31));
        assert!(water.participates_in_settlement);
    }

    #[test]
    fn a_custom_charges_label_and_currency_pass_through_unchanged() {
        let c = contract(date(2027, 1, 1), None);
        let charges = [ChargeVersionForObligation {
            id: Uuid::new_v4(),
            category: "custom".to_string(),
            custom_label: Some("Parking".to_string()),
            amount_minor: 5_000,
            currency_code: "CZK".to_string(),
            valid_from: date(2027, 1, 1),
            valid_to: None,
            due_day: 1,
            participates_in_settlement: false,
        }];

        let obligations = generate_obligations_for_period(&c, &charges, date(2027, 3, 1));
        let custom = obligations.iter().find(|o| o.category == "custom").unwrap();
        assert_eq!(custom.custom_label, Some("Parking".to_string()));
        assert_eq!(custom.due_on, date(2027, 3, 1));
    }

    #[test]
    fn multiple_independent_categories_each_produce_their_own_row() {
        let c = contract(date(2027, 1, 1), None);
        let charges = [
            rent_charge(date(2027, 1, 1), None, 1_500_000),
            ChargeVersionForObligation {
                id: Uuid::new_v4(),
                category: "water".to_string(),
                custom_label: None,
                amount_minor: 65_000,
                currency_code: "CZK".to_string(),
                valid_from: date(2027, 1, 1),
                valid_to: None,
                due_day: 15,
                participates_in_settlement: true,
            },
            ChargeVersionForObligation {
                id: Uuid::new_v4(),
                category: "internet".to_string(),
                custom_label: None,
                amount_minor: 50_000,
                currency_code: "CZK".to_string(),
                valid_from: date(2027, 1, 1),
                valid_to: None,
                due_day: 15,
                participates_in_settlement: false,
            },
        ];

        let obligations = generate_obligations_for_period(&c, &charges, date(2027, 3, 1));
        assert_eq!(obligations.len(), 3);
        let total: i64 = obligations.iter().map(|o| o.amount_minor).sum();
        assert_eq!(total, 1_500_000 + 65_000 + 50_000);
    }

    #[test]
    fn rejects_a_period_far_outside_the_supported_year_range() {
        let errors = validate_period_start(date(262_142, 12, 1)).unwrap_err();
        assert!(errors
            .iter()
            .any(|e| e.field == "period" && e.code == "out_of_range"));
        let errors = validate_period_start(date(1800, 1, 1)).unwrap_err();
        assert!(errors
            .iter()
            .any(|e| e.field == "period" && e.code == "out_of_range"));
        assert!(validate_period_start(date(MIN_PERIOD_YEAR, 1, 1)).is_ok());
        assert!(validate_period_start(date(MAX_PERIOD_YEAR, 12, 1)).is_ok());
    }

    #[test]
    fn clamp_due_day_floors_a_non_positive_day_to_the_first() {
        assert_eq!(clamp_due_day(0, date(2027, 4, 1)), date(2027, 4, 1));
        assert_eq!(clamp_due_day(-5, date(2027, 4, 1)), date(2027, 4, 1));
    }

    #[test]
    fn prorate_rounds_an_exact_tie_up() {
        // 15/30 is an exact half; ties round up per CLAUDE.md's rule.
        assert_eq!(prorate(100_001, 15, 30), 50_001);
        assert_eq!(prorate(1, 1, 2), 1);
    }

    /// Two separate gaps in the same month (a rent charge covers only the
    /// middle of it) must produce two independent fallback rows, not one
    /// merged row and not a dropped one — the exact reason
    /// `monthly_obligations` has no `(contract_id, period_start)`
    /// uniqueness constraint for fallback rows.
    #[test]
    fn falls_back_for_two_separate_gaps_in_the_same_month() {
        let c = contract(date(2027, 1, 1), None);
        let charges = [rent_charge(
            date(2027, 3, 11),
            Some(date(2027, 3, 21)),
            1_600_000,
        )];

        let obligations = generate_obligations_for_period(&c, &charges, date(2027, 3, 1));
        assert_eq!(
            obligations.len(),
            3,
            "one charge row plus two gap fallbacks"
        );

        let fallbacks: Vec<_> = obligations
            .iter()
            .filter(|o| o.recurring_charge_id.is_none())
            .collect();
        assert_eq!(fallbacks.len(), 2);
        // Mar 1-10 and Mar 22-31 are both 10 days.
        for fallback in &fallbacks {
            assert_eq!(fallback.amount_minor, prorate(1_500_000, 10, 31));
        }
    }

    #[test]
    fn rent_coverage_gaps_with_no_covered_ranges_returns_the_whole_window() {
        let window = (date(2027, 3, 1), date(2027, 3, 31));
        assert_eq!(rent_coverage_gaps(window, &[]), vec![window]);
    }

    #[test]
    fn rent_coverage_gaps_with_covered_exactly_matching_window_returns_nothing() {
        let window = (date(2027, 3, 1), date(2027, 3, 31));
        assert!(rent_coverage_gaps(window, &[window]).is_empty());
    }

    #[test]
    fn rent_coverage_gaps_stops_once_coverage_reaches_window_end() {
        let window = (date(2027, 3, 1), date(2027, 3, 31));
        // Covered through the very last day of the window: nothing left
        // to report, and the function's early-return branch is exercised.
        let covered = [(date(2027, 3, 1), date(2027, 3, 31))];
        assert!(rent_coverage_gaps(window, &covered).is_empty());
    }

    #[test]
    fn rent_coverage_gaps_reports_only_the_uncovered_tail_after_adjacent_coverage() {
        let window = (date(2027, 3, 1), date(2027, 3, 31));
        let covered = [(date(2027, 3, 1), date(2027, 3, 20))];
        assert_eq!(
            rent_coverage_gaps(window, &covered),
            vec![(date(2027, 3, 21), date(2027, 3, 31))]
        );
    }

    #[test]
    fn prorates_correctly_across_a_leap_and_a_common_february() {
        let c = contract(date(2028, 2, 15), None);
        let charges = [rent_charge(date(2028, 2, 15), None, 1_500_000)];
        let obligations = generate_obligations_for_period(&c, &charges, date(2028, 2, 1));
        // 2028 is a leap year: Feb 15-29 is 15 of 29 days.
        assert_eq!(obligations[0].amount_minor, prorate(1_500_000, 15, 29));

        let c = contract(date(2027, 2, 15), None);
        let charges = [rent_charge(date(2027, 2, 15), None, 1_500_000)];
        let obligations = generate_obligations_for_period(&c, &charges, date(2027, 2, 1));
        // 2027 is not a leap year: Feb 15-28 is 14 of 28 days.
        assert_eq!(obligations[0].amount_minor, prorate(1_500_000, 14, 28));
    }

    /// The fallback row's due date follows the *contract's* own
    /// `payment_due_day`, while a charge-based row follows that charge's
    /// own `due_day` — the two must never be conflated, even when they
    /// differ.
    #[test]
    fn fallback_and_charge_rows_use_their_own_distinct_due_day() {
        let mut c = contract(date(2027, 1, 1), None);
        c.payment_due_day = 10;
        let charges = [ChargeVersionForObligation {
            due_day: 20,
            ..rent_charge(date(2027, 3, 16), None, 1_600_000)
        }];

        let obligations = generate_obligations_for_period(&c, &charges, date(2027, 3, 1));
        let fallback = obligations
            .iter()
            .find(|o| o.recurring_charge_id.is_none())
            .unwrap();
        assert_eq!(fallback.due_on, date(2027, 3, 10));
        let charge_based = obligations
            .iter()
            .find(|o| o.recurring_charge_id.is_some())
            .unwrap();
        assert_eq!(charge_based.due_on, date(2027, 3, 20));
    }

    /// A rent charge's own `validTo` is deliberately left unbounded past
    /// a contract's end (see `domain::recurring_charge`'s module doc
    /// comment) — generation must still bound it to the contract's
    /// terminated window rather than billing a month the tenancy no
    /// longer covers.
    #[test]
    fn a_charge_left_open_past_termination_is_still_bounded_by_it() {
        let c = contract(date(2027, 1, 1), Some(date(2027, 6, 10)));
        let charges = [rent_charge(date(2027, 1, 1), None, 1_500_000)];

        let june = generate_obligations_for_period(&c, &charges, date(2027, 6, 1));
        assert_eq!(june.len(), 1);
        assert_eq!(june[0].amount_minor, prorate(1_500_000, 10, 30));

        let july = generate_obligations_for_period(&c, &charges, date(2027, 7, 1));
        assert!(
            july.is_empty(),
            "the tenancy ended before July even started"
        );
    }
}
