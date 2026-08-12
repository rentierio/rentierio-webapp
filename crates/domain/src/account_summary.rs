//! Contract-level account summary — Phase 3, PR 3.5 ("Arrears and account
//! balance"; see `.agents/roadmap.md`). Computes, purely from data the
//! caller has already gathered, what a contract's tenant should have paid
//! by a selected date (`expected`), what they actually have paid
//! (`paid`), and three narrower breakdowns of the gap between them:
//! `overdue` (a recurring-obligation period whose due date has already
//! passed without being fully covered), `prepaid` (money already applied
//! to a period that isn't due yet), and `unallocated` (money received
//! that isn't tied to any period at all).
//!
//! This is a superset read over the exact same rows
//! `domain::payment_schedule`/`db::payment_schedule::list_for_contract`
//! already expose for "today" — that module's own doc comment explicitly
//! anticipated this use ("a future caller wanting a full historical view
//! (an arrears report, out of scope for now) can read every period
//! without a schema change"). The one thing this module needs that
//! `payment_schedule` doesn't: a truly historical "as of" snapshot must
//! not count a payment that hadn't happened yet as of the selected date,
//! so `db::account_summary` filters `payment_allocations` by their own
//! payment's `received_on`, not just by period — `payment_schedule` never
//! needed this because it only ever reports "right now".

use chrono::NaiveDate;

use crate::payment_schedule::{derive_schedule_status, ScheduleStatus};

/// One calendar-month period in a contract's account ledger, as of a
/// selected date. `paid_amount_minor` here is already computed by the
/// caller (`db::account_summary::build`) as the net amount from payments
/// *received on or before* `as_of` — never the full "right now" total
/// `domain::payment_schedule` reports, which would let a payment recorded
/// after the selected date leak into a historical snapshot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PeriodLedgerEntry {
    pub period_start: NaiveDate,
    pub due_on: NaiveDate,
    pub expected_amount_minor: i64,
    pub paid_amount_minor: i64,
}

impl PeriodLedgerEntry {
    /// The same status `domain::payment_schedule` derives for "today",
    /// generalized to any `as_of` date — a display-only classification
    /// for the period ledger's own status badge. [`compute_account_summary`]
    /// does **not** use this for its own overdue/prepaid bucketing: a
    /// period that's fully prepaid ahead of its due date is `Paid` here
    /// (matching [`derive_schedule_status`]'s own "paid regardless of due
    /// date" rule), but the account summary still needs to count that
    /// same period's money as `prepaid`, not as part of `expected` — see
    /// [`compute_account_summary`]'s own doc comment.
    pub fn status(&self, as_of: NaiveDate) -> ScheduleStatus {
        derive_schedule_status(
            self.expected_amount_minor,
            self.paid_amount_minor,
            self.due_on,
            as_of,
        )
    }

