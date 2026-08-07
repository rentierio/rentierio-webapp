//! Security-deposit ledger domain types and validation.
//!
//! A rental contract's required deposit is a contractual term. This module
//! models the immutable movements of actual money held for that contract.
//! Mistakes are represented by a new reversal or correction row, never by
//! editing or deleting history.

use chrono::NaiveDate;
use uuid::Uuid;

use crate::rental_contract::MAX_AMOUNT_MINOR;
use crate::validation::{push_optional, FieldError};

pub const REASON_MAX_LEN: usize = 2000;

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
    /// Positive magnitude for ordinary movements, signed only for a
    /// correction, and absent for a reversal (derived from its target).
    pub amount_minor: Option<i64>,
    pub occurred_on: NaiveDate,
    pub reason: Option<String>,
    pub reverses_transaction_id: Option<Uuid>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValidatedDepositTransaction {
    pub kind: DepositTransactionKind,
    pub amount_minor: Option<i64>,
    pub occurred_on: NaiveDate,
    pub reason: Option<String>,
    pub reverses_transaction_id: Option<Uuid>,
}

pub fn validate_new_deposit_transaction(
    input: NewDepositTransaction,
) -> Result<ValidatedDepositTransaction, Vec<FieldError>> {
    let mut errors = Vec::new();

    let amount_is_valid = match input.kind {
        DepositTransactionKind::Receipt
        | DepositTransactionKind::Increase
        | DepositTransactionKind::PartialReturn
        | DepositTransactionKind::FinalReturn
        | DepositTransactionKind::Deduction => {
            matches!(input.amount_minor, Some(amount) if amount > 0 && amount <= MAX_AMOUNT_MINOR)
        }
        DepositTransactionKind::Correction => {
            matches!(input.amount_minor, Some(amount) if amount != 0 && amount.unsigned_abs() <= MAX_AMOUNT_MINOR as u64)
        }
        DepositTransactionKind::Reversal => input.amount_minor.is_none(),
    };
    if !amount_is_valid {
        errors.push(FieldError::new(
            "amountMinor",
            "invalid_amount",
            "amountMinor is invalid for this transaction kind.",
        ));
    }

    let target_is_valid = match input.kind {
        DepositTransactionKind::Reversal => input.reverses_transaction_id.is_some(),
        _ => input.reverses_transaction_id.is_none(),
    };
    if !target_is_valid {
        errors.push(FieldError::new(
            "reversesTransactionId",
            "invalid_relation",
            "reversesTransactionId is required only for reversals.",
        ));
    }

    let reason = push_optional(
        &mut errors,
        "reason",
        input.reason.as_deref(),
        REASON_MAX_LEN,
    );
    if matches!(
        input.kind,
        DepositTransactionKind::Deduction
            | DepositTransactionKind::Correction
            | DepositTransactionKind::Reversal
    ) && reason.as_ref().and_then(|value| value.as_ref()).is_none()
    {
        errors.push(FieldError::new(
            "reason",
            "required",
            "reason is required for this transaction kind.",
        ));
    }

    if !errors.is_empty() {
        return Err(errors);
    }

    Ok(ValidatedDepositTransaction {
        kind: input.kind,
        amount_minor: input.amount_minor,
        occurred_on: input.occurred_on,
        reason: reason.expect("validated above: errors is empty"),
        reverses_transaction_id: input.reverses_transaction_id,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input(kind: DepositTransactionKind, amount_minor: Option<i64>) -> NewDepositTransaction {
        NewDepositTransaction {
            kind,
            amount_minor,
            occurred_on: NaiveDate::from_ymd_opt(2026, 8, 7).unwrap(),
            reason: None,
            reverses_transaction_id: None,
        }
    }

    #[test]
    fn validates_regular_movements_as_positive_magnitudes() {
        for kind in [
            DepositTransactionKind::Receipt,
            DepositTransactionKind::Increase,
            DepositTransactionKind::PartialReturn,
            DepositTransactionKind::FinalReturn,
        ] {
            assert!(validate_new_deposit_transaction(input(kind, Some(1))).is_ok());
            assert!(validate_new_deposit_transaction(input(kind, Some(-1))).is_err());
        }
    }

    #[test]
    fn correction_is_signed_and_requires_a_reason() {
        let mut correction = input(DepositTransactionKind::Correction, Some(-1));
        correction.reason = Some("  Reconciliation correction  ".into());
        let value = validate_new_deposit_transaction(correction).unwrap();
        assert_eq!(value.amount_minor, Some(-1));
        assert_eq!(value.reason.as_deref(), Some("Reconciliation correction"));
    }

    #[test]
    fn reversal_derives_its_amount_from_a_required_target() {
        let mut reversal = input(DepositTransactionKind::Reversal, None);
        reversal.reverses_transaction_id = Some(Uuid::new_v4());
        reversal.reason = Some("Duplicate entry".into());
        assert!(validate_new_deposit_transaction(reversal).is_ok());
        assert!(
            validate_new_deposit_transaction(input(DepositTransactionKind::Reversal, Some(1)))
                .is_err()
        );
    }

    #[test]
    fn deduction_requires_a_reason() {
        assert!(validate_new_deposit_transaction(input(
            DepositTransactionKind::Deduction,
            Some(1)
        ))
        .is_err());
    }
}
