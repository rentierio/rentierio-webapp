//! Rental contract HTTP handlers:
//!
//! ```text
//! GET    /rental-contracts
//! POST   /rental-contracts
//! GET    /rental-contracts/:contract_id
//! PATCH  /rental-contracts/:contract_id
//! POST   /rental-contracts/:contract_id/cancel
//! POST   /rental-contracts/:contract_id/terminate
//! POST   /rental-contracts/:contract_id/pending-ends-on-change
//! DELETE /rental-contracts/:contract_id/pending-ends-on-change
//! POST   /rental-contracts/:contract_id/pending-payment-due-day-change
//! DELETE /rental-contracts/:contract_id/pending-payment-due-day-change
//! GET    /units/:unit_id/rental-contracts
//! ```
//!
//! [`ContractSummary`] is the one response shape shared by every read
//! endpoint here (list, detail, and the person-detail endpoint in
//! `crate::people::routes`) — see its doc comment.
//!
//! The last four routes are the narrow exception to "a signed contract's
//! terms can't change" (see CLAUDE.md's "People and rental contracts"
//! section): `endsOn`/`paymentDueDay` can be *proposed* as a pending,
//! single-slot change per field, shown on the contract but not yet real,
//! until a future amendment-generation feature applies it.
//! `monthlyRentAmountMinor` needs no such route — it already has one via
//! the `rent`-category recurring charge.

use axum::extract::{Query, State};
use axum::http::StatusCode;
use axum::Json;
use chrono::{DateTime, NaiveDate, Utc};
use domain::person::{NewPerson, NewPersonAddress, PersonStatus};
use domain::rental_contract::{
    ContractPartyRole, ContractStatus, ContractTemporalState, NewContractParty, NewRentalContract,
    PartyPersonRef, ProposedEndsOnChange, ProposedPaymentDueDayChange,
};
use domain::validation::FieldError;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::auth::context::AuthContext;
use crate::error::{ApiError, AppJson, AppPath};
use crate::state::AppState;

fn map_db_error(context: &'static str, err: db::Error) -> ApiError {
    tracing::error!(error = %err, context, "database error");
    ApiError::ServiceUnavailable
}

// ---------------------------------------------------------------------
// Shared request payloads
// ---------------------------------------------------------------------

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PersonAddressInput {
    pub street: String,
    pub house_number: String,
    pub address_line_2: Option<String>,
    pub city: String,
    pub postal_code: String,
    pub country_code: String,
}

