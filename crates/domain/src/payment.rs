//! Manual payment record domain types and validation — Phase 3, PR 3.1
//! (see `.agents/roadmap.md`). A payment is a single fact: money was
//! received against a rental contract, on a given date, by a given
//! method. It exists entirely outside the recurring-charge/monthly-
//! obligation/adjustment machinery — this module only records that the
//! money arrived. What it's *for* is a separate concern, `crate::
//! payment_allocation`'s oldest-due-first algorithm (Phase 3, PR 3.3).
//!
//! Mistakes are never edited or deleted (the same "append-only, correct
//! by adding a row" shape [`crate::deposit`] and [`crate::adjustment`]
//! both use): a wrongly-entered receipt is reversed by
//! [`validate_new_payment_reversal`], which produces a second row with
//! the exact opposite amount, linked back via `reverses_payment_id`.
//! Unlike the security-deposit ledger there is no running "held balance"
//! invariant to protect here (a payment is a plain fact, not money still
//! held pending return), so there is no increase/return/deduction/
//! correction kind — only a receipt and its optional reversal.

use chrono::NaiveDate;

use crate::rental_contract::{MAX_AMOUNT_MINOR, SUPPORTED_CURRENCY_CODES};
use crate::validation::{push_optional, push_required, FieldError};

pub const REFERENCE_MAX_LEN: usize = 200;
pub const NOTE_MAX_LEN: usize = 2000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PaymentMethod {
    BankTransfer,
    Cash,
    Card,
    Other,
}

impl PaymentMethod {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::BankTransfer => "bank_transfer",
            Self::Cash => "cash",
            Self::Card => "card",
            Self::Other => "other",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("unsupported payment method")]
pub struct PaymentMethodParseError;

impl std::str::FromStr for PaymentMethod {
    type Err = PaymentMethodParseError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "bank_transfer" => Ok(Self::BankTransfer),
            "cash" => Ok(Self::Cash),
            "card" => Ok(Self::Card),
            "other" => Ok(Self::Other),
            _ => Err(PaymentMethodParseError),
        }
    }
}

/// What a caller supplies to record a manual receipt, except identity
/// (`contract_id`, resolved by the `db` crate from the URL). Carries its
/// own `currency_code` on the wire, like `domain::adjustment`'s create
/// form — the frontend always fills it in with the contract's own
/// currency rather than asking (there is no other valid choice, per
/// [`validate_payment_currency_matches_contract`]), but the field still
/// exists so the backend validates it explicitly instead of silently
/// trusting an omitted value. `source` is deliberately absent: this input
/// shape only ever backs the manual-entry endpoint, so the `db` crate
/// hardcodes `'manual'` itself rather than trusting a client-supplied
/// value that today has exactly one legal answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewPayment {
    pub amount_minor: i64,
    pub currency_code: String,
    pub received_on: NaiveDate,
    pub method: PaymentMethod,
    pub reference: Option<String>,
    pub note: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValidatedPayment {
    pub amount_minor: i64,
    pub currency_code: String,
    pub received_on: NaiveDate,
    pub method: PaymentMethod,
    pub reference: Option<String>,
    pub note: Option<String>,
}

/// Validates a new manual payment's own terms — amount, currency shape,
/// received date, and the optional reference/note. Whether `currencyCode`
/// actually matches the parent contract depends on the contract row, so
/// that is a separate function the `db` crate calls against the row
/// locked inside its own transaction (see
/// [`validate_payment_currency_matches_contract`]), the same split
/// `domain::adjustment` uses.
pub fn validate_new_payment(
    input: NewPayment,
    today: NaiveDate,
) -> Result<ValidatedPayment, Vec<FieldError>> {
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

    if let Err(received_on_errors) = validate_received_on_not_in_future(input.received_on, today) {
        errors.extend(received_on_errors);
    }

    let reference = push_optional(
        &mut errors,
        "reference",
        input.reference.as_deref(),
        REFERENCE_MAX_LEN,
    )
    .unwrap_or(None);
    let note =
        push_optional(&mut errors, "note", input.note.as_deref(), NOTE_MAX_LEN).unwrap_or(None);

    if !errors.is_empty() {
        return Err(errors);
    }

    Ok(ValidatedPayment {
        amount_minor: input.amount_minor,
        currency_code: currency_code.expect("validated above: errors is empty"),
        received_on: input.received_on,
        method: input.method,
        reference,
        note,
    })
}

/// A payment records money already received — a received date in the
/// future would describe money that hasn't actually arrived yet. Shared
/// between [`validate_new_payment`] (a manual, ad-hoc receipt) and
/// `db::payments::confirm_scheduled` (confirming a generated payment-
/// schedule entry), since both ultimately record the same kind of fact.
pub fn validate_received_on_not_in_future(
    received_on: NaiveDate,
    today: NaiveDate,
) -> Result<(), Vec<FieldError>> {
    if received_on > today {
        Err(vec![FieldError::new(
            "receivedOn",
            "in_the_future",
            "receivedOn cannot be in the future.",
        )])
    } else {
        Ok(())
    }
}

/// A payment's currency must match its contract's — the same rule
/// `domain::adjustment::validate_adjustment_currency_matches_contract`
/// applies, restated here rather than shared across modules for a
/// two-field check that would otherwise couple two independent domain
/// concepts.
pub fn validate_payment_currency_matches_contract(
    contract_currency_code: &str,
    payment_currency_code: &str,
) -> Result<(), Vec<FieldError>> {
    if payment_currency_code == contract_currency_code {
        Ok(())
    } else {
        Err(vec![FieldError::new(
            "currencyCode",
            "must_match_contract_currency",
            format!("currencyCode must match the contract's currency ({contract_currency_code})."),
        )])
    }
}

