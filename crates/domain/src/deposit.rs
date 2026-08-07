//! Security-deposit ledger domain types and validation.
//!
//! The contractual deposit remains a term on the rental contract. This module
//! models only actual movements of money held for that contract. Transactions
//! are immutable: mistakes are represented by reversals and corrections.

use chrono::NaiveDate;
use uuid::Uuid;

use crate::rental_contract::{MAX_AMOUNT_MINOR, SUPPORTED_CURRENCY_CODES};
use crate::validation::{push_optional, FieldError};

pub const NOTE_MAX_LEN: usize = 2000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DepositTransactionKind {
    Receipt,
    Increase,
    PartialReturn,
    FinalReturn,
    Deduction,
    Reversal,
    Correction,
}

impl DepositTransactionKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Receipt => "receipt",
            Self::Increase => "increase",
            Self::PartialReturn => "partial_return",
            Self::FinalReturn => "final_return",
            Self::Deduction => "deduction",
            Self::Reversal => "reversal",
            Self::Correction => "correction",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("unsupported deposit transaction kind")]
pub struct DepositTransactionKindParseError;

impl std::str::FromStr for DepositTransactionKind {
    type Err = DepositTransactionKindParseError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "receipt" => Ok(Self::Receipt),
            "increase" => Ok(Self::Increase),
            "partial_return" => Ok(Self::PartialReturn),
            "final_return" => Ok(Self::FinalReturn),
            "deduction" => Ok(Self::Deduction),
            "reversal" => Ok(Self::Reversal),
            "correction" => Ok(Self::Correction),
            _ => Err(DepositTransactionKindParseError),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewDepositTransaction {
    pub kind: DepositTransactionKind,
    /// Signed change to actual money held, in minor units.
    pub amount_minor: i64,
    pub currency_code: String,
    pub occurred_on: NaiveDate,
    pub related_transaction_id: Option<Uuid>,
    pub note: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValidatedDepositTransaction {
    pub kind: DepositTransactionKind,
    pub amount_minor: i64,
    pub currency_code: String,
    pub occurred_on: NaiveDate,
    pub related_transaction_id: Option<Uuid>,
    pub note: Option<String>,
}

pub fn validate_new_deposit_transaction(
    input: NewDepositTransaction,
) -> Result<ValidatedDepositTransaction, Vec<FieldError>> {
    let mut errors = Vec::new();

    if input.amount_minor == 0 || input.amount_minor.unsigned_abs() > MAX_AMOUNT_MINOR as u64 {
        errors.push(FieldError::new(
            "amountMinor",
            "out_of_range",
            format!(
                "amountMinor must be non-zero and its absolute value at most {MAX_AMOUNT_MINOR}."
            ),
        ));
    }

    let sign_is_valid = match input.kind {
        DepositTransactionKind::Receipt | DepositTransactionKind::Increase => {
            input.amount_minor > 0
        }
        DepositTransactionKind::PartialReturn
        | DepositTransactionKind::FinalReturn
        | DepositTransactionKind::Deduction => input.amount_minor < 0,
        DepositTransactionKind::Reversal | DepositTransactionKind::Correction => true,
    };
    if !sign_is_valid {
        errors.push(FieldError::new(
            "amountMinor",
            "invalid_sign",
            "amountMinor has the wrong sign for this transaction kind.",
        ));
    }

    let relation_is_valid = match input.kind {
        DepositTransactionKind::Reversal | DepositTransactionKind::Correction => {
            input.related_transaction_id.is_some()
        }
        _ => input.related_transaction_id.is_none(),
    };
    if !relation_is_valid {
        errors.push(FieldError::new(
            "relatedTransactionId",
            "invalid_relation",
            "relatedTransactionId is required only for reversals and corrections.",
        ));
    }

    let currency_code = input.currency_code.trim().to_ascii_uppercase();
    if !SUPPORTED_CURRENCY_CODES.contains(&currency_code.as_str()) {
        errors.push(FieldError::new(
            "currencyCode",
            "invalid_choice",
            format!(
                "currencyCode must be one of: {}.",
                SUPPORTED_CURRENCY_CODES.join(", ")
            ),
        ));
    }

    let note = push_optional(&mut errors, "note", input.note.as_deref(), NOTE_MAX_LEN);

    if !errors.is_empty() {
        return Err(errors);
    }

    Ok(ValidatedDepositTransaction {
        kind: input.kind,
        amount_minor: input.amount_minor,
        currency_code,
        occurred_on: input.occurred_on,
        related_transaction_id: input.related_transaction_id,
        note: note.expect("validated above: errors is empty"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input(kind: DepositTransactionKind, amount_minor: i64) -> NewDepositTransaction {
        NewDepositTransaction {
            kind,
            amount_minor,
            currency_code: "czk".into(),
            occurred_on: NaiveDate::from_ymd_opt(2026, 8, 6).unwrap(),
            related_transaction_id: None,
            note: Some("  Bank transfer  ".into()),
        }
    }

    #[test]
    fn accepts_and_normalizes_a_receipt() {
        let value =
            validate_new_deposit_transaction(input(DepositTransactionKind::Receipt, 50_000))
                .unwrap();
        assert_eq!(value.currency_code, "CZK");
        assert_eq!(value.note.as_deref(), Some("Bank transfer"));
    }

    #[test]
    fn enforces_direction_for_regular_movements() {
        assert!(validate_new_deposit_transaction(input(
            DepositTransactionKind::PartialReturn,
            10_000
        ))
        .is_err());
        assert!(
            validate_new_deposit_transaction(input(DepositTransactionKind::Increase, -10_000))
                .is_err()
        );
    }

    #[test]
    fn requires_a_relation_for_reversal_and_correction() {
        for kind in [
            DepositTransactionKind::Reversal,
            DepositTransactionKind::Correction,
        ] {
            assert!(validate_new_deposit_transaction(input(kind, 10_000)).is_err());
        }
    }

    #[test]
    fn regular_movements_must_not_reference_another_transaction() {
        let mut value = input(DepositTransactionKind::Receipt, 10_000);
        value.related_transaction_id = Some(Uuid::new_v4());
        assert!(validate_new_deposit_transaction(value).is_err());
    }
}
