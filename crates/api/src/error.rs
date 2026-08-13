//! A minimal, stable API error type.
//!
//! Every error the API returns to a client is converted into the same JSON
//! shape via [`ApiError::into_response`]. Internal details (SQL errors,
//! paths, connection strings, stack traces) never reach the client — they
//! are logged instead, with `tracing`, for correlation with the request
//! that triggered them.

use axum::extract::{FromRequest, FromRequestParts, Path, Request};
use axum::http::request::Parts;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use domain::validation::FieldError;
use serde::de::DeserializeOwned;
use serde_json::json;

#[derive(Debug)]
pub enum ApiError {
    /// A required dependency (currently: PostgreSQL) is not reachable.
    ServiceUnavailable,
    /// No route matched the request.
    NotFound,
    /// A single stable response for every authentication failure mode
    /// (missing/malformed/expired/invalid-signature access token, magic-link
    /// token invalid/expired/already-used, wrong signing key) — callers must
    /// never be able to distinguish these from the response alone.
    InvalidCredentials,
    /// No `Authorization: Bearer` token was presented at all.
    AuthenticationRequired,
    /// A refresh session is missing, expired, revoked, or failed replay
    /// detection.
    SessionExpired,
    /// The request body was structurally invalid (missing/malformed
    /// required fields) — distinct from authentication failures, since it
    /// carries no information about account existence.
    InvalidRequest,
    /// One or more request fields failed domain validation. Carries
    /// field-level detail so the frontend can map an error back to the
    /// input (and wizard step) that produced it.
    ValidationFailed(Vec<FieldError>),
    /// No property with the requested id exists in the authenticated
    /// workspace — including a property that exists in a *different*
    /// workspace, which must be indistinguishable from "does not exist at
    /// all" (see `.agents/architecture.md`'s workspace-isolation rule).
    PropertyNotFound,
    /// No unit with the requested id exists in the authenticated
    /// workspace — same cross-workspace-safe semantics as
    /// [`ApiError::PropertyNotFound`].
    UnitNotFound,
    /// An active unit with a matching (trimmed, case-insensitive) name
    /// already exists in the same property.
    DuplicateUnitName,
    /// Archiving a property was requested without the cascade flag while
    /// it still has active units.
    PropertyHasActiveUnits { active_unit_count: i64 },
    /// No person with the requested id exists in the authenticated
    /// workspace — including as an `existing` rental-contract party
    /// reference, where the same cross-workspace-safe semantics apply.
    PersonNotFound,
    /// A rental-contract party referenced an archived person; a person
    /// must be active to be added to a *new* contract (existing contracts
    /// keep an archived person's history untouched).
    PersonArchived,
    /// No rental contract with the requested id exists in the
    /// authenticated workspace.
    ContractNotFound,
    /// A rental contract was created/updated against a unit that exists
    /// in this workspace but is archived.
    UnitArchived,
    /// A rental contract was created against a unit whose parent property
    /// exists in this workspace but is archived.
    PropertyArchived,
    /// The requested rental period conflicts with another contract
    /// already occupying the same unit (the database's exclusion
    /// constraint rejected the insert/update) — never exposes the
    /// underlying constraint name.
    ContractPeriodConflict,
    /// A unit cannot be archived while it has a rental contract that
    /// occupies it now or will in the future (confirmed, or terminated
    /// with a future effective end).
    UnitHasCurrentOrFutureContract,
    /// A property cannot be archived (even with a cascade confirmation)
    /// while any of its units has a rental contract that occupies it now
    /// or will in the future.
    PropertyHasCurrentOrFutureContract,
    /// A person cannot be archived while they are a party on a rental
    /// contract that occupies its unit now or will in the future.
    PersonHasCurrentOrFutureContract,
    /// A lifecycle action (cancel/terminate/update) was requested against
    /// a contract whose current status does not allow it (e.g.
    /// cancelling an already-terminated contract, or terminating a
    /// cancelled one).
    InvalidContractTransition,
    /// A future contract cannot be cancelled while its immutable deposit
    /// ledger still holds money, because cancellation closes that ledger.
    ContractHasHeldDeposit,
    /// The rental contract's party list is structurally invalid: no
    /// parties, no primary contact, more than one primary contact, or the
    /// same person referenced more than once. Carries field-level detail
    /// like [`ApiError::ValidationFailed`].
    InvalidContractParties(Vec<FieldError>),
    /// No recurring charge with the requested id exists on the requested
    /// contract in the authenticated workspace — including one that
    /// exists but belongs to a *different* contract or workspace, which
    /// must be indistinguishable from "does not exist at all".
    RecurringChargeNotFound,
    /// A recurring charge's requested effective period overlaps another
    /// version of the same charge definition (same contract, category,
    /// and custom label) — the database's exclusion constraint rejected
    /// the insert.
    RecurringChargePeriodConflict,
    /// A supersede/end action was requested against a recurring charge
    /// version that is not the currently open one (its `validTo` is
    /// already set) — only the open version of a charge definition can be
    /// superseded or ended.
    InvalidRecurringChargeTransition,
    /// A new recurring charge was requested against a contract that is
    /// `cancelled` — a tenancy that never started, and so can never owe
    /// (or receive) a charge.
    ContractCancelled,
    /// A planned-edit or planned-delete action (see
    /// `db::recurring_charges::edit_planned`/`delete_planned`) was
    /// requested against a version whose `valid_from` — its own, or the
    /// submitted new one — is today or earlier. Once a version has taken
    /// effect it is supersede-only, forever; this is the race where it
    /// became effective between the client loading the edit dialog and
    /// submitting it.
    RecurringChargeVersionAlreadyEffective,
    /// No adjustment with the requested id exists on the requested contract
    /// in the authenticated workspace — including one that exists but
    /// belongs to a *different* contract or workspace, which must be
    /// indistinguishable from "does not exist at all".
    AdjustmentNotFound,
    /// A planned-edit or planned-delete action (see
    /// `db::adjustments::edit_planned`/`delete_planned`) was requested
    /// against an adjustment whose `effectiveOn` — its own, or the
    /// submitted new one — is today or earlier. Once an adjustment has
    /// taken effect it is permanent history, forever; this is the race
    /// where it became effective between the client loading the edit
    /// dialog and submitting it.
    AdjustmentAlreadyEffective,
    /// No deposit transaction exists on the requested contract in this
    /// workspace. This also covers a transaction from another contract or
    /// workspace, which must remain indistinguishable from a missing row.
    DepositTransactionNotFound,
    /// A reversal already exists for the requested original transaction.
    DepositTransactionAlreadyReversed,
    /// A reversal was requested for a reversal row, which would make the
    /// accounting history ambiguous.
    InvalidDepositReversal,
    /// A manual return cannot remove more money than this contract's deposit
    /// ledger currently holds.
    DepositReturnExceedsHeld,
    /// The guided deposit closing is only available for an ended contract
    /// with a positive held balance.
    DepositClosingNotAvailable,
    /// The proposed closing deductions exceed the money currently held.
    DepositDeductionsExceedHeld,
    /// Any outgoing movement, including a deduction, correction, or reversal,
    /// must leave a non-negative held deposit balance.
    DepositWouldBecomeNegative,
    /// Closing movements form a stable historical document target and cannot
    /// be reversed individually.
    DepositClosingTransactionImmutable,
    /// A completed deposit closing is an immutable accounting boundary.
    DepositClosed,
    /// A historical closing date predates an already recorded deposit movement.
    DepositClosingDateBeforeTransaction,
    /// No utility meter with the requested id exists in the authenticated
    /// workspace — including one that exists but belongs to a *different*
    /// workspace, which must be indistinguishable from "does not exist at
    /// all".
    UtilityMeterNotFound,
    /// An active meter with a matching (trimmed, case-insensitive) serial
    /// number already exists in this workspace.
    UtilityMeterDuplicateSerialNumber,
    /// No payment with the requested id exists on the requested contract in
    /// the authenticated workspace — including one that exists but belongs
    /// to a *different* contract or workspace, which must be
    /// indistinguishable from "does not exist at all".
    PaymentNotFound,
    /// A reversal was requested against a payment that is itself a
    /// reversal, which would make the accounting history ambiguous.
    InvalidPaymentReversal,
    /// A reversal already exists for the requested original payment.
    PaymentAlreadyReversed,
    /// A future contract cannot be cancelled while it still has a non-zero
    /// net amount recorded in its payment ledger, because cancellation
    /// means the tenancy never started and so can never have received
    /// money either.
    ContractHasReceivedPayments,
    /// A payment-schedule confirmation was requested against a
    /// `(contractId, periodStart)` with no generated `monthly_obligations`
    /// rows — there is nothing to confirm.
    PaymentSchedulePeriodNotFound,
    /// Confirmed payments already covering this period meet or exceed its
    /// expected total.
    PaymentSchedulePeriodAlreadyPaid,
    /// A reallocation was requested against a payment that is itself a
    /// reversal, or against a receipt that has already been reversed —
    /// neither has "real" money left of its own to redistribute.
    InvalidPaymentReallocation,
    /// The proposed reallocation is identical to the payment's current
    /// live allocation — nothing would actually change.
    PaymentReallocationUnchanged,
    /// No bank statement import with the requested id exists in the
    /// authenticated workspace — including one that exists but belongs to
    /// a *different* workspace, which must be indistinguishable from
    /// "does not exist at all".
    BankStatementImportNotFound,
}

