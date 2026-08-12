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

use chrono::{Datelike, NaiveDate};

use crate::rental_contract::MAX_AMOUNT_MINOR;
use crate::validation::{push_required, FieldError};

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

pub const REALLOCATION_REASON_MAX_LEN: usize = 2000;

/// What a caller supplies to manually reallocate an existing receipt's
/// amount — a full replacement of its current distribution across periods,
/// not an incremental add/remove (see `db::payments::reallocate`'s doc
/// comment for why this stays scoped to one payment's own money rather
/// than moving amounts between different payments). `reason` is required,
/// the same "an audit trail nobody has to explain isn't one" rule
/// `domain::adjustment`'s reason already follows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewReallocation {
    pub reason: String,
    pub allocations: Vec<Allocation>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValidatedReallocation {
    pub reason: String,
    pub allocations: Vec<Allocation>,
}

/// Validates a proposed reallocation's own shape — reason, and each
/// entry's amount/period-start/no-duplicates — entirely from the request
/// body, with no database dependency. Two further checks depend on data
/// only the database has and stay out of this function, the same split
/// `domain::payment::validate_payment_currency_matches_contract` already
/// uses for a payment's own currency check: whether the total fits within
/// the payment's own `amountMinor`
/// ([`validate_reallocation_total_within_payment_amount`]) and whether
/// each named period is one the contract actually has generated
/// obligations for (checked by `db::payments::reallocate` itself, against
/// the same `outstanding_periods_for_contract` rows
/// [`allocate_oldest_due_first`] reads).
pub fn validate_new_reallocation(
    input: NewReallocation,
) -> Result<ValidatedReallocation, Vec<FieldError>> {
    let mut errors = Vec::new();

    let reason = push_required(
        &mut errors,
        "reason",
        &input.reason,
        REALLOCATION_REASON_MAX_LEN,
    );

    let mut seen_periods = std::collections::HashSet::new();
    for (index, entry) in input.allocations.iter().enumerate() {
        let field = format!("allocations[{index}]");
        if entry.amount_minor <= 0 || entry.amount_minor > MAX_AMOUNT_MINOR {
            errors.push(FieldError::new(
                format!("{field}.amountMinor"),
                "out_of_range",
                format!("amountMinor must be between 1 and {MAX_AMOUNT_MINOR}."),
            ));
        }
        if entry.period_start.day() != 1 {
            errors.push(FieldError::new(
                format!("{field}.periodStart"),
                "not_period_start",
                "periodStart must be the first day of a calendar month.",
            ));
        }
        if !seen_periods.insert(entry.period_start) {
            errors.push(FieldError::new(
                format!("{field}.periodStart"),
                "duplicate_period",
                "Each period can only appear once in a reallocation.",
            ));
        }
    }

    if !errors.is_empty() {
        return Err(errors);
    }

    Ok(ValidatedReallocation {
        reason: reason.expect("validated above: errors is empty"),
        allocations: input.allocations,
    })
}

