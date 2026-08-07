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
pub const MAX_CLOSING_DEDUCTIONS: usize = 100;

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

/// One reasoned amount retained from a deposit during a guided closing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewDepositDeduction {
    pub amount_minor: i64,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValidatedDepositDeduction {
    pub amount_minor: i64,
    pub reason: String,
}

/// An atomic closing: optional deductions followed by a final return of the
/// remaining held amount. The database binds every generated movement to one
/// immutable closing ID so future handover or settlement documents have a
/// stable relation target.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewDepositClosing {
    pub occurred_on: NaiveDate,
    pub deductions: Vec<NewDepositDeduction>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValidatedDepositClosing {
    pub occurred_on: NaiveDate,
    pub deductions: Vec<ValidatedDepositDeduction>,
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

pub fn validate_new_deposit_closing(
    input: NewDepositClosing,
) -> Result<ValidatedDepositClosing, Vec<FieldError>> {
    let mut errors = Vec::new();
    if input.deductions.len() > MAX_CLOSING_DEDUCTIONS {
        errors.push(FieldError::new(
            "deductions",
            "too_many",
            "Too many deductions in one deposit closing.",
        ));
    }

    let deductions = input
        .deductions
        .into_iter()
        .enumerate()
        .filter_map(|(index, deduction)| {
            let amount_is_valid =
                deduction.amount_minor > 0 && deduction.amount_minor <= MAX_AMOUNT_MINOR;
            if !amount_is_valid {
                errors.push(FieldError::new(
                    format!("deductions[{index}].amountMinor"),
                    "invalid_amount",
                    "A deposit deduction amount must be positive and within range.",
                ));
            }
            let reason = push_optional(
                &mut errors,
                &format!("deductions[{index}].reason"),
                Some(deduction.reason.as_str()),
                REASON_MAX_LEN,
            )
            .unwrap_or(None);
            let reason = match reason {
                Some(reason) => reason,
                None => {
                    errors.push(FieldError::new(
                        format!("deductions[{index}].reason"),
                        "required",
                        "A deposit deduction reason is required.",
                    ));
                    String::new()
                }
            };
            amount_is_valid.then_some(ValidatedDepositDeduction {
                amount_minor: deduction.amount_minor,
                reason,
            })
        })
        .collect();

    if !errors.is_empty() {
        return Err(errors);
    }
    Ok(ValidatedDepositClosing {
        occurred_on: input.occurred_on,
        deductions,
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

    #[test]
    fn closing_normalizes_every_required_deduction_reason() {
        let closing = validate_new_deposit_closing(NewDepositClosing {
            occurred_on: NaiveDate::from_ymd_opt(2026, 8, 7).unwrap(),
            deductions: vec![NewDepositDeduction {
                amount_minor: 500,
                reason: "  Repair to kitchen door  ".into(),
            }],
        })
        .unwrap();
        assert_eq!(closing.deductions[0].reason, "Repair to kitchen door");
    }

    #[test]
    fn closing_rejects_a_missing_reason_or_non_positive_deduction() {
        let invalid = NewDepositClosing {
            occurred_on: NaiveDate::from_ymd_opt(2026, 8, 7).unwrap(),
            deductions: vec![NewDepositDeduction {
                amount_minor: 0,
                reason: "  ".into(),
            }],
        };
        let errors = validate_new_deposit_closing(invalid).unwrap_err();
        assert!(errors
            .iter()
            .any(|error| error.field == "deductions[0].amountMinor"));
        assert!(errors
            .iter()
            .any(|error| error.field == "deductions[0].reason"));
    }
}