impl ApiError {
    fn status(&self) -> StatusCode {
        match self {
            ApiError::ServiceUnavailable => StatusCode::SERVICE_UNAVAILABLE,
            ApiError::NotFound
            | ApiError::PropertyNotFound
            | ApiError::UnitNotFound
            | ApiError::PersonNotFound
            | ApiError::ContractNotFound
            | ApiError::RecurringChargeNotFound
            | ApiError::AdjustmentNotFound
            | ApiError::DepositTransactionNotFound
            | ApiError::UtilityMeterNotFound
            | ApiError::PaymentNotFound
            | ApiError::PaymentSchedulePeriodNotFound
            | ApiError::BankStatementImportNotFound => StatusCode::NOT_FOUND,
            ApiError::InvalidCredentials
            | ApiError::AuthenticationRequired
            | ApiError::SessionExpired => StatusCode::UNAUTHORIZED,
            ApiError::InvalidRequest
            | ApiError::ValidationFailed(_)
            | ApiError::InvalidContractParties(_) => StatusCode::BAD_REQUEST,
            ApiError::DuplicateUnitName
            | ApiError::PropertyHasActiveUnits { .. }
            | ApiError::PersonArchived
            | ApiError::UnitArchived
            | ApiError::PropertyArchived
            | ApiError::ContractPeriodConflict
            | ApiError::UnitHasCurrentOrFutureContract
            | ApiError::PropertyHasCurrentOrFutureContract
            | ApiError::PersonHasCurrentOrFutureContract
            | ApiError::InvalidContractTransition
            | ApiError::ContractHasHeldDeposit
            | ApiError::RecurringChargePeriodConflict
            | ApiError::InvalidRecurringChargeTransition
            | ApiError::ContractCancelled
            | ApiError::RecurringChargeVersionAlreadyEffective
            | ApiError::AdjustmentAlreadyEffective
            | ApiError::DepositTransactionAlreadyReversed
            | ApiError::InvalidDepositReversal
            | ApiError::DepositReturnExceedsHeld
            | ApiError::DepositClosingNotAvailable
            | ApiError::DepositDeductionsExceedHeld
            | ApiError::DepositWouldBecomeNegative
            | ApiError::DepositClosingTransactionImmutable
            | ApiError::DepositClosed
            | ApiError::DepositClosingDateBeforeTransaction
            | ApiError::UtilityMeterDuplicateSerialNumber
            | ApiError::InvalidPaymentReversal
            | ApiError::PaymentAlreadyReversed
            | ApiError::ContractHasReceivedPayments
            | ApiError::PaymentSchedulePeriodAlreadyPaid
            | ApiError::InvalidPaymentReallocation
            | ApiError::PaymentReallocationUnchanged => StatusCode::CONFLICT,
        }
    }