    fn is_due(&self, as_of: NaiveDate) -> bool {
        self.due_on <= as_of
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AccountSummary {
    pub as_of: NaiveDate,
    pub expected_amount_minor: i64,
    pub paid_amount_minor: i64,
    pub overdue_amount_minor: i64,
    pub prepaid_amount_minor: i64,
    pub unallocated_amount_minor: i64,
}

/// Computes the account-wide summary from a contract's period ledger
/// (every period it has ever had `monthly_obligations` rows for —
/// deliberately unfiltered/unbounded, unlike `db::payment_allocations::
/// relevant_periods_for_reallocation`'s UI-facing bound: an arrears report
/// is exactly the "full historical view" that query's own doc comment
/// carves out as a legitimate different consumer), the net signed total
/// of every adjustment already effective by `as_of` (a debit adds, a
/// credit subtracts — `domain::adjustment::AdjustmentKind::
/// signed_amount_minor` is the canonical source for that sign rule, and
/// `db::account_summary` applies it filtered to `effective_on <= as_of`),
/// and the net total of every payment received on or before `as_of`
/// (reversals already subtract, being stored as negative amounts).
///
/// `expected`/`overdue` only ever look at a period whose due date has
/// already passed (`due_on <= as_of`) — a period not yet due isn't
/// "expected" yet, however much has already been prepaid toward it (that
/// prepayment is `prepaid`, tracked separately, precisely so a period
/// that's fully prepaid ahead of schedule doesn't quietly inflate
/// `expected` for a date it was never actually due by). Adjustments have
/// no due date of their own — once effective they are immediately owed —
/// so they fold directly into `expected` without ever contributing to
/// `overdue`, which stays a purely period-based figure.
///
/// `unallocated` is `paid_amount_minor` minus the sum of every period's
/// own `paid_amount_minor` (due or not) — the portion of money received
/// that isn't tied to any period at all, exactly the same figure
/// `PaymentsSection.tsx` already shows per payment (`amountMinor -
/// sum(allocations)`), just summed across the whole contract.
pub fn compute_account_summary(
    periods: &[PeriodLedgerEntry],
    adjustments_net_minor: i64,
    paid_net_minor: i64,
    as_of: NaiveDate,
) -> AccountSummary {
    let mut due_expected_minor: i64 = 0;
    let mut overdue_minor: i64 = 0;
    let mut prepaid_minor: i64 = 0;
    let mut periods_paid_minor: i64 = 0;

    for period in periods {
        periods_paid_minor += period.paid_amount_minor;
        if period.is_due(as_of) {
            due_expected_minor += period.expected_amount_minor;
            overdue_minor += (period.expected_amount_minor - period.paid_amount_minor).max(0);
        } else {
            prepaid_minor += period.paid_amount_minor;
        }
    }

    AccountSummary {
        as_of,
        expected_amount_minor: due_expected_minor + adjustments_net_minor,
        paid_amount_minor: paid_net_minor,
        overdue_amount_minor: overdue_minor,
        prepaid_amount_minor: prepaid_minor,
        unallocated_amount_minor: paid_net_minor - periods_paid_minor,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Datelike;

    fn date(year: i32, month: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(year, month, day).unwrap()
    }

    fn period(
        due_on: NaiveDate,
        expected_amount_minor: i64,
        paid_amount_minor: i64,
    ) -> PeriodLedgerEntry {
        PeriodLedgerEntry {
            period_start: due_on.with_day(1).unwrap(),
            due_on,
            expected_amount_minor,
            paid_amount_minor,
        }
    }

    #[test]
    fn an_empty_ledger_with_no_activity_is_all_zero() {
        let summary = compute_account_summary(&[], 0, 0, date(2027, 3, 15));
        assert_eq!(summary.expected_amount_minor, 0);
        assert_eq!(summary.paid_amount_minor, 0);
        assert_eq!(summary.overdue_amount_minor, 0);
        assert_eq!(summary.prepaid_amount_minor, 0);
        assert_eq!(summary.unallocated_amount_minor, 0);
    }

    #[test]
    fn a_due_and_fully_paid_period_owes_nothing() {
        let periods = [period(date(2027, 3, 15), 1_450_000, 1_450_000)];
        let summary = compute_account_summary(&periods, 0, 1_450_000, date(2027, 3, 20));
        assert_eq!(summary.expected_amount_minor, 1_450_000);
        assert_eq!(summary.paid_amount_minor, 1_450_000);
        assert_eq!(summary.overdue_amount_minor, 0);
        assert_eq!(summary.prepaid_amount_minor, 0);
        assert_eq!(summary.unallocated_amount_minor, 0);
    }

    #[test]
    fn a_due_and_unpaid_period_is_fully_overdue() {
        let periods = [period(date(2027, 3, 15), 1_450_000, 0)];
        let summary = compute_account_summary(&periods, 0, 0, date(2027, 3, 20));
        assert_eq!(summary.expected_amount_minor, 1_450_000);
        assert_eq!(summary.overdue_amount_minor, 1_450_000);
        assert_eq!(summary.prepaid_amount_minor, 0);
    }

    #[test]
    fn a_partially_paid_due_period_is_partially_overdue() {
        let periods = [period(date(2027, 3, 15), 1_450_000, 500_000)];
        let summary = compute_account_summary(&periods, 0, 500_000, date(2027, 3, 20));
        assert_eq!(summary.expected_amount_minor, 1_450_000);
        assert_eq!(summary.overdue_amount_minor, 950_000);
        assert_eq!(summary.unallocated_amount_minor, 0);
    }

    #[test]
    fn a_not_yet_due_period_never_contributes_to_expected_or_overdue() {
        let periods = [period(date(2027, 4, 15), 1_450_000, 0)];
        let summary = compute_account_summary(&periods, 0, 0, date(2027, 3, 20));
        assert_eq!(summary.expected_amount_minor, 0);
        assert_eq!(summary.overdue_amount_minor, 0);
        assert_eq!(summary.prepaid_amount_minor, 0);
    }

    #[test]
    fn money_already_applied_to_a_not_yet_due_period_is_prepaid_not_overdue() {
        let periods = [period(date(2027, 4, 15), 1_450_000, 1_450_000)];
        let summary = compute_account_summary(&periods, 0, 1_450_000, date(2027, 3, 20));
        assert_eq!(summary.expected_amount_minor, 0);
        assert_eq!(summary.overdue_amount_minor, 0);
        assert_eq!(summary.prepaid_amount_minor, 1_450_000);
        assert_eq!(summary.unallocated_amount_minor, 0);
    }

    /// The exact case `PeriodLedgerEntry::status`'s own doc comment warns
    /// about: a future period paid in full reports `ScheduleStatus::Paid`
    /// (paid >= expected wins regardless of the due date), but the account
    /// summary must still bucket that money as `prepaid`, not silently
    /// drop it or count it toward `expected`.
    #[test]
    fn future_period_paid_in_full_is_paid_status_but_prepaid_bucket() {
        let entry = period(date(2027, 4, 15), 1_450_000, 1_450_000);
        assert_eq!(entry.status(date(2027, 3, 20)), ScheduleStatus::Paid);
        let summary = compute_account_summary(&[entry], 0, 1_450_000, date(2027, 3, 20));
        assert_eq!(summary.prepaid_amount_minor, 1_450_000);
        assert_eq!(summary.expected_amount_minor, 0);
    }

    #[test]
    fn a_debit_adjustment_adds_to_expected_without_affecting_overdue() {
        let periods = [period(date(2027, 3, 15), 1_450_000, 1_450_000)];
        // A late fee (debit) already effective by `as_of`.
        let summary = compute_account_summary(&periods, 5_000, 1_450_000, date(2027, 3, 20));
        assert_eq!(summary.expected_amount_minor, 1_455_000);
        assert_eq!(summary.overdue_amount_minor, 0);
    }

    #[test]
    fn a_credit_adjustment_subtracts_from_expected() {
        let periods = [period(date(2027, 3, 15), 1_450_000, 1_450_000)];
        // A goodwill credit (already negated by the caller, matching
        // `AdjustmentKind::signed_amount_minor`'s sign convention).
        let summary = compute_account_summary(&periods, -5_000, 1_450_000, date(2027, 3, 20));
        assert_eq!(summary.expected_amount_minor, 1_445_000);
    }

    #[test]
    fn unallocated_is_paid_money_not_tied_to_any_period() {
        // 1,000,000 received, only 500,000 allocated to the one known
        // period; the rest is sitting unassigned.
        let periods = [period(date(2027, 4, 15), 500_000, 500_000)];
        let summary = compute_account_summary(&periods, 0, 1_000_000, date(2027, 3, 20));
        assert_eq!(summary.unallocated_amount_minor, 500_000);
    }

    /// A manual reallocation (PR 3.4) can deliberately push money onto a
    /// not-yet-due period while an older, already-due one remains unpaid
    /// — unlike the automatic oldest-due-first algorithm, `reallocate`
    /// places no cap on a single period's own share. The summary must
    /// report both facts side by side rather than letting one net out
    /// the other.
    #[test]
    fn a_manual_reallocation_can_leave_one_period_overdue_while_another_is_prepaid() {
        let periods = [
            period(date(2027, 3, 15), 1_450_000, 0),
            period(date(2027, 4, 15), 1_450_000, 1_450_000),
        ];
        let summary = compute_account_summary(&periods, 0, 1_450_000, date(2027, 3, 20));
        assert_eq!(summary.overdue_amount_minor, 1_450_000);
        assert_eq!(summary.prepaid_amount_minor, 1_450_000);
        assert_eq!(summary.unallocated_amount_minor, 0);
    }

    #[test]
    fn multiple_due_periods_and_adjustments_combine_into_one_balance() {
        let periods = [
            period(date(2027, 1, 15), 1_450_000, 1_450_000),
            period(date(2027, 2, 15), 1_450_000, 0),
            period(date(2027, 3, 15), 1_450_000, 0),
        ];
        // A 5,000 late fee and a 2,000 goodwill credit, both effective.
        let summary =
            compute_account_summary(&periods, 5_000 - 2_000, 1_450_000, date(2027, 3, 20));
        assert_eq!(summary.expected_amount_minor, 3 * 1_450_000 + 3_000);
        assert_eq!(summary.overdue_amount_minor, 2 * 1_450_000);
        assert_eq!(summary.paid_amount_minor, 1_450_000);
        assert_eq!(summary.unallocated_amount_minor, 0);
    }
}