/// What a caller supplies to reverse an existing receipt. `reason` is
/// required (it becomes the reversal row's own `note`) — a reversal
/// without an explanation would leave the ledger's history unauditable.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewPaymentReversal {
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValidatedPaymentReversal {
    pub reason: String,
}

pub const REVERSAL_REASON_MAX_LEN: usize = 2000;

pub fn validate_new_payment_reversal(
    input: NewPaymentReversal,
) -> Result<ValidatedPaymentReversal, Vec<FieldError>> {
    let mut errors = Vec::new();
    let reason = push_required(
        &mut errors,
        "reason",
        &input.reason,
        REVERSAL_REASON_MAX_LEN,
    );
    if !errors.is_empty() {
        return Err(errors);
    }
    Ok(ValidatedPaymentReversal {
        reason: reason.expect("validated above: errors is empty"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn today() -> NaiveDate {
        NaiveDate::from_ymd_opt(2027, 3, 15).unwrap()
    }

    fn input(amount_minor: i64) -> NewPayment {
        NewPayment {
            amount_minor,
            currency_code: "CZK".to_string(),
            received_on: today(),
            method: PaymentMethod::BankTransfer,
            reference: None,
            note: None,
        }
    }

    #[test]
    fn round_trips_method_through_str() {
        for method in [
            PaymentMethod::BankTransfer,
            PaymentMethod::Cash,
            PaymentMethod::Card,
            PaymentMethod::Other,
        ] {
            assert_eq!(method.as_str().parse::<PaymentMethod>(), Ok(method));
        }
        assert!("unknown".parse::<PaymentMethod>().is_err());
    }

    #[test]
    fn accepts_a_valid_payment() {
        assert!(validate_new_payment(input(145_000), today()).is_ok());
    }

    #[test]
    fn rejects_a_non_positive_amount() {
        let errors = validate_new_payment(input(0), today()).unwrap_err();
        assert!(errors.iter().any(|e| e.field == "amountMinor"));
        let errors = validate_new_payment(input(-1), today()).unwrap_err();
        assert!(errors.iter().any(|e| e.field == "amountMinor"));
    }

    #[test]
    fn rejects_an_amount_over_the_maximum() {
        let errors = validate_new_payment(input(MAX_AMOUNT_MINOR + 1), today()).unwrap_err();
        assert!(errors.iter().any(|e| e.field == "amountMinor"));
    }

    #[test]
    fn accepts_an_amount_exactly_at_the_maximum() {
        assert!(validate_new_payment(input(MAX_AMOUNT_MINOR), today()).is_ok());
    }

    #[test]
    fn rejects_an_unsupported_currency() {
        let mut value = input(145_000);
        value.currency_code = "GBP".to_string();
        let errors = validate_new_payment(value, today()).unwrap_err();
        assert!(errors
            .iter()
            .any(|e| e.field == "currencyCode" && e.code == "invalid_choice"));
    }

    #[test]
    fn normalizes_currency_case() {
        let mut value = input(145_000);
        value.currency_code = "czk".to_string();
        assert_eq!(
            validate_new_payment(value, today()).unwrap().currency_code,
            "CZK"
        );
    }

    #[test]
    fn rejects_a_received_on_in_the_future() {
        let mut value = input(145_000);
        value.received_on = today() + chrono::Duration::days(1);
        let errors = validate_new_payment(value, today()).unwrap_err();
        assert!(errors
            .iter()
            .any(|e| e.field == "receivedOn" && e.code == "in_the_future"));
    }

    #[test]
    fn accepts_a_received_on_of_exactly_today() {
        let mut value = input(145_000);
        value.received_on = today();
        assert!(validate_new_payment(value, today()).is_ok());
    }

    #[test]
    fn trims_and_bounds_the_optional_reference_and_note() {
        let mut value = input(145_000);
        value.reference = Some("  VS 123456  ".to_string());
        value.note = Some("  First month rent  ".to_string());
        let validated = validate_new_payment(value, today()).unwrap();
        assert_eq!(validated.reference, Some("VS 123456".to_string()));
        assert_eq!(validated.note, Some("First month rent".to_string()));

        let mut too_long = input(145_000);
        too_long.reference = Some("a".repeat(REFERENCE_MAX_LEN + 1));
        let errors = validate_new_payment(too_long, today()).unwrap_err();
        assert!(errors
            .iter()
            .any(|e| e.field == "reference" && e.code == "too_long"));
    }

    #[test]
    fn currency_must_match_the_contract() {
        assert!(validate_payment_currency_matches_contract("CZK", "CZK").is_ok());
        let errors = validate_payment_currency_matches_contract("CZK", "EUR").unwrap_err();
        assert!(errors
            .iter()
            .any(|e| e.field == "currencyCode" && e.code == "must_match_contract_currency"));
    }

    #[test]
    fn reversal_requires_a_reason() {
        let errors = validate_new_payment_reversal(NewPaymentReversal {
            reason: "   ".to_string(),
        })
        .unwrap_err();
        assert!(errors
            .iter()
            .any(|e| e.field == "reason" && e.code == "required"));

        let reversal = validate_new_payment_reversal(NewPaymentReversal {
            reason: "  Duplicate entry  ".to_string(),
        })
        .unwrap();
        assert_eq!(reversal.reason, "Duplicate entry");
    }
}