    fn code(&self) -> &'static str {
        match self {
            ApiError::ServiceUnavailable => "service_unavailable",
            ApiError::NotFound => "not_found",
            ApiError::InvalidCredentials => "invalid_credentials",
            ApiError::AuthenticationRequired => "authentication_required",
            ApiError::SessionExpired => "session_expired",
            ApiError::InvalidRequest => "invalid_request",
            ApiError::ValidationFailed(_) => "validation_failed",
            ApiError::PropertyNotFound => "property_not_found",
            ApiError::UnitNotFound => "unit_not_found",
            ApiError::DuplicateUnitName => "duplicate_unit_name",
            ApiError::PropertyHasActiveUnits { .. } => "property_has_active_units",
            ApiError::PersonNotFound => "person_not_found",
            ApiError::PersonArchived => "person_archived",
            ApiError::ContractNotFound => "contract_not_found",
            ApiError::UnitArchived => "unit_archived",
            ApiError::PropertyArchived => "property_archived",
            ApiError::ContractPeriodConflict => "contract_period_conflict",
            ApiError::UnitHasCurrentOrFutureContract => "unit_has_current_or_future_contract",
            ApiError::PropertyHasCurrentOrFutureContract => {
                "property_has_current_or_future_contract"
            }
            ApiError::PersonHasCurrentOrFutureContract => "person_has_current_or_future_contract",
            ApiError::InvalidContractTransition => "invalid_contract_transition",
            ApiError::ContractHasHeldDeposit => "contract_has_held_deposit",
            ApiError::InvalidContractParties(_) => "invalid_contract_parties",
            ApiError::RecurringChargeNotFound => "recurring_charge_not_found",
            ApiError::RecurringChargePeriodConflict => "recurring_charge_period_conflict",
            ApiError::InvalidRecurringChargeTransition => "invalid_recurring_charge_transition",
            ApiError::ContractCancelled => "contract_cancelled",
            ApiError::RecurringChargeVersionAlreadyEffective => {
                "recurring_charge_version_already_effective"
            }
            ApiError::AdjustmentNotFound => "adjustment_not_found",
            ApiError::AdjustmentAlreadyEffective => "adjustment_already_effective",
            ApiError::DepositTransactionNotFound => "deposit_transaction_not_found",
            ApiError::DepositTransactionAlreadyReversed => "deposit_transaction_already_reversed",
            ApiError::InvalidDepositReversal => "invalid_deposit_reversal",
            ApiError::DepositReturnExceedsHeld => "deposit_return_exceeds_held",
            ApiError::DepositClosingNotAvailable => "deposit_closing_not_available",
            ApiError::DepositDeductionsExceedHeld => "deposit_deductions_exceed_held",
            ApiError::DepositWouldBecomeNegative => "deposit_would_become_negative",
            ApiError::DepositClosingTransactionImmutable => "deposit_closing_transaction_immutable",
            ApiError::DepositClosed => "deposit_closed",
            ApiError::DepositClosingDateBeforeTransaction => {
                "deposit_closing_date_before_transaction"
            }
            ApiError::UtilityMeterNotFound => "utility_meter_not_found",
            ApiError::UtilityMeterDuplicateSerialNumber => "utility_meter_duplicate_serial_number",
            ApiError::PaymentNotFound => "payment_not_found",
            ApiError::InvalidPaymentReversal => "invalid_payment_reversal",
            ApiError::PaymentAlreadyReversed => "payment_already_reversed",
            ApiError::ContractHasReceivedPayments => "contract_has_received_payments",
            ApiError::PaymentSchedulePeriodNotFound => "payment_schedule_period_not_found",
            ApiError::PaymentSchedulePeriodAlreadyPaid => "payment_schedule_period_already_paid",
            ApiError::InvalidPaymentReallocation => "invalid_payment_reallocation",
            ApiError::PaymentReallocationUnchanged => "payment_reallocation_unchanged",
            ApiError::BankStatementImportNotFound => "bank_statement_import_not_found",
        }
    }

    fn message(&self) -> &'static str {
        match self {
            ApiError::ServiceUnavailable => "The service is temporarily unavailable.",
            ApiError::NotFound => "The requested resource was not found.",
            ApiError::InvalidCredentials => "The provided credentials are invalid or have expired.",
            ApiError::AuthenticationRequired => "Authentication is required.",
            ApiError::SessionExpired => "The session is no longer valid.",
            ApiError::InvalidRequest => "The request is invalid.",
            ApiError::ValidationFailed(_) => "The request contains invalid fields.",
            ApiError::PropertyNotFound => "The requested property was not found.",
            ApiError::UnitNotFound => "The requested unit was not found.",
            ApiError::DuplicateUnitName => {
                "A unit with this name already exists in this property."
            }
            ApiError::PropertyHasActiveUnits { .. } => {
                "The property has active units and cannot be archived without confirming the cascade."
            }
            ApiError::PersonNotFound => "The requested person was not found.",
            ApiError::PersonArchived => "This person is archived and is not available for a new contract.",
            ApiError::ContractNotFound => "The requested rental contract was not found.",
            ApiError::UnitArchived => "This unit is archived and cannot be used for a new contract.",
            ApiError::PropertyArchived => {
                "This unit's property is archived and cannot be used for a new contract."
            }
            ApiError::ContractPeriodConflict => {
                "The requested period overlaps with another contract on this unit."
            }
            ApiError::UnitHasCurrentOrFutureContract => {
                "The unit has a current or future rental contract and cannot be archived."
            }
            ApiError::PropertyHasCurrentOrFutureContract => {
                "The property has a unit with a current or future rental contract and cannot be archived."
            }
            ApiError::PersonHasCurrentOrFutureContract => {
                "This person has a current or future rental contract and cannot be archived."
            }
            ApiError::InvalidContractTransition => {
                "This action is not valid for the contract's current status."
            }
            ApiError::ContractHasHeldDeposit => {
                "The contract has money held as a deposit and cannot be cancelled."
            }
            ApiError::InvalidContractParties(_) => "The contract's tenant list is invalid.",
            ApiError::RecurringChargeNotFound => "The requested recurring charge was not found.",
            ApiError::RecurringChargePeriodConflict => {
                "The requested effective period overlaps another version of this charge."
            }
            ApiError::InvalidRecurringChargeTransition => {
                "This action is only valid for a recurring charge's currently open version."
            }
            ApiError::ContractCancelled => {
                "This contract is cancelled and cannot receive new financial records."
            }
            ApiError::RecurringChargeVersionAlreadyEffective => {
                "This version has already taken effect and can no longer be edited or removed directly."
            }
            ApiError::AdjustmentNotFound => "The requested adjustment was not found.",
            ApiError::AdjustmentAlreadyEffective => {
                "This adjustment has already taken effect and can no longer be edited or removed directly."
            }
            ApiError::DepositTransactionNotFound => "The requested deposit transaction was not found.",
            ApiError::DepositTransactionAlreadyReversed => {
                "The requested deposit transaction has already been reversed."
            }
            ApiError::InvalidDepositReversal => {
                "A reversal cannot reverse another reversal."
            }
            ApiError::DepositReturnExceedsHeld => {
                "The return amount cannot exceed the deposit currently held."
            }
            ApiError::DepositClosingNotAvailable => {
                "This deposit can only be closed after the contract ends and while money is held."
            }
            ApiError::DepositDeductionsExceedHeld => {
                "The closing deductions cannot exceed the deposit currently held."
            }
            ApiError::DepositWouldBecomeNegative => {
                "This movement would make the deposit currently held negative."
            }
            ApiError::DepositClosingTransactionImmutable => {
                "A movement belonging to a deposit closing cannot be reversed."
            }
            ApiError::DepositClosed => {
                "A closed deposit cannot receive additional movements."
            }
            ApiError::DepositClosingDateBeforeTransaction => {
                "A deposit cannot be closed before an already recorded later movement."
            }
            ApiError::UtilityMeterNotFound => "The requested utility meter was not found.",
            ApiError::UtilityMeterDuplicateSerialNumber => {
                "A meter with this serial number is already registered in this workspace."
            }
            ApiError::PaymentNotFound => "The requested payment was not found.",
            ApiError::InvalidPaymentReversal => "A reversal cannot reverse another reversal.",
            ApiError::PaymentAlreadyReversed => {
                "The requested payment has already been reversed."
            }
            ApiError::ContractHasReceivedPayments => {
                "The contract has money recorded as received and cannot be cancelled."
            }
            ApiError::PaymentSchedulePeriodNotFound => {
                "No expected payment is scheduled for this period."
            }
            ApiError::PaymentSchedulePeriodAlreadyPaid => {
                "This period has already been confirmed as paid."
            }
            ApiError::InvalidPaymentReallocation => {
                "Only an unreversed receipt can be reallocated."
            }
            ApiError::PaymentReallocationUnchanged => {
                "This reallocation would not change anything."
            }
            ApiError::BankStatementImportNotFound => {
                "The requested bank statement import was not found."
            }
        }
    }

    /// Extra machine-readable detail for a handful of error variants that
    /// need more than a flat code/message — omitted entirely (no `details`
    /// key) for every other variant, so most error bodies stay minimal.
    fn details(&self) -> Option<serde_json::Value> {
        match self {
            ApiError::ValidationFailed(errors) | ApiError::InvalidContractParties(errors) => {
                Some(json!({
                    "fields": errors
                        .iter()
                        .map(|e| json!({ "field": e.field, "code": e.code, "message": e.message }))
                        .collect::<Vec<_>>(),
                }))
            }
            ApiError::PropertyHasActiveUnits { active_unit_count } => Some(json!({
                "activeUnitCount": active_unit_count,
            })),
            _ => None,
        }
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let status = self.status();
        let code = self.code();
        let message = self.message();
        let details = self.details();

        let body = Json(match details {
            Some(details) => json!({
                "error": { "code": code, "message": message, "details": details }
            }),
            None => json!({
                "error": { "code": code, "message": message }
            }),
        });
        (status, body).into_response()
    }
}

