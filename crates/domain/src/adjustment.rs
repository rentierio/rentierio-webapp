//! One-off contract adjustment domain types and validation — Phase 2, PR
//! 2.5 (see `.agents/roadmap.md`). An adjustment is a manual, one-time
//! debit (tenant owes more) or credit (tenant owes less) against a
//! contract's expected totals, outside the recurring-charge/obligation
//! machinery — e.g. a one-off late fee, or a goodwill credit for an
//! inconvenience. Unlike the security-deposit ledger
//! ([`crate::deposit`]), an adjustment has no reversal or correction kind:
//! once *effective* it is never mutated ("immutable history" per the
//! roadmap), and a mistake against an already-effective one is corrected
//! by adding a new, opposite adjustment with a reason explaining the
//! correction — the same append-only shape, just without a dedicated
//! reversal action, since nothing here asked for one.
//!
//! **Narrow exception**: a not-yet-effective adjustment (`effective_on` is
//! still in the future) can be edited in place or removed outright — see
//! [`validate_planned_edit`] — mirroring the identical planned-edit
//! exception `domain::recurring_charge` carries for a not-yet-started
//! charge version. Unlike a charge version, an adjustment has no
//! supersession chain or "open version" concept to preserve, so the
//! exception is unconditional: any field may be corrected, or the row
//! removed entirely, right up until the moment it takes effect. Once
//! `effective_on` is today or in the past, it is permanent history again.

use chrono::NaiveDate;

use crate::rental_contract::{MAX_AMOUNT_MINOR, SUPPORTED_CURRENCY_CODES};
use crate::validation::{push_required, FieldError};

pub const REASON_MAX_LEN: usize = 2000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AdjustmentKind {
    Debit,
    Credit,
}

impl AdjustmentKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Debit => "debit",
            Self::Credit => "credit",
        }
    }

    /// `amount_minor` (always stored as a positive magnitude — see the
    /// `adjustments` migration's column comment) as a signed contribution
    /// to a running total: a debit increases what's owed, a credit
    /// decreases it. This is the canonical home for that arithmetic rule —
    /// `db::account_summary::adjustments_net_minor` (Phase 3, PR 3.5) is
    /// its one caller, summing every already-effective adjustment into a
    /// contract's account summary. (An earlier, client-side "expected
    /// totals" feature, `frontend/src/lib/obligationTotals.ts`, used to
    /// mirror this rule in TypeScript; that file no longer exists — see
    /// `.agents/roadmap.md`'s PR 2.5 entry — and PR 3.5's server-side
    /// computation replaced it rather than reviving it.) Kept in `domain`
    /// rather than alongside `deposit`'s analogous sign handling (which
    /// lives in the `db` crate only because a reversal's sign requires a
    /// database round-trip to look up its target) since this rule needs
    /// no I/O at all.
    pub fn signed_amount_minor(self, amount_minor: i64) -> i64 {
        match self {
            Self::Debit => amount_minor,
            Self::Credit => -amount_minor,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("unsupported adjustment kind")]
pub struct AdjustmentKindParseError;

impl std::str::FromStr for AdjustmentKind {
    type Err = AdjustmentKindParseError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "debit" => Ok(Self::Debit),
            "credit" => Ok(Self::Credit),
            _ => Err(AdjustmentKindParseError),
        }
    }
}

/// What a caller supplies to create an adjustment, except identity
/// (`contract_id`, resolved by the `db` crate from the URL). Carries its
/// own `currency_code` on the wire, like `domain::recurring_charge`'s
/// create form — the frontend always fills it in with the contract's own
/// currency rather than asking (there is no other valid choice, per
/// [`validate_adjustment_currency_matches_contract`]), but the field
/// still exists so the backend validates it explicitly instead of
/// silently trusting an omitted value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewAdjustment {
    pub kind: AdjustmentKind,
    pub amount_minor: i64,
    pub currency_code: String,
    pub effective_on: NaiveDate,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValidatedAdjustment {
    pub kind: AdjustmentKind,
    pub amount_minor: i64,
    pub currency_code: String,
    pub effective_on: NaiveDate,
    pub reason: String,
}

