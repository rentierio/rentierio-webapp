//! Framework-free rules for the immutable rental-contract deposit ledger.
//!
//! The contract's `required_deposit_amount_minor` is a contractual term. It is
//! deliberately not used as a ledger balance: actual money held is the sum of
//! deposit transaction effects.

use chrono::NaiveDate;
use uuid::Uuid;

use crate::rental_contract::MAX_AMOUNT_MINOR;
use crate::validation::{push_optional, FieldError};

pub const DEPOSIT_REASON_MAX_LEN: usize = 1_000;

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

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewDepositTransaction {
    pub contract_id: Uuid,
    pub kind: DepositTransactionKind,
    /// Positive for ordinary events. Corrections use a non-zero signed value;
    /// reversals derive their exact effect from the referenced transaction.
    pub amount_minor: Option<i64>,
    pub occurred_on: NaiveDate,
    pub reason: Option<String>,
    pub reverses_transaction_id: Option<Uuid>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValidatedDepositTransaction {
    pub contract_id: Uuid,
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
    let reason = push_optional(
        &mut errors,
        "reason",
        input.reason.as_deref(),
        DEPOSIT_REASON_MAX_LEN,
    )
    .flatten();

    if matches!(input.kind, DepositTransactionKind::Reversal) {
        if input.amount_minor.is_some() {
            errors.push(FieldError::new(
                "amountMinor",
                "not_allowed",
                "amountMinor is derived for a reversal.",
            ));
        }
        if input.reverses_transaction_id.is_none() {
            errors.push(FieldError::new(
                "reversesTransactionId",
                "required",
                "reversesTransactionId is required for a reversal.",
            ));
        }
    } else {
        if input.reverses_transaction_id.is_some() {
            errors.push(FieldError::new(
                "reversesTransactionId",
                "not_allowed",
                "reversesTransactionId is only allowed for a reversal.",
            ));
        }
        match input.amount_minor {
            None | Some(0) => errors.push(FieldError::new(
                "amountMinor",
                "out_of_range",
                "amountMinor must be non-zero.",
            )),
            Some(value) if value.unsigned_abs() > MAX_AMOUNT_MINOR as u64 => {
                errors.push(FieldError::new(
                    "amountMinor",
                    "out_of_range",
                    format!("amountMinor magnitude must be at most {MAX_AMOUNT_MINOR}."),
                ))
            }
            Some(value)
                if !matches!(input.kind, DepositTransactionKind::Correction) && value < 0 =>
            {
                errors.push(FieldError::new(
                    "amountMinor",
                    "out_of_range",
                    "amountMinor must be positive except for a correction.",
                ))
            }
            _ => {}
        }
    }

    if matches!(
        input.kind,
        DepositTransactionKind::Deduction
            | DepositTransactionKind::Correction
            | DepositTransactionKind::Reversal
    ) && reason.is_none()
    {
        errors.push(FieldError::new(
            "reason",
            "required",
            "reason is required for a deduction, correction, or reversal.",
        ));
    }

    if errors.is_empty() {
        Ok(ValidatedDepositTransaction {
            contract_id: input.contract_id,
            kind: input.kind,
            amount_minor: input.amount_minor,
            occurred_on: input.occurred_on,
            reason,
            reverses_transaction_id: input.reverses_transaction_id,
        })
    } else {
        Err(errors)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input(kind: DepositTransactionKind) -> NewDepositTransaction {
        NewDepositTransaction {
            contract_id: Uuid::new_v4(),
            kind,
            amount_minor: Some(10_000),
            occurred_on: NaiveDate::from_ymd_opt(2026, 8, 6).unwrap(),
            reason: None,
            reverses_transaction_id: None,
        }
    }

    #[test]
    fn ordinary_amounts_are_positive_and_corrections_may_be_signed() {
        let mut returned = input(DepositTransactionKind::PartialReturn);
        returned.amount_minor = Some(-1);
        assert!(validate_new_deposit_transaction(returned).is_err());
        let mut correction = input(DepositTransactionKind::Correction);
        correction.amount_minor = Some(-1);
        correction.reason = Some("Bank reconciliation".into());
        assert!(validate_new_deposit_transaction(correction).is_ok());
    }

    #[test]
    fn reversal_requires_only_a_reference() {
        let mut reversal = input(DepositTransactionKind::Reversal);
        reversal.amount_minor = None;
        reversal.reverses_transaction_id = Some(Uuid::new_v4());
        reversal.reason = Some("Entered in error".into());
        assert!(validate_new_deposit_transaction(reversal).is_ok());
    }

    #[test]
    fn audit_sensitive_kinds_require_a_reason() {
        for kind in [
            DepositTransactionKind::Deduction,
            DepositTransactionKind::Correction,
            DepositTransactionKind::Reversal,
        ] {
            let mut value = input(kind);
            if kind == DepositTransactionKind::Reversal {
                value.amount_minor = None;
                value.reverses_transaction_id = Some(Uuid::new_v4());
            }
            assert!(validate_new_deposit_transaction(value).is_err());
        }
    }

    #[test]
    fn rejects_zero_missing_and_oversized_amounts() {
        for amount in [None, Some(0), Some(MAX_AMOUNT_MINOR + 1)] {
            let mut value = input(DepositTransactionKind::Receipt);
            value.amount_minor = amount;
            assert!(validate_new_deposit_transaction(value).is_err());
        }
    }
}
