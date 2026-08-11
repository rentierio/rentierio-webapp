//! Payment allocation: the oldest-due-first algorithm that spreads a
//! single ad-hoc receipt's amount across a contract's outstanding
//! calendar-month periods — Phase 3, PR 3.3 (see `.agents/roadmap.md`).
//!
//! Pulled forward from a later PR (3.5), `db::payment_schedule` already
//! aggregates each period's expected total and confirms it via
//! `db::payments::confirm_scheduled`, which always targets exactly one
//! period the landlord picked and pays exactly its remainder — it never
//! needs this algorithm, since it can't overpay the period it targets.
//! This module exists for the other entry point, an ad-hoc payment
//! (`db::payments::create`), where the landlord just records "the tenant
//! paid X" without saying which period it's for: the amount is spread
//! across whatever periods already have generated obligations, oldest due
//! date first, partially covering a period if the amount runs out
//! mid-period. Any amount left over once every already-generated period
//! is fully covered is deliberately left unallocated — there's no further
//! period to put it toward yet (payment-schedule generation is itself
//! bounded to "this month"/"next month", see `crate::payment_schedule`),
//! not a design choice this module makes on its own.

use chrono::NaiveDate;

/// One period's expected total and what's already been allocated to it
/// from other payments, in `due_on` order — the caller
/// (`db::payment_allocations`) is responsible for sorting periods oldest
/// first before calling [`allocate_oldest_due_first`]; this function
/// trusts the given order rather than re-deriving it, since only the `db`
/// crate knows how to query it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PeriodBalance {
    pub period_start: NaiveDate,
    pub expected_amount_minor: i64,
    pub already_allocated_amount_minor: i64,
}

/// One portion of a payment's amount allocated to a single period.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Allocation {
    pub period_start: NaiveDate,
    pub amount_minor: i64,
}

/// Spreads `amount_minor` (must be positive — an ad-hoc receipt, never a
/// reversal) across `periods` (already ordered oldest-due-first), filling
/// each period's outstanding balance
/// (`expected_amount_minor - already_allocated_amount_minor`) before
/// moving to the next. A period that's already fully covered (outstanding
/// `<= 0`) is skipped entirely — it never receives a zero-amount
/// allocation row. Stops as soon as the amount is exhausted; whatever's
/// left over (`amount_minor` minus the sum of the returned allocations'
/// own amounts) is the caller's "unallocated overpayment" — this function
/// has no separate return value for it, since it's always derivable from
/// its own result.
pub fn allocate_oldest_due_first(amount_minor: i64, periods: &[PeriodBalance]) -> Vec<Allocation> {
    let mut remaining = amount_minor;
    let mut allocations = Vec::new();

    for period in periods {
        if remaining <= 0 {
            break;
        }
        let outstanding = period.expected_amount_minor - period.already_allocated_amount_minor;
        if outstanding <= 0 {
            continue;
        }
        let take = remaining.min(outstanding);
        allocations.push(Allocation {
            period_start: period.period_start,
            amount_minor: take,
        });
        remaining -= take;
    }

    allocations
}

#[cfg(test)]
mod tests {
    use super::*;

    fn date(year: i32, month: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(year, month, day).unwrap()
    }

    fn balance(period_start: NaiveDate, expected: i64, already: i64) -> PeriodBalance {
        PeriodBalance {
            period_start,
            expected_amount_minor: expected,
            already_allocated_amount_minor: already,
        }
    }

    #[test]
    fn a_payment_exactly_covering_one_period_allocates_only_to_it() {
        let periods = [balance(date(2027, 3, 1), 1_000, 0)];
        let allocations = allocate_oldest_due_first(1_000, &periods);
        assert_eq!(
            allocations,
            vec![Allocation {
                period_start: date(2027, 3, 1),
                amount_minor: 1_000
            }]
        );
    }

    #[test]
    fn a_partial_payment_only_covers_part_of_the_oldest_period() {
        let periods = [
            balance(date(2027, 3, 1), 1_000, 0),
            balance(date(2027, 4, 1), 1_000, 0),
        ];
        let allocations = allocate_oldest_due_first(400, &periods);
        assert_eq!(
            allocations,
            vec![Allocation {
                period_start: date(2027, 3, 1),
                amount_minor: 400
            }]
        );
    }

    #[test]
    fn an_overpayment_spills_into_the_next_period() {
        let periods = [
            balance(date(2027, 3, 1), 1_000, 0),
            balance(date(2027, 4, 1), 1_000, 0),
        ];
        let allocations = allocate_oldest_due_first(1_500, &periods);
        assert_eq!(
            allocations,
            vec![
                Allocation {
                    period_start: date(2027, 3, 1),
                    amount_minor: 1_000
                },
                Allocation {
                    period_start: date(2027, 4, 1),
                    amount_minor: 500
                },
            ]
        );
    }

    #[test]
    fn a_large_overpayment_spills_across_three_periods_and_leaves_a_remainder() {
        let periods = [
            balance(date(2027, 3, 1), 1_000, 0),
            balance(date(2027, 4, 1), 1_000, 0),
            balance(date(2027, 5, 1), 1_000, 0),
        ];
        let allocations = allocate_oldest_due_first(2_800, &periods);
        assert_eq!(
            allocations,
            vec![
                Allocation {
                    period_start: date(2027, 3, 1),
                    amount_minor: 1_000
                },
                Allocation {
                    period_start: date(2027, 4, 1),
                    amount_minor: 1_000
                },
                Allocation {
                    period_start: date(2027, 5, 1),
                    amount_minor: 800
                },
            ]
        );
        let allocated_total: i64 = allocations.iter().map(|a| a.amount_minor).sum();
        assert_eq!(allocated_total, 2_800);
    }

    #[test]
    fn a_period_already_fully_covered_is_skipped_entirely() {
        let periods = [
            balance(date(2027, 3, 1), 1_000, 1_000),
            balance(date(2027, 4, 1), 1_000, 0),
        ];
        let allocations = allocate_oldest_due_first(1_000, &periods);
        assert_eq!(
            allocations,
            vec![Allocation {
                period_start: date(2027, 4, 1),
                amount_minor: 1_000
            }]
        );
    }

    #[test]
    fn a_period_partially_covered_only_receives_its_outstanding_balance() {
        let periods = [balance(date(2027, 3, 1), 1_000, 600)];
        let allocations = allocate_oldest_due_first(1_000, &periods);
        assert_eq!(
            allocations,
            vec![Allocation {
                period_start: date(2027, 3, 1),
                amount_minor: 400
            }]
        );
    }

    #[test]
    fn an_amount_exceeding_every_periods_outstanding_balance_leaves_a_remainder_unallocated() {
        let periods = [balance(date(2027, 3, 1), 1_000, 0)];
        let allocations = allocate_oldest_due_first(1_500, &periods);
        assert_eq!(
            allocations,
            vec![Allocation {
                period_start: date(2027, 3, 1),
                amount_minor: 1_000
            }]
        );
        let allocated_total: i64 = allocations.iter().map(|a| a.amount_minor).sum();
        assert_eq!(1_500 - allocated_total, 500);
    }

    #[test]
    fn no_periods_at_all_leaves_everything_unallocated() {
        assert_eq!(allocate_oldest_due_first(1_000, &[]), vec![]);
    }

    #[test]
    fn a_non_positive_amount_allocates_nothing() {
        let periods = [balance(date(2027, 3, 1), 1_000, 0)];
        assert_eq!(allocate_oldest_due_first(0, &periods), vec![]);
        assert_eq!(allocate_oldest_due_first(-100, &periods), vec![]);
    }
}