/// A drop-in replacement for `axum::Json` as a request extractor whose
/// rejection is this crate's stable `{"error":{...}}` shape
/// (`ApiError::InvalidRequest`) instead of axum's default plain-text
/// rejection body — every other error this API returns already uses that
/// shape, so a malformed request body shouldn't be the one exception.
pub struct AppJson<T>(pub T);

#[axum::async_trait]
impl<T, S> FromRequest<S> for AppJson<T>
where
    T: DeserializeOwned,
    S: Send + Sync,
{
    type Rejection = ApiError;

    async fn from_request(req: Request, state: &S) -> Result<Self, Self::Rejection> {
        let Json(value) = Json::<T>::from_request(req, state)
            .await
            .map_err(|_| ApiError::InvalidRequest)?;
        Ok(AppJson(value))
    }
}

/// A drop-in replacement for `axum::extract::Path` whose rejection is this
/// crate's stable `{"error":{...}}` shape (`ApiError::InvalidRequest`) —
/// same rationale as [`AppJson`], for the other place a request can be
/// structurally invalid (a malformed id in the URL, e.g. a non-UUID
/// `propertyId`).
pub struct AppPath<T>(pub T);

#[axum::async_trait]
impl<T, S> FromRequestParts<S> for AppPath<T>
where
    T: DeserializeOwned + Send,
    S: Send + Sync,
{
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        let Path(value) = Path::<T>::from_request_parts(parts, state)
            .await
            .map_err(|_| ApiError::InvalidRequest)?;
        Ok(AppPath(value))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::to_bytes;

    #[tokio::test]
    async fn service_unavailable_maps_to_503_with_stable_body() {
        let response = ApiError::ServiceUnavailable.into_response();
        assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);

        let content_type = response
            .headers()
            .get(axum::http::header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .unwrap_or_default();
        assert!(content_type.starts_with("application/json"));

        let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        let json: serde_json::Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(json["error"]["code"], "service_unavailable");
        assert_eq!(
            json["error"]["message"],
            "The service is temporarily unavailable."
        );
    }

    #[tokio::test]
    async fn not_found_maps_to_404_with_stable_body() {
        let response = ApiError::NotFound.into_response();
        assert_eq!(response.status(), StatusCode::NOT_FOUND);

        let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        let json: serde_json::Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(json["error"]["code"], "not_found");
    }

    #[test]
    fn error_bodies_never_disclose_internal_details() {
        for err in [
            ApiError::ServiceUnavailable,
            ApiError::NotFound,
            ApiError::InvalidCredentials,
            ApiError::AuthenticationRequired,
            ApiError::SessionExpired,
            ApiError::InvalidRequest,
            ApiError::ValidationFailed(vec![FieldError::new(
                "name",
                "required",
                "name is required.",
            )]),
            ApiError::PropertyNotFound,
            ApiError::UnitNotFound,
            ApiError::DuplicateUnitName,
            ApiError::PropertyHasActiveUnits {
                active_unit_count: 3,
            },
            ApiError::PersonNotFound,
            ApiError::PersonArchived,
            ApiError::ContractNotFound,
            ApiError::UnitArchived,
            ApiError::PropertyArchived,
            ApiError::ContractPeriodConflict,
            ApiError::UnitHasCurrentOrFutureContract,
            ApiError::PropertyHasCurrentOrFutureContract,
            ApiError::PersonHasCurrentOrFutureContract,
            ApiError::InvalidContractTransition,
            ApiError::InvalidContractParties(vec![FieldError::new(
                "parties",
                "required",
                "At least one tenant is required.",
            )]),
            ApiError::RecurringChargeNotFound,
            ApiError::RecurringChargePeriodConflict,
            ApiError::InvalidRecurringChargeTransition,
            ApiError::ContractCancelled,
            ApiError::RecurringChargeVersionAlreadyEffective,
            ApiError::UtilityMeterNotFound,
            ApiError::UtilityMeterDuplicateSerialNumber,
            ApiError::PaymentNotFound,
            ApiError::InvalidPaymentReversal,
            ApiError::PaymentAlreadyReversed,
            ApiError::ContractHasReceivedPayments,
            ApiError::PaymentSchedulePeriodNotFound,
            ApiError::PaymentSchedulePeriodAlreadyPaid,
            ApiError::InvalidPaymentReallocation,
            ApiError::PaymentReallocationUnchanged,
            ApiError::BankStatementImportNotFound,
        ] {
            let message = err.message();
            for forbidden in ["sqlx", "SELECT", "panic", "/home", "postgres://"] {
                assert!(
                    !message.to_lowercase().contains(&forbidden.to_lowercase()),
                    "message {message:?} unexpectedly mentions {forbidden:?}"
                );
            }
        }
    }

    #[tokio::test]
    async fn property_and_unit_not_found_map_to_404_with_stable_codes() {
        for (err, expected_code) in [
            (ApiError::PropertyNotFound, "property_not_found"),
            (ApiError::UnitNotFound, "unit_not_found"),
            (ApiError::PersonNotFound, "person_not_found"),
            (ApiError::ContractNotFound, "contract_not_found"),
            (
                ApiError::RecurringChargeNotFound,
                "recurring_charge_not_found",
            ),
            (ApiError::UtilityMeterNotFound, "utility_meter_not_found"),
            (ApiError::PaymentNotFound, "payment_not_found"),
            (
                ApiError::PaymentSchedulePeriodNotFound,
                "payment_schedule_period_not_found",
            ),
            (
                ApiError::BankStatementImportNotFound,
                "bank_statement_import_not_found",
            ),
        ] {
            let response = err.into_response();
            assert_eq!(response.status(), StatusCode::NOT_FOUND);
            let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
            let json: serde_json::Value = serde_json::from_slice(&body).unwrap();
            assert_eq!(json["error"]["code"], expected_code);
        }
    }

    #[tokio::test]
    async fn duplicate_unit_name_and_active_units_map_to_409() {
        for err in [
            ApiError::DuplicateUnitName,
            ApiError::PropertyHasActiveUnits {
                active_unit_count: 2,
            },
        ] {
            let response = err.into_response();
            assert_eq!(response.status(), StatusCode::CONFLICT);
        }
    }

    #[tokio::test]
    async fn contract_and_archive_state_conflicts_map_to_409_with_stable_codes() {
        for (err, expected_code) in [
            (ApiError::PersonArchived, "person_archived"),
            (ApiError::UnitArchived, "unit_archived"),
            (ApiError::PropertyArchived, "property_archived"),
            (ApiError::ContractPeriodConflict, "contract_period_conflict"),
            (
                ApiError::UnitHasCurrentOrFutureContract,
                "unit_has_current_or_future_contract",
            ),
            (
                ApiError::PropertyHasCurrentOrFutureContract,
                "property_has_current_or_future_contract",
            ),
            (
                ApiError::PersonHasCurrentOrFutureContract,
                "person_has_current_or_future_contract",
            ),
            (
                ApiError::InvalidContractTransition,
                "invalid_contract_transition",
            ),
            (
                ApiError::RecurringChargePeriodConflict,
                "recurring_charge_period_conflict",
            ),
            (
                ApiError::InvalidRecurringChargeTransition,
                "invalid_recurring_charge_transition",
            ),
            (ApiError::ContractCancelled, "contract_cancelled"),
            (
                ApiError::RecurringChargeVersionAlreadyEffective,
                "recurring_charge_version_already_effective",
            ),
            (ApiError::InvalidPaymentReversal, "invalid_payment_reversal"),
            (ApiError::PaymentAlreadyReversed, "payment_already_reversed"),
            (
                ApiError::ContractHasReceivedPayments,
                "contract_has_received_payments",
            ),
            (
                ApiError::PaymentSchedulePeriodAlreadyPaid,
                "payment_schedule_period_already_paid",
            ),
            (
                ApiError::InvalidPaymentReallocation,
                "invalid_payment_reallocation",
            ),
            (
                ApiError::PaymentReallocationUnchanged,
                "payment_reallocation_unchanged",
            ),
        ] {
            let response = err.into_response();
            assert_eq!(response.status(), StatusCode::CONFLICT);
            let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
            let json: serde_json::Value = serde_json::from_slice(&body).unwrap();
            assert_eq!(json["error"]["code"], expected_code);
        }
    }

    #[tokio::test]
    async fn invalid_contract_parties_maps_to_400_with_field_details() {
        let response = ApiError::InvalidContractParties(vec![FieldError::new(
            "parties",
            "multiple_primary_contacts",
            "Only one party may be marked as the primary contact.",
        )])
        .into_response();
        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
        let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        let json: serde_json::Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(json["error"]["code"], "invalid_contract_parties");
        assert_eq!(
            json["error"]["details"]["fields"][0]["code"],
            "multiple_primary_contacts"
        );
    }

    #[tokio::test]
    async fn validation_failed_carries_field_details() {
        let response = ApiError::ValidationFailed(vec![FieldError::new(
            "countryCode",
            "invalid_format",
            "countryCode must be exactly two ASCII letters.",
        )])
        .into_response();
        assert_eq!(response.status(), StatusCode::BAD_REQUEST);

        let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        let json: serde_json::Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(json["error"]["code"], "validation_failed");
        assert_eq!(
            json["error"]["details"]["fields"][0]["field"],
            "countryCode"
        );
        assert_eq!(
            json["error"]["details"]["fields"][0]["code"],
            "invalid_format"
        );
    }

    #[tokio::test]
    async fn property_has_active_units_carries_the_count_in_details() {
        let response = ApiError::PropertyHasActiveUnits {
            active_unit_count: 5,
        }
        .into_response();
        let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        let json: serde_json::Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(json["error"]["details"]["activeUnitCount"], 5);
    }

    #[tokio::test]
    async fn errors_without_details_omit_the_details_key() {
        let response = ApiError::NotFound.into_response();
        let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        let json: serde_json::Value = serde_json::from_slice(&body).unwrap();
        assert!(json["error"].get("details").is_none());
    }

    #[tokio::test]
    async fn every_authentication_failure_maps_to_401_with_a_stable_code() {
        for (err, expected_code) in [
            (ApiError::InvalidCredentials, "invalid_credentials"),
            (ApiError::AuthenticationRequired, "authentication_required"),
            (ApiError::SessionExpired, "session_expired"),
        ] {
            let response = err.into_response();
            assert_eq!(response.status(), StatusCode::UNAUTHORIZED);

            let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
            let json: serde_json::Value = serde_json::from_slice(&body).unwrap();
            assert_eq!(json["error"]["code"], expected_code);
        }
    }

    #[tokio::test]
    async fn invalid_request_maps_to_400() {
        let response = ApiError::InvalidRequest.into_response();
        assert_eq!(response.status(), StatusCode::BAD_REQUEST);

        let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        let json: serde_json::Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(json["error"]["code"], "invalid_request");
    }

    #[tokio::test]
    async fn app_json_rejects_malformed_bodies_with_the_stable_error_shape() {
        use axum::body::Body;
        use axum::http::{header, Request};
        use axum::routing::post;
        use axum::Router;
        use tower::ServiceExt;

        #[derive(serde::Deserialize)]
        struct Body_ {
            #[allow(dead_code)]
            email: String,
        }

        async fn handler(AppJson(_body): AppJson<Body_>) -> StatusCode {
            StatusCode::OK
        }

        let app = Router::new().route("/echo", post(handler));
        let response = app
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/echo")
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from("not valid json"))
                    .unwrap(),
            )
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
        let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        let json: serde_json::Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(json["error"]["code"], "invalid_request");
    }

    #[tokio::test]
    async fn app_path_rejects_a_malformed_id_with_the_stable_error_shape() {
        use axum::body::Body;
        use axum::routing::get;
        use axum::Router;
        use tower::ServiceExt;
        use uuid::Uuid;

        async fn handler(AppPath(_id): AppPath<Uuid>) -> StatusCode {
            StatusCode::OK
        }

        let app = Router::new().route("/things/:id", get(handler));
        let response = app
            .oneshot(
                Request::builder()
                    .uri("/things/not-a-uuid")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
        let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        let json: serde_json::Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(json["error"]["code"], "invalid_request");
    }
}