/// A reallocation's total cannot exceed the payment's own `amountMinor` —
/// it can only redistribute money the payment actually brought in, never
/// invent more. Depends on the payment row's own amount, so `db::payments
/// ::reallocate` calls this itself against the row it has locked, rather
/// than the route handler calling it ahead of time from unlocked data.
///
/// Sums in `i128` rather than `i64`: every individual entry is already
/// bounded to `MAX_AMOUNT_MINOR` by [`validate_new_reallocation`], which
/// makes an `i64` overflow practically unreachable through a real request,
/// but summing in a wider type costs nothing and turns "practically" into
/// "structurally" — the same reasoning that bounds every other money field
/// in this domain applies doubly to a sum of several of them.
pub fn validate_reallocation_total_within_payment_amount(
    allocations: &[Allocation],
    payment_amount_minor: i64,
) -> Result<(), Vec<FieldError>> {
    let total_minor: i128 = allocations
        .iter()
        .map(|entry| i128::from(entry.amount_minor))
        .sum();
    if total_minor > i128::from(payment_amount_minor) {
        Err(vec![FieldError::new(
            "allocations",
            "exceeds_payment_amount",
            format!(
                "The allocations' total ({total_minor}) cannot exceed the payment's own amount ({payment_amount_minor})."
            ),
        )])
    } else {
        Ok(())
    }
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

    fn reallocation(reason: &str, allocations: Vec<Allocation>) -> NewReallocation {
        NewReallocation {
            reason: reason.to_string(),
            allocations,
        }
    }

    #[test]
    fn accepts_a_valid_reallocation() {
        let input = reallocation(
            "Tenant said this was for June, not March",
            vec![Allocation {
                period_start: date(2027, 6, 1),
                amount_minor: 1_000,
            }],
        );
        let validated = validate_new_reallocation(input).unwrap();
        assert_eq!(validated.reason, "Tenant said this was for June, not March");
        assert_eq!(validated.allocations.len(), 1);
    }

    #[test]
    fn accepts_an_empty_allocation_list_to_fully_unallocate() {
        let input = reallocation("Payment was misattributed entirely", vec![]);
        assert!(validate_new_reallocation(input).is_ok());
    }

    #[test]
    fn rejects_a_blank_reason() {
        let input = reallocation(
            "   ",
            vec![Allocation {
                period_start: date(2027, 3, 1),
                amount_minor: 500,
            }],
        );
        let errors = validate_new_reallocation(input).unwrap_err();
        assert!(errors
            .iter()
            .any(|e| e.field == "reason" && e.code == "required"));
    }

    #[test]
    fn rejects_a_non_positive_entry_amount() {
        let input = reallocation(
            "Fixing a typo",
            vec![Allocation {
                period_start: date(2027, 3, 1),
                amount_minor: 0,
            }],
        );
        let errors = validate_new_reallocation(input).unwrap_err();
        assert!(errors
            .iter()
            .any(|e| e.field == "allocations[0].amountMinor" && e.code == "out_of_range"));
    }

    #[test]
    fn rejects_a_negative_entry_amount() {
        let input = reallocation(
            "Fixing a typo",
            vec![Allocation {
                period_start: date(2027, 3, 1),
                amount_minor: -500,
            }],
        );
        let errors = validate_new_reallocation(input).unwrap_err();
        assert!(errors
            .iter()
            .any(|e| e.field == "allocations[0].amountMinor" && e.code == "out_of_range"));
    }

    #[test]
    fn rejects_an_entry_amount_over_the_maximum() {
        let input = reallocation(
            "Fixing a typo",
            vec![Allocation {
                period_start: date(2027, 3, 1),
                amount_minor: MAX_AMOUNT_MINOR + 1,
            }],
        );
        let errors = validate_new_reallocation(input).unwrap_err();
        assert!(errors
            .iter()
            .any(|e| e.field == "allocations[0].amountMinor" && e.code == "out_of_range"));
    }

    #[test]
    fn accepts_an_entry_amount_exactly_at_the_maximum() {
        let input = reallocation(
            "Large correction",
            vec![Allocation {
                period_start: date(2027, 3, 1),
                amount_minor: MAX_AMOUNT_MINOR,
            }],
        );
        assert!(validate_new_reallocation(input).is_ok());
    }

    #[test]
    fn a_reason_of_only_unicode_whitespace_is_rejected_as_blank() {
        let input = reallocation(
            "\u{a0}\u{2003}",
            vec![Allocation {
                period_start: date(2027, 3, 1),
                amount_minor: 500,
            }],
        );
        let errors = validate_new_reallocation(input).unwrap_err();
        assert!(errors
            .iter()
            .any(|e| e.field == "reason" && e.code == "required"));
    }

    #[test]
    fn accepts_a_reason_at_exactly_the_maximum_length_and_rejects_one_character_over() {
        let at_max = reallocation(
            &"a".repeat(REALLOCATION_REASON_MAX_LEN),
            vec![Allocation {
                period_start: date(2027, 3, 1),
                amount_minor: 500,
            }],
        );
        assert!(validate_new_reallocation(at_max).is_ok());

        let over_max = reallocation(
            &"a".repeat(REALLOCATION_REASON_MAX_LEN + 1),
            vec![Allocation {
                period_start: date(2027, 3, 1),
                amount_minor: 500,
            }],
        );
        let errors = validate_new_reallocation(over_max).unwrap_err();
        assert!(errors
            .iter()
            .any(|e| e.field == "reason" && e.code == "too_long"));
    }

    #[test]
    fn rejects_a_period_appearing_three_times() {
        let input = reallocation(
            "Fixing a typo",
            vec![
                Allocation {
                    period_start: date(2027, 3, 1),
                    amount_minor: 100,
                },
                Allocation {
                    period_start: date(2027, 3, 1),
                    amount_minor: 200,
                },
                Allocation {
                    period_start: date(2027, 3, 1),
                    amount_minor: 300,
                },
            ],
        );
        let errors = validate_new_reallocation(input).unwrap_err();
        let duplicate_errors: Vec<_> = errors
            .iter()
            .filter(|e| {
                e.field == "allocations[1].periodStart" || e.field == "allocations[2].periodStart"
            })
            .filter(|e| e.code == "duplicate_period")
            .collect();
        assert_eq!(duplicate_errors.len(), 2);
    }

    #[test]
    fn rejects_a_period_start_that_is_not_the_first_of_a_month() {
        let input = reallocation(
            "Fixing a typo",
            vec![Allocation {
                period_start: date(2027, 3, 15),
                amount_minor: 500,
            }],
        );
        let errors = validate_new_reallocation(input).unwrap_err();
        assert!(errors
            .iter()
            .any(|e| e.field == "allocations[0].periodStart" && e.code == "not_period_start"));
    }

    #[test]
    fn rejects_a_duplicate_period_across_entries() {
        let input = reallocation(
            "Fixing a typo",
            vec![
                Allocation {
                    period_start: date(2027, 3, 1),
                    amount_minor: 500,
                },
                Allocation {
                    period_start: date(2027, 3, 1),
                    amount_minor: 200,
                },
            ],
        );
        let errors = validate_new_reallocation(input).unwrap_err();
        assert!(errors
            .iter()
            .any(|e| e.field == "allocations[1].periodStart" && e.code == "duplicate_period"));
    }

    #[test]
    fn total_within_payment_amount_rejects_a_total_exceeding_the_payments_own_amount() {
        let allocations = vec![Allocation {
            period_start: date(2027, 3, 1),
            amount_minor: 1_500,
        }];
        let errors =
            validate_reallocation_total_within_payment_amount(&allocations, 1_000).unwrap_err();
        assert!(errors
            .iter()
            .any(|e| e.field == "allocations" && e.code == "exceeds_payment_amount"));
    }

    #[test]
    fn total_within_payment_amount_accepts_a_total_exactly_equal_to_the_payments_own_amount() {
        let allocations = vec![
            Allocation {
                period_start: date(2027, 3, 1),
                amount_minor: 500,
            },
            Allocation {
                period_start: date(2027, 4, 1),
                amount_minor: 500,
            },
        ];
        assert!(validate_reallocation_total_within_payment_amount(&allocations, 1_000).is_ok());
    }

    /// Regression test for the exact reproduction a review found: two
    /// entries each at the domain's own maximum would overflow a plain
    /// `i64` sum. Each entry alone is valid (at `MAX_AMOUNT_MINOR`, the
    /// per-entry bound `validate_new_reallocation` enforces), so this
    /// function must still reject the combined total cleanly rather than
    /// panicking or silently wrapping.
    #[test]
    fn total_within_payment_amount_never_overflows_even_at_the_maximum_entry_bound() {
        let allocations = vec![
            Allocation {
                period_start: date(2027, 3, 1),
                amount_minor: MAX_AMOUNT_MINOR,
            },
            Allocation {
                period_start: date(2027, 4, 1),
                amount_minor: MAX_AMOUNT_MINOR,
            },
        ];
        let errors =
            validate_reallocation_total_within_payment_amount(&allocations, 1_000).unwrap_err();
        assert!(errors
            .iter()
            .any(|e| e.field == "allocations" && e.code == "exceeds_payment_amount"));
    }
}
