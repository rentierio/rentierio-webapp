//! Payment schedule status derivation — pulled forward from the roadmap's
//! Phase 3, PR 3.3/3.5 by explicit landlord request: rather than typing in
//! every payment by hand, the app already computes what a contract owes
//! each calendar month via [`crate::monthly_obligation`]; this module adds
//! the last missing piece, deriving whether that month's *aggregate*
//! expected total has actually been confirmed as received, and whether
//! it's overdue if not.
//!
//! Mirrors [`crate::rental_contract::derive_temporal_state`]'s shape: a
//! pure function computed fresh on every read from a few stored facts
//! (the expected total, what's been confirmed so far, the due date, and
//! "today") — never a stored status kept in sync by a background job.

use chrono::NaiveDate;

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ScheduleStatus {
    /// Confirmed payments covering this period already meet or exceed the
    /// expected total.
    Paid,
    /// Not yet fully confirmed, and the due date has already passed.
    Overdue,
    /// Not yet fully confirmed, but the due date hasn't passed yet.
    Upcoming,
}

/// Derives a payment-schedule period's status from its expected total,
/// what's already been confirmed against it (`paid_amount_minor`, the net
/// signed sum of every `payment_allocations` row for this period —
/// already zero for a fully-reversed confirmation, since a reversal's
/// allocation rows carry the exact opposite amounts of the receipt they
/// reverse), its due date, and today. `paid_amount_minor` reaching or
/// exceeding `expected_amount_minor` always means [`ScheduleStatus::Paid`],
/// regardless of the due date — paying early doesn't make a period
/// "upcoming" forever.
pub fn derive_schedule_status(
    expected_amount_minor: i64,
    paid_amount_minor: i64,
    due_on: NaiveDate,
    today: NaiveDate,
) -> ScheduleStatus {
    if paid_amount_minor >= expected_amount_minor {
        ScheduleStatus::Paid
    } else if today > due_on {
        ScheduleStatus::Overdue
    } else {
        ScheduleStatus::Upcoming
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn date(year: i32, month: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(year, month, day).unwrap()
    }

    #[test]
    fn fully_paid_is_paid_regardless_of_due_date() {
        let due_on = date(2027, 3, 15);
        assert_eq!(
            derive_schedule_status(1_450_000, 1_450_000, due_on, date(2027, 3, 1)),
            ScheduleStatus::Paid
        );
        // Even overpaid, and even though the due date already passed.
        assert_eq!(
            derive_schedule_status(1_450_000, 1_500_000, due_on, date(2027, 4, 1)),
            ScheduleStatus::Paid
        );
    }

    #[test]
    fn unpaid_before_due_date_is_upcoming() {
        let due_on = date(2027, 3, 15);
        assert_eq!(
            derive_schedule_status(1_450_000, 0, due_on, date(2027, 3, 14)),
            ScheduleStatus::Upcoming
        );
        assert_eq!(
            derive_schedule_status(1_450_000, 0, due_on, due_on),
            ScheduleStatus::Upcoming
        );
    }

    #[test]
    fn unpaid_after_due_date_is_overdue() {
        let due_on = date(2027, 3, 15);
        assert_eq!(
            derive_schedule_status(1_450_000, 0, due_on, date(2027, 3, 16)),
            ScheduleStatus::Overdue
        );
    }

    #[test]
    fn partially_paid_after_due_date_is_still_overdue() {
        let due_on = date(2027, 3, 15);
        assert_eq!(
            derive_schedule_status(1_450_000, 500_000, due_on, date(2027, 3, 16)),
            ScheduleStatus::Overdue
        );
    }
}