impl From<&PersonAddressInput> for NewPersonAddress {
    fn from(input: &PersonAddressInput) -> Self {
        NewPersonAddress {
            street: input.street.clone(),
            house_number: input.house_number.clone(),
            address_line_2: input.address_line_2.clone(),
            city: input.city.clone(),
            postal_code: input.postal_code.clone(),
            country_code: input.country_code.clone(),
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PersonInput {
    pub first_name: String,
    pub last_name: String,
    pub email: Option<String>,
    pub phone: Option<String>,
    pub date_of_birth: Option<NaiveDate>,
    pub address: Option<PersonAddressInput>,
    pub note: Option<String>,
}

impl From<&PersonInput> for NewPerson {
    fn from(input: &PersonInput) -> Self {
        NewPerson {
            first_name: input.first_name.clone(),
            last_name: input.last_name.clone(),
            email: input.email.clone(),
            phone: input.phone.clone(),
            date_of_birth: input.date_of_birth,
            address: input.address.as_ref().map(NewPersonAddress::from),
            note: input.note.clone(),
        }
    }
}

/// One contract party as submitted by the wizard's final step — either a
/// reference to an existing person, or a brand-new person's full fields to
/// create alongside the contract. See CLAUDE.md's contract-creation
/// request shape.
///
/// `rename_all` on the enum itself only renames the `type` tag values
/// (`"existing"`/`"new"`) — it does NOT camelCase the fields of a struct
/// variant, so each variant needs its own `rename_all` for `personId`/
/// `isPrimaryContact` to actually be recognized; omitting it silently
/// produces "missing field" deserialization errors instead.
#[derive(Debug, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum PartyInput {
    #[serde(rename_all = "camelCase")]
    Existing {
        person_id: Uuid,
        is_primary_contact: bool,
    },
    #[serde(rename_all = "camelCase")]
    New {
        person: Box<PersonInput>,
        is_primary_contact: bool,
    },
}

impl PartyInput {
    fn is_primary_contact(&self) -> bool {
        match self {
            PartyInput::Existing {
                is_primary_contact, ..
            } => *is_primary_contact,
            PartyInput::New {
                is_primary_contact, ..
            } => *is_primary_contact,
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContractInput {
    pub unit_id: Uuid,
    pub contract_number: Option<String>,
    pub starts_on: NaiveDate,
    pub ends_on: Option<NaiveDate>,
    pub monthly_rent_amount_minor: i64,
    pub currency_code: String,
    pub payment_due_day: i32,
    pub required_deposit_amount_minor: i64,
    pub note: Option<String>,
}

impl From<&ContractInput> for NewRentalContract {
    fn from(input: &ContractInput) -> Self {
        NewRentalContract {
            unit_id: input.unit_id,
            contract_number: input.contract_number.clone(),
            starts_on: input.starts_on,
            ends_on: input.ends_on,
            monthly_rent_amount_minor: input.monthly_rent_amount_minor,
            currency_code: input.currency_code.clone(),
            payment_due_day: input.payment_due_day,
            required_deposit_amount_minor: input.required_deposit_amount_minor,
            note: input.note.clone(),
        }
    }
}

// ---------------------------------------------------------------------
// Shared response payloads
// ---------------------------------------------------------------------

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PartySummary {
    pub person_id: Uuid,
    pub first_name: String,
    pub last_name: String,
    pub role: ContractPartyRole,
    pub is_primary_contact: bool,
    pub person_status: PersonStatus,
}

impl From<db::rental_contracts::PartyWithPerson> for PartySummary {
    fn from(row: db::rental_contracts::PartyWithPerson) -> Self {
        PartySummary {
            person_id: row.person_id,
            first_name: row.first_name,
            last_name: row.last_name,
            role: row
                .role
                .parse()
                .expect("role column always holds a value the CHECK constraint allows"),
            is_primary_contact: row.is_primary_contact,
            person_status: row
                .person_status
                .parse()
                .expect("status column always holds a value the CHECK constraint allows"),
        }
    }
}

/// The one contract-summary shape shared by every read endpoint: the list
/// (`GET /rental-contracts`), a single unit's history (`GET
/// /units/:unit_id/rental-contracts`), detail (`GET
/// /rental-contracts/:contract_id`), and embedded in a person's detail
/// (`crate::people::routes::PersonDetailResponse`). `temporal_state` is
/// derived fresh on every read (see
/// `domain::rental_contract::derive_temporal_state`) — it is never stored.
/// A confirmed contract's single pending `endsOn` proposal — not yet real,
/// see the module doc comment. `None` on `ContractSummary` means no change
/// is currently proposed; `endsOn: None` *within* this struct means the
/// proposal itself is to make the contract indefinite.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PendingEndsOnChangeResponse {
    pub ends_on: Option<NaiveDate>,
    pub note: String,
    pub proposed_at: DateTime<Utc>,
}

/// A confirmed contract's single pending `paymentDueDay` proposal — see
/// [`PendingEndsOnChangeResponse`]'s doc comment.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PendingPaymentDueDayChangeResponse {
    pub payment_due_day: i32,
    pub note: String,
    pub proposed_at: DateTime<Utc>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ContractSummary {
    pub id: Uuid,
    pub property_id: Uuid,
    pub property_name: String,
    pub unit_id: Uuid,
    pub unit_name: String,
    pub contract_number: Option<String>,
    pub status: ContractStatus,
    pub temporal_state: ContractTemporalState,
    pub starts_on: NaiveDate,
    pub ends_on: Option<NaiveDate>,
    pub terminated_on: Option<NaiveDate>,
    pub monthly_rent_amount_minor: i64,
    pub currency_code: String,
    pub payment_due_day: i32,
    pub required_deposit_amount_minor: i64,
    pub note: Option<String>,
    pub pending_ends_on_change: Option<PendingEndsOnChangeResponse>,
    pub pending_payment_due_day_change: Option<PendingPaymentDueDayChangeResponse>,
    pub parties: Vec<PartySummary>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

pub fn build_contract_summary(
    contract: db::rental_contracts::ContractWithLocation,
    parties: Vec<db::rental_contracts::PartyWithPerson>,
    today: NaiveDate,
) -> ContractSummary {
    let status: ContractStatus = contract
        .status
        .parse()
        .expect("status column always holds a value the CHECK constraint allows");
    let temporal_state = domain::rental_contract::derive_temporal_state(
        status,
        contract.starts_on,
        contract.ends_on,
        today,
    );
    let pending_ends_on_change = if contract.pending_ends_on_is_set {
        Some(PendingEndsOnChangeResponse {
            ends_on: contract.pending_ends_on,
            note: contract
                .pending_ends_on_note
                .expect("pending_ends_on_is_set implies pending_ends_on_note is set"),
            proposed_at: contract
                .pending_ends_on_proposed_at
                .expect("pending_ends_on_is_set implies pending_ends_on_proposed_at is set"),
        })
    } else {
        None
    };
    let pending_payment_due_day_change = contract.pending_payment_due_day.map(|payment_due_day| {
        PendingPaymentDueDayChangeResponse {
            payment_due_day,
            note: contract
                .pending_payment_due_day_note
                .expect("pending_payment_due_day implies pending_payment_due_day_note is set"),
            proposed_at: contract.pending_payment_due_day_proposed_at.expect(
                "pending_payment_due_day implies pending_payment_due_day_proposed_at is set",
            ),
        }
    });
    ContractSummary {
        id: contract.id,
        property_id: contract.property_id,
        property_name: contract.property_name,
        unit_id: contract.unit_id,
        unit_name: contract.unit_name,
        contract_number: contract.contract_number,
        status,
        temporal_state,
        starts_on: contract.starts_on,
        ends_on: contract.ends_on,
        terminated_on: contract.terminated_on,
        monthly_rent_amount_minor: contract.monthly_rent_amount_minor,
        currency_code: contract.currency_code,
        payment_due_day: contract.payment_due_day,
        required_deposit_amount_minor: contract.required_deposit_amount_minor,
        note: contract.note,
        pending_ends_on_change,
        pending_payment_due_day_change,
        parties: parties.into_iter().map(PartySummary::from).collect(),
        created_at: contract.created_at,
        updated_at: contract.updated_at,
    }
}

/// Builds a [`ContractSummary`] for every row in `contracts` using exactly
/// one extra query for all of their parties combined — see
/// `db::rental_contracts::list_parties_with_person_for_contracts`'s doc
/// comment for why this matters.
async fn build_contract_summaries(
    state: &AppState,
    workspace_id: Uuid,
    contracts: Vec<db::rental_contracts::ContractWithLocation>,
) -> Result<Vec<ContractSummary>, ApiError> {
    let contract_ids: Vec<Uuid> = contracts.iter().map(|c| c.id).collect();
    let all_parties = db::rental_contracts::list_parties_with_person_for_contracts(
        &state.db_pool,
        &contract_ids,
        workspace_id,
    )
    .await
    .map_err(|err| map_db_error("listing contract parties", err))?;

    let today = Utc::now().date_naive();
    Ok(contracts
        .into_iter()
        .map(|contract| {
            let parties = all_parties
                .iter()
                .filter(|p| p.contract_id == contract.id)
                .cloned()
                .collect();
            build_contract_summary(contract, parties, today)
        })
        .collect())
}

// ---------------------------------------------------------------------
// GET /rental-contracts
// ---------------------------------------------------------------------

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ListContractsQuery {
    #[serde(default)]
    pub filter: Option<String>,
}

fn parse_filter(raw: Option<&str>) -> Result<db::rental_contracts::ContractListFilter, ApiError> {
    use db::rental_contracts::ContractListFilter;
    match raw.unwrap_or("all") {
        "all" => Ok(ContractListFilter::All),
        "current" => Ok(ContractListFilter::Current),
        "upcoming" => Ok(ContractListFilter::Upcoming),
        "historical" => Ok(ContractListFilter::Historical),
        "cancelled" => Ok(ContractListFilter::Cancelled),
        _ => Err(ApiError::ValidationFailed(vec![FieldError::new(
            "filter",
            "invalid_choice",
            "filter must be one of: all, current, upcoming, historical, cancelled.",
        )])),
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ContractListResponse {
    pub contracts: Vec<ContractSummary>,
}

pub async fn list_contracts(
    State(state): State<AppState>,
    ctx: AuthContext,
    Query(query): Query<ListContractsQuery>,
) -> Result<Json<ContractListResponse>, ApiError> {
    let filter = parse_filter(query.filter.as_deref())?;
    let rows = db::rental_contracts::list_for_workspace(&state.db_pool, ctx.workspace_id, filter)
        .await
        .map_err(|err| map_db_error("listing rental contracts", err))?;
    let contracts = build_contract_summaries(&state, ctx.workspace_id, rows).await?;
    Ok(Json(ContractListResponse { contracts }))
}

// ---------------------------------------------------------------------
// GET /units/:unit_id/rental-contracts
// ---------------------------------------------------------------------

pub async fn list_contracts_for_unit(
    State(state): State<AppState>,
    ctx: AuthContext,
    AppPath(unit_id): AppPath<Uuid>,
) -> Result<Json<ContractListResponse>, ApiError> {
    // Resolve the unit through a workspace-scoped lookup first, so a unit
    // id from another workspace can never be used to enumerate that
    // workspace's contracts.
    db::units::find_by_id_and_workspace(&state.db_pool, unit_id, ctx.workspace_id)
        .await
        .map_err(|err| map_db_error("loading unit for contract listing", err))?
        .ok_or(ApiError::UnitNotFound)?;

    let rows = db::rental_contracts::list_for_unit(&state.db_pool, unit_id, ctx.workspace_id)
        .await
        .map_err(|err| map_db_error("listing rental contracts for unit", err))?;
    let contracts = build_contract_summaries(&state, ctx.workspace_id, rows).await?;
    Ok(Json(ContractListResponse { contracts }))
}

// ---------------------------------------------------------------------
// POST /rental-contracts
// ---------------------------------------------------------------------

// Deliberately NOT `#[serde(flatten)]`-ing a shared `ContractInput` into
// this struct: serde's flatten support is documented not to mix reliably
// with an internally tagged enum elsewhere in the same struct (`parties`'s
// `PartyInput` uses `#[serde(tag = "type")]`) — flattening here silently
// produced spurious "missing field" deserialization errors during testing.
// The field list below is intentionally the same shape as `ContractInput`,
// duplicated rather than shared, to keep the wire format flat as CLAUDE.md
// specifies (`unitId`/`startsOn`/... as siblings of `parties`, not nested
// under a `contract` key).
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateContractRequest {
    pub unit_id: Uuid,
    pub contract_number: Option<String>,
    pub starts_on: NaiveDate,
    pub ends_on: Option<NaiveDate>,
    pub monthly_rent_amount_minor: i64,
    pub currency_code: String,
    pub payment_due_day: i32,
    pub required_deposit_amount_minor: i64,
    pub note: Option<String>,
    pub parties: Vec<PartyInput>,
}

impl From<&CreateContractRequest> for NewRentalContract {
    fn from(input: &CreateContractRequest) -> Self {
        NewRentalContract {
            unit_id: input.unit_id,
            contract_number: input.contract_number.clone(),
            starts_on: input.starts_on,
            ends_on: input.ends_on,
            monthly_rent_amount_minor: input.monthly_rent_amount_minor,
            currency_code: input.currency_code.clone(),
            payment_due_day: input.payment_due_day,
            required_deposit_amount_minor: input.required_deposit_amount_minor,
            note: input.note.clone(),
        }
    }
}

fn prefix_person_errors(index: usize, errors: Vec<FieldError>) -> Vec<FieldError> {
    errors
        .into_iter()
        .map(|e| {
            FieldError::new(
                format!("parties[{index}].person.{}", e.field),
                e.code,
                e.message,
            )
        })
        .collect()
}

/// Validates the complete payload, then persists the contract, every new
/// inline person, and every party row in one atomic transaction (see
/// `db::rental_contracts::create_with_parties`). Nothing here is written
/// to the database until the whole request has been validated.
pub async fn create_contract(
    State(state): State<AppState>,
    ctx: AuthContext,
    AppJson(body): AppJson<CreateContractRequest>,
) -> Result<(StatusCode, Json<ContractSummary>), ApiError> {
    let mut field_errors: Vec<FieldError> = Vec::new();

    let validated_contract =
        match domain::rental_contract::validate_new_rental_contract(NewRentalContract::from(&body))
        {
            Ok(contract) => Some(contract),
            Err(errors) => {
                field_errors.extend(errors);
                None
            }
        };

    let party_refs: Vec<NewContractParty> = body
        .parties
        .iter()
        .enumerate()
        .map(|(index, party)| NewContractParty {
            person_ref: match party {
                PartyInput::Existing { person_id, .. } => PartyPersonRef::Existing(*person_id),
                PartyInput::New { .. } => PartyPersonRef::New(index),
            },
            is_primary_contact: party.is_primary_contact(),
        })
        .collect();

    if let Err(errors) = domain::rental_contract::validate_contract_parties(&party_refs) {
        return Err(ApiError::InvalidContractParties(errors));
    }

    let mut validated_new_people: Vec<Option<domain::person::ValidatedPerson>> =
        Vec::with_capacity(body.parties.len());
    for (index, party) in body.parties.iter().enumerate() {
        match party {
            PartyInput::Existing { .. } => validated_new_people.push(None),
            PartyInput::New { person, .. } => {
                match domain::person::validate_new_person(NewPerson::from(person.as_ref())) {
                    Ok(validated) => validated_new_people.push(Some(validated)),
                    Err(errors) => {
                        field_errors.extend(prefix_person_errors(index, errors));
                        validated_new_people.push(None);
                    }
                }
            }
        }
    }

    if !field_errors.is_empty() {
        return Err(ApiError::ValidationFailed(field_errors));
    }

    let validated_contract = validated_contract.expect("validated above: field_errors is empty");

    let db_parties: Vec<db::rental_contracts::PartyInput> = body
        .parties
        .iter()
        .zip(validated_new_people)
        .map(|(party, validated_new_person)| {
            let person = match party {
                PartyInput::Existing { person_id, .. } => {
                    db::rental_contracts::PartyPersonInput::Existing(*person_id)
                }
                PartyInput::New { .. } => db::rental_contracts::PartyPersonInput::New(Box::new(
                    validated_new_person.expect("validated above: field_errors is empty"),
                )),
            };
            db::rental_contracts::PartyInput {
                person,
                is_primary_contact: party.is_primary_contact(),
            }
        })
        .collect();

    let (contract, parties) = db::rental_contracts::create_with_parties(
        &state.db_pool,
        ctx.workspace_id,
        &validated_contract,
        &db_parties,
    )
    .await
    .map_err(map_create_contract_error)?;

    let detail = db::rental_contracts::find_by_id_and_workspace(
        &state.db_pool,
        contract.id,
        ctx.workspace_id,
    )
    .await
    .map_err(|err| map_db_error("loading created contract", err))?
    .expect("just-created contract must be found in its own workspace");

    Ok((
        StatusCode::CREATED,
        Json(build_contract_summary(
            detail,
            parties,
            Utc::now().date_naive(),
        )),
    ))
}

fn map_create_contract_error(err: db::rental_contracts::CreateContractError) -> ApiError {
    use db::rental_contracts::CreateContractError;
    match err {
        CreateContractError::UnitNotFound => ApiError::UnitNotFound,
        CreateContractError::UnitArchived => ApiError::UnitArchived,
        CreateContractError::PropertyArchived => ApiError::PropertyArchived,
        CreateContractError::PersonNotFound { .. } => ApiError::PersonNotFound,
        CreateContractError::PersonArchived { .. } => ApiError::PersonArchived,
        CreateContractError::PeriodConflict => ApiError::ContractPeriodConflict,
        CreateContractError::InvalidParties => {
            ApiError::InvalidContractParties(vec![FieldError::new(
                "parties",
                "invalid",
                "The party list is invalid.",
            )])
        }
        CreateContractError::Database(err) => map_db_error("creating rental contract", err),
    }
}

// ---------------------------------------------------------------------
// GET /rental-contracts/:contract_id
// ---------------------------------------------------------------------

pub async fn get_contract(
    State(state): State<AppState>,
    ctx: AuthContext,
    AppPath(contract_id): AppPath<Uuid>,
) -> Result<Json<ContractSummary>, ApiError> {
    let contract = db::rental_contracts::find_by_id_and_workspace(
        &state.db_pool,
        contract_id,
        ctx.workspace_id,
    )
    .await
    .map_err(|err| map_db_error("loading rental contract", err))?
    .ok_or(ApiError::ContractNotFound)?;

    let parties = db::rental_contracts::list_parties_with_person_for_contracts(
        &state.db_pool,
        &[contract.id],
        ctx.workspace_id,
    )
    .await
    .map_err(|err| map_db_error("loading rental contract parties", err))?;

    Ok(Json(build_contract_summary(
        contract,
        parties,
        Utc::now().date_naive(),
    )))
}

// ---------------------------------------------------------------------
// PATCH /rental-contracts/:contract_id
// ---------------------------------------------------------------------

/// Updates a confirmed contract's own metadata and financial terms.
/// Reassigning parties is out of scope for this first implementation (see
/// CLAUDE.md) — use a new contract if the tenants themselves change.
pub async fn update_contract(
    State(state): State<AppState>,
    ctx: AuthContext,
    AppPath(contract_id): AppPath<Uuid>,
    AppJson(body): AppJson<ContractInput>,
) -> Result<Json<ContractSummary>, ApiError> {
    let validated =
        domain::rental_contract::validate_new_rental_contract(NewRentalContract::from(&body))
            .map_err(ApiError::ValidationFailed)?;

    let updated =
        db::rental_contracts::update(&state.db_pool, contract_id, ctx.workspace_id, &validated)
            .await
            .map_err(|err| match err {
                db::rental_contracts::UpdateContractError::InvalidTransition => {
                    ApiError::InvalidContractTransition
                }
                db::rental_contracts::UpdateContractError::UnitArchived => ApiError::UnitArchived,
                db::rental_contracts::UpdateContractError::PropertyArchived => {
                    ApiError::PropertyArchived
                }
                db::rental_contracts::UpdateContractError::UnitMismatch => {
                    ApiError::ValidationFailed(vec![FieldError::new(
                        "unitId",
                        "immutable",
                        "unitId cannot be changed once a contract is created.",
                    )])
                }
                db::rental_contracts::UpdateContractError::PeriodConflict => {
                    ApiError::ContractPeriodConflict
                }
                db::rental_contracts::UpdateContractError::CurrencyLockedByDepositLedger => {
                    ApiError::ValidationFailed(vec![FieldError::new(
                        "currencyCode",
                        "immutable_after_deposit",
                        "currencyCode cannot be changed after a deposit movement exists.",
                    )])
                }
                db::rental_contracts::UpdateContractError::CurrencyLockedByAdjustments => {
                    ApiError::ValidationFailed(vec![FieldError::new(
                        "currencyCode",
                        "immutable_after_adjustment",
                        "currencyCode cannot be changed after an adjustment has been recorded.",
                    )])
                }
                db::rental_contracts::UpdateContractError::TermsLocked(errors) => {
                    ApiError::ValidationFailed(errors)
                }
                db::rental_contracts::UpdateContractError::Database(err) => {
                    map_db_error("updating rental contract", err)
                }
            })?
            .ok_or(ApiError::ContractNotFound)?;

    let detail = db::rental_contracts::find_by_id_and_workspace(
        &state.db_pool,
        updated.id,
        ctx.workspace_id,
    )
    .await
    .map_err(|err| map_db_error("loading updated contract", err))?
    .expect("just-updated contract must be found in its own workspace");
    let parties = db::rental_contracts::list_parties_with_person_for_contracts(
        &state.db_pool,
        &[updated.id],
        ctx.workspace_id,
    )
    .await
    .map_err(|err| map_db_error("loading rental contract parties", err))?;

    Ok(Json(build_contract_summary(
        detail,
        parties,
        Utc::now().date_naive(),
    )))
}

// ---------------------------------------------------------------------
// POST /rental-contracts/:contract_id/cancel
// ---------------------------------------------------------------------

/// Idempotent: cancelling an already-cancelled contract returns its
/// current (still cancelled) state. A terminated contract cannot be
/// cancelled.
pub async fn cancel_contract(
    State(state): State<AppState>,
    ctx: AuthContext,
    AppPath(contract_id): AppPath<Uuid>,
) -> Result<Json<ContractSummary>, ApiError> {
    let cancelled = db::rental_contracts::cancel(&state.db_pool, contract_id, ctx.workspace_id)
        .await
        .map_err(|err| match err {
            db::rental_contracts::CancelContractError::InvalidTransition => {
                ApiError::InvalidContractTransition
            }
            db::rental_contracts::CancelContractError::DepositBalanceNotCleared => {
                ApiError::ContractHasHeldDeposit
            }
            db::rental_contracts::CancelContractError::Database(err) => {
                map_db_error("cancelling rental contract", err)
            }
        })?
        .ok_or(ApiError::ContractNotFound)?;

    let detail = db::rental_contracts::find_by_id_and_workspace(
        &state.db_pool,
        cancelled.id,
        ctx.workspace_id,
    )
    .await
    .map_err(|err| map_db_error("loading cancelled contract", err))?
    .expect("just-cancelled contract must be found in its own workspace");
    let parties = db::rental_contracts::list_parties_with_person_for_contracts(
        &state.db_pool,
        &[cancelled.id],
        ctx.workspace_id,
    )
    .await
    .map_err(|err| map_db_error("loading rental contract parties", err))?;

    Ok(Json(build_contract_summary(
        detail,
        parties,
        Utc::now().date_naive(),
    )))
}

// ---------------------------------------------------------------------
// POST /rental-contracts/:contract_id/terminate
// ---------------------------------------------------------------------

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TerminateContractRequest {
    pub terminated_on: NaiveDate,
}

/// Only a confirmed contract can be terminated. The originally planned
/// `endsOn` is preserved for history; `terminatedOn` becomes the
/// effective end of occupancy.
pub async fn terminate_contract(
    State(state): State<AppState>,
    ctx: AuthContext,
    AppPath(contract_id): AppPath<Uuid>,
    AppJson(body): AppJson<TerminateContractRequest>,
) -> Result<Json<ContractSummary>, ApiError> {
    let terminated = db::rental_contracts::terminate(
        &state.db_pool,
        contract_id,
        ctx.workspace_id,
        body.terminated_on,
    )
    .await
    .map_err(|err| match err {
        db::rental_contracts::TerminateContractError::InvalidTransition => {
            ApiError::InvalidContractTransition
        }
        db::rental_contracts::TerminateContractError::Validation(errors) => {
            ApiError::ValidationFailed(errors)
        }
        db::rental_contracts::TerminateContractError::Database(err) => {
            map_db_error("terminating rental contract", err)
        }
    })?
    .ok_or(ApiError::ContractNotFound)?;

    let detail = db::rental_contracts::find_by_id_and_workspace(
        &state.db_pool,
        terminated.id,
        ctx.workspace_id,
    )
    .await
    .map_err(|err| map_db_error("loading terminated contract", err))?
    .expect("just-terminated contract must be found in its own workspace");
    let parties = db::rental_contracts::list_parties_with_person_for_contracts(
        &state.db_pool,
        &[terminated.id],
        ctx.workspace_id,
    )
    .await
    .map_err(|err| map_db_error("loading rental contract parties", err))?;

    Ok(Json(build_contract_summary(
        detail,
        parties,
        Utc::now().date_naive(),
    )))
}

/// Reloads a contract's full detail (with location and parties) and
/// rebuilds its [`ContractSummary`] — the shared tail every mutation below
/// needs, mirroring [`update_contract`]/[`cancel_contract`]/
/// [`terminate_contract`]'s own inlined version of the same sequence.
async fn reload_contract_summary(
    state: &AppState,
    contract_id: Uuid,
    workspace_id: Uuid,
) -> Result<Json<ContractSummary>, ApiError> {
    let detail =
        db::rental_contracts::find_by_id_and_workspace(&state.db_pool, contract_id, workspace_id)
            .await
            .map_err(|err| map_db_error("loading rental contract", err))?
            .expect("just-mutated contract must be found in its own workspace");
    let parties = db::rental_contracts::list_parties_with_person_for_contracts(
        &state.db_pool,
        &[contract_id],
        workspace_id,
    )
    .await
    .map_err(|err| map_db_error("loading rental contract parties", err))?;

    Ok(Json(build_contract_summary(
        detail,
        parties,
        Utc::now().date_naive(),
    )))
}

// ---------------------------------------------------------------------
// POST/DELETE /rental-contracts/:contract_id/pending-ends-on-change
// ---------------------------------------------------------------------

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProposeEndsOnChangeRequest {
    pub ends_on: Option<NaiveDate>,
    pub note: String,
}

/// Proposes (or replaces) the contract's single pending `endsOn` change —
/// see the module doc comment. Needs the contract's *current* `startsOn`/
/// `endsOn` to validate against, so it loads the contract first, the same
/// as [`update_contract`].
pub async fn propose_ends_on_change(
    State(state): State<AppState>,
    ctx: AuthContext,
    AppPath(contract_id): AppPath<Uuid>,
    AppJson(body): AppJson<ProposeEndsOnChangeRequest>,
) -> Result<Json<ContractSummary>, ApiError> {
    let current = db::rental_contracts::find_by_id_and_workspace(
        &state.db_pool,
        contract_id,
        ctx.workspace_id,
    )
    .await
    .map_err(|err| map_db_error("loading rental contract for pending ends_on change", err))?
    .ok_or(ApiError::ContractNotFound)?;

    let validated = domain::rental_contract::validate_proposed_ends_on_change(
        current.starts_on,
        current.ends_on,
        ProposedEndsOnChange {
            ends_on: body.ends_on,
            note: body.note,
        },
    )
    .map_err(ApiError::ValidationFailed)?;

    let updated = db::rental_contracts::propose_ends_on_change(
        &state.db_pool,
        contract_id,
        ctx.workspace_id,
        &validated,
    )
    .await
    .map_err(|err| match err {
        db::rental_contracts::ProposeTermChangeError::InvalidTransition => {
            ApiError::InvalidContractTransition
        }
        db::rental_contracts::ProposeTermChangeError::Database(err) => {
            map_db_error("proposing ends_on change", err)
        }
    })?
    .ok_or(ApiError::ContractNotFound)?;

    reload_contract_summary(&state, updated.id, ctx.workspace_id).await
}

/// Cancels the contract's pending `endsOn` change outright — clears the
/// slot back to "no pending change".
pub async fn cancel_pending_ends_on_change(
    State(state): State<AppState>,
    ctx: AuthContext,
    AppPath(contract_id): AppPath<Uuid>,
) -> Result<Json<ContractSummary>, ApiError> {
    let updated = db::rental_contracts::cancel_pending_ends_on_change(
        &state.db_pool,
        contract_id,
        ctx.workspace_id,
    )
    .await
    .map_err(|err| match err {
        db::rental_contracts::CancelTermChangeError::InvalidTransition => {
            ApiError::InvalidContractTransition
        }
        db::rental_contracts::CancelTermChangeError::Database(err) => {
            map_db_error("cancelling pending ends_on change", err)
        }
    })?
    .ok_or(ApiError::ContractNotFound)?;

    reload_contract_summary(&state, updated.id, ctx.workspace_id).await
}

// ---------------------------------------------------------------------
// POST/DELETE /rental-contracts/:contract_id/pending-payment-due-day-change
// ---------------------------------------------------------------------

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProposePaymentDueDayChangeRequest {
    pub payment_due_day: i32,
    pub note: String,
}

/// Proposes (or replaces) the contract's single pending `paymentDueDay`
/// change — see [`propose_ends_on_change`]'s doc comment for the shared
/// reasoning.
pub async fn propose_payment_due_day_change(
    State(state): State<AppState>,
    ctx: AuthContext,
    AppPath(contract_id): AppPath<Uuid>,
    AppJson(body): AppJson<ProposePaymentDueDayChangeRequest>,
) -> Result<Json<ContractSummary>, ApiError> {
    let current = db::rental_contracts::find_by_id_and_workspace(
        &state.db_pool,
        contract_id,
        ctx.workspace_id,
    )
    .await
    .map_err(|err| {
        map_db_error(
            "loading rental contract for pending payment_due_day change",
            err,
        )
    })?
    .ok_or(ApiError::ContractNotFound)?;

    let validated = domain::rental_contract::validate_proposed_payment_due_day_change(
        current.payment_due_day,
        ProposedPaymentDueDayChange {
            payment_due_day: body.payment_due_day,
            note: body.note,
        },
    )
    .map_err(ApiError::ValidationFailed)?;

    let updated = db::rental_contracts::propose_payment_due_day_change(
        &state.db_pool,
        contract_id,
        ctx.workspace_id,
        &validated,
    )
    .await
    .map_err(|err| match err {
        db::rental_contracts::ProposeTermChangeError::InvalidTransition => {
            ApiError::InvalidContractTransition
        }
        db::rental_contracts::ProposeTermChangeError::Database(err) => {
            map_db_error("proposing payment_due_day change", err)
        }
    })?
    .ok_or(ApiError::ContractNotFound)?;

    reload_contract_summary(&state, updated.id, ctx.workspace_id).await
}

/// Cancels the contract's pending `paymentDueDay` change — see
/// [`cancel_pending_ends_on_change`]'s doc comment for the shared
/// reasoning.
pub async fn cancel_pending_payment_due_day_change(
    State(state): State<AppState>,
    ctx: AuthContext,
    AppPath(contract_id): AppPath<Uuid>,
) -> Result<Json<ContractSummary>, ApiError> {
    let updated = db::rental_contracts::cancel_pending_payment_due_day_change(
        &state.db_pool,
        contract_id,
        ctx.workspace_id,
    )
    .await
    .map_err(|err| match err {
        db::rental_contracts::CancelTermChangeError::InvalidTransition => {
            ApiError::InvalidContractTransition
        }
        db::rental_contracts::CancelTermChangeError::Database(err) => {
            map_db_error("cancelling pending payment_due_day change", err)
        }
    })?
    .ok_or(ApiError::ContractNotFound)?;

    reload_contract_summary(&state, updated.id, ctx.workspace_id).await
}