/// Validates a new adjustment's own terms — amount, currency shape, and
/// reason. Whether `currency_code` actually matches the parent contract,
/// and whether `effective_on` is within the contract's own bounds, both
/// depend on the contract row, so those are separate functions the `db`
/// crate calls against the row locked inside its own transaction (see
/// [`validate_adjustment_currency_matches_contract`]/
/// [`validate_effective_on_not_before_contract_start`]), the same split
/// `domain::recurring_charge` uses.
pub fn validate_new_adjustment(
    input: NewAdjustment,
) -> Result<ValidatedAdjustment, Vec<FieldError>> {
    let mut errors = Vec::new();

    if input.amount_minor <= 0 || input.amount_minor > MAX_AMOUNT_MINOR {
        errors.push(FieldError::new(
            "amountMinor",
            "out_of_range",
            format!("amountMinor must be between 1 and {MAX_AMOUNT_MINOR}."),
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

    let reason = push_required(&mut errors, "reason", &input.reason, REASON_MAX_LEN);

    if !errors.is_empty() {
        return Err(errors);
    }

    Ok(ValidatedAdjustment {
        kind: input.kind,
        amount_minor: input.amount_minor,
        currency_code: currency_code.expect("validated above: errors is empty"),
        effective_on: input.effective_on,
        reason: reason.expect("validated above: errors is empty"),
    })
}

/// An adjustment's currency must match its contract's — the same rule
/// `domain::recurring_charge::validate_charge_currency_matches_contract`
/// applies, restated here rather than shared across modules for a
/// two-field check that would otherwise couple two independent domain
/// concepts.
pub fn validate_adjustment_currency_matches_contract(
    contract_currency_code: &str,
    adjustment_currency_code: &str,
) -> Result<(), Vec<FieldError>> {
    if adjustment_currency_code == contract_currency_code {
        Ok(())
    } else {
        Err(vec![FieldError::new(
            "currencyCode",
            "must_match_contract_currency",
            format!("currencyCode must match the contract's currency ({contract_currency_code})."),
        )])
    }
}

/// An adjustment cannot take effect before the tenancy it belongs to has
/// begun — the same reasoning
/// `domain::recurring_charge::validate_new_charge_starts_on_or_after_contract`
/// applies to a charge's `validFrom`. Deliberately does not bound the
/// upper end (the contract's `endsOn`/`terminatedOn`): a late fee or
/// goodwill credit for the tenancy's final days is still meaningful to
/// record shortly after it ends, and there is no monthly-obligation-style
/// consumer yet that needs a stricter answer.
pub fn validate_effective_on_not_before_contract_start(
    contract_starts_on: NaiveDate,
    effective_on: NaiveDate,
) -> Result<(), Vec<FieldError>> {
    if effective_on < contract_starts_on {
        Err(vec![FieldError::new(
            "effectiveOn",
            "before_contract_start",
            "effectiveOn must not be before the contract's startsOn.",
        )])
    } else {
        Ok(())
    }
}

/// A planned-edit or planned-delete action (see
/// `db::adjustments::edit_planned`/`delete_planned`) was requested against
/// an adjustment whose `effective_on` — its own, or the submitted new one
/// on an edit — is today or earlier. Once an adjustment has taken effect
/// it is permanent, forever; this is the race where it became effective
/// between the client loading the edit dialog and submitting it, the same
/// check `domain::recurring_charge::validate_planned_edit` runs for a
/// charge version's `valid_from`.
pub fn validate_planned_edit(
    effective_on: NaiveDate,
    today: NaiveDate,
) -> Result<(), Vec<FieldError>> {
    if effective_on <= today {
        Err(vec![FieldError::new(
            "effectiveOn",
            "already_effective",
            "This adjustment has already taken effect and can no longer be edited or removed \
             directly.",
        )])
    } else {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input(kind: AdjustmentKind, amount_minor: i64, reason: &str) -> NewAdjustment {
        NewAdjustment {
            kind,
            amount_minor,
            currency_code: "CZK".to_string(),
            effective_on: NaiveDate::from_ymd_opt(2027, 3, 15).unwrap(),
            reason: reason.to_string(),
        }
    }

    #[test]
    fn round_trips_kind_through_str() {
        assert_eq!(AdjustmentKind::Debit.as_str(), "debit");
        assert_eq!(AdjustmentKind::Credit.as_str(), "credit");
        assert_eq!("debit".parse(), Ok(AdjustmentKind::Debit));
        assert_eq!("credit".parse(), Ok(AdjustmentKind::Credit));
        assert!("unknown".parse::<AdjustmentKind>().is_err());
    }

    #[test]
    fn a_debit_adds_and_a_credit_subtracts() {
        assert_eq!(AdjustmentKind::Debit.signed_amount_minor(5_000), 5_000);
        assert_eq!(AdjustmentKind::Credit.signed_amount_minor(5_000), -5_000);
    }

    #[test]
    fn accepts_a_valid_debit_and_credit() {
        assert!(
            validate_new_adjustment(input(AdjustmentKind::Debit, 5_000, "Late payment fee"))
                .is_ok()
        );
        assert!(validate_new_adjustment(input(
            AdjustmentKind::Credit,
            2_000,
            "Goodwill credit for noise disturbance"
        ))
        .is_ok());
    }

    #[test]
    fn rejects_a_non_positive_amount() {
        let errors =
            validate_new_adjustment(input(AdjustmentKind::Debit, 0, "Reason")).unwrap_err();
        assert!(errors.iter().any(|e| e.field == "amountMinor"));
        let errors =
            validate_new_adjustment(input(AdjustmentKind::Debit, -1, "Reason")).unwrap_err();
        assert!(errors.iter().any(|e| e.field == "amountMinor"));
    }

    #[test]
    fn rejects_an_amount_over_the_maximum() {
        let errors =
            validate_new_adjustment(input(AdjustmentKind::Debit, MAX_AMOUNT_MINOR + 1, "Reason"))
                .unwrap_err();
        assert!(errors.iter().any(|e| e.field == "amountMinor"));
    }

    #[test]
    fn accepts_an_amount_exactly_at_the_maximum() {
        assert!(
            validate_new_adjustment(input(AdjustmentKind::Debit, MAX_AMOUNT_MINOR, "Reason"))
                .is_ok()
        );
    }

    #[test]
    fn accepts_a_reason_at_the_maximum_length_and_rejects_one_over_it() {
        // Multi-byte Czech characters pin `chars().count()` (character
        // count) against `REASON_MAX_LEN`, matching the database's own
        // `char_length()` bound rather than a byte-length count that would
        // reject a shorter, valid Czech reason.
        let at_max: String = "ě".repeat(REASON_MAX_LEN);
        assert_eq!(at_max.chars().count(), REASON_MAX_LEN);
        assert!(validate_new_adjustment(input(AdjustmentKind::Debit, 1_000, &at_max)).is_ok());

        let over_max: String = "ě".repeat(REASON_MAX_LEN + 1);
        let errors =
            validate_new_adjustment(input(AdjustmentKind::Debit, 1_000, &over_max)).unwrap_err();
        assert!(errors
            .iter()
            .any(|e| e.field == "reason" && e.code == "too_long"));
    }

    #[test]
    fn rejects_an_unsupported_currency() {
        let mut value = input(AdjustmentKind::Debit, 1_000, "Reason");
        value.currency_code = "GBP".to_string();
        let errors = validate_new_adjustment(value).unwrap_err();
        assert!(errors
            .iter()
            .any(|e| e.field == "currencyCode" && e.code == "invalid_choice"));
    }

    #[test]
    fn normalizes_currency_case() {
        let mut value = input(AdjustmentKind::Debit, 1_000, "Reason");
        value.currency_code = "czk".to_string();
        assert_eq!(validate_new_adjustment(value).unwrap().currency_code, "CZK");
    }

    #[test]
    fn requires_a_reason() {
        let errors = validate_new_adjustment(input(AdjustmentKind::Debit, 1_000, "")).unwrap_err();
        assert!(errors
            .iter()
            .any(|e| e.field == "reason" && e.code == "required"));
        let errors =
            validate_new_adjustment(input(AdjustmentKind::Debit, 1_000, "   ")).unwrap_err();
        assert!(errors
            .iter()
            .any(|e| e.field == "reason" && e.code == "required"));
    }

    #[test]
    fn trims_the_reason() {
        let value =
            validate_new_adjustment(input(AdjustmentKind::Debit, 1_000, "  Late fee  ")).unwrap();
        assert_eq!(value.reason, "Late fee");
    }

    #[test]
    fn currency_must_match_the_contract() {
        assert!(validate_adjustment_currency_matches_contract("CZK", "CZK").is_ok());
        let errors = validate_adjustment_currency_matches_contract("CZK", "EUR").unwrap_err();
        assert!(errors
            .iter()
            .any(|e| e.field == "currencyCode" && e.code == "must_match_contract_currency"));
    }

    #[test]
    fn effective_on_cannot_be_before_contract_start() {
        let starts_on = NaiveDate::from_ymd_opt(2027, 1, 1).unwrap();
        assert!(validate_effective_on_not_before_contract_start(starts_on, starts_on).is_ok());
        assert!(validate_effective_on_not_before_contract_start(
            starts_on,
            NaiveDate::from_ymd_opt(2027, 6, 1).unwrap()
        )
        .is_ok());
        let errors = validate_effective_on_not_before_contract_start(
            starts_on,
            NaiveDate::from_ymd_opt(2026, 12, 31).unwrap(),
        )
        .unwrap_err();
        assert!(errors
            .iter()
            .any(|e| e.field == "effectiveOn" && e.code == "before_contract_start"));
    }

    #[test]
    fn planned_edit_is_allowed_only_while_still_in_the_future() {
        let today = NaiveDate::from_ymd_opt(2027, 3, 15).unwrap();
        assert!(
            validate_planned_edit(NaiveDate::from_ymd_opt(2027, 3, 16).unwrap(), today).is_ok()
        );
        let errors = validate_planned_edit(today, today).unwrap_err();
        assert!(errors
            .iter()
            .any(|e| e.field == "effectiveOn" && e.code == "already_effective"));
        let errors = validate_planned_edit(NaiveDate::from_ymd_opt(2027, 3, 14).unwrap(), today)
            .unwrap_err();
        assert!(errors
            .iter()
            .any(|e| e.field == "effectiveOn" && e.code == "already_effective"));
    }
}
