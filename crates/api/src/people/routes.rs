//! Person HTTP handlers:
//!
//! ```text
//! GET    /people
//! POST   /people
//! GET    /people/:person_id
//! PATCH  /people/:person_id
//! POST   /people/:person_id/archive
//! ```

use axum::extract::{Query, State};
use axum::http::StatusCode;
use axum::Json;
use chrono::{DateTime, NaiveDate, Utc};
use domain::person::{NewPerson, PersonStatus};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::auth::context::AuthContext;
use crate::error::{ApiError, AppJson, AppPath};
use crate::rental_contracts::routes::{build_contract_summary, ContractSummary, PersonInput};
use crate::state::AppState;

fn map_db_error(context: &'static str, err: db::Error) -> ApiError {
    tracing::error!(error = %err, context, "database error");
    ApiError::ServiceUnavailable
}

// ---------------------------------------------------------------------
// Response payloads
// ---------------------------------------------------------------------

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PersonSummary {
    pub id: Uuid,
    pub first_name: String,
    pub last_name: String,
    pub email: Option<String>,
    pub phone: Option<String>,
    pub status: PersonStatus,
    /// The unit this person is a tenant of *today*, if any — never
    /// includes date of birth or the full permanent address, which the
    /// list view deliberately omits (see CLAUDE.md's "People list page").
    pub current_property_name: Option<String>,
    pub current_unit_name: Option<String>,
    /// How many *other* units this person currently occupies beyond
    /// `current_property_name`/`current_unit_name`, e.g. an apartment and a
    /// separately rented garage — always `0` when the person has zero or
    /// one current unit. Kept as a count rather than a list because the
    /// people list only ever shows one line per person.
    pub additional_current_units_count: i64,
}

fn parse_status(status: &str) -> Result<PersonStatus, ()> {
    status.parse().map_err(|_| ())
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PersonAddressResponse {
    pub street: String,
    pub house_number: String,
    pub address_line_2: Option<String>,
    pub city: String,
    pub postal_code: String,
    pub country_code: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PersonDetailResponse {
    pub id: Uuid,
    pub first_name: String,
    pub last_name: String,
    pub email: Option<String>,
    pub phone: Option<String>,
    pub date_of_birth: Option<NaiveDate>,
    pub address: Option<PersonAddressResponse>,
    pub note: Option<String>,
    pub status: PersonStatus,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub contracts: Vec<ContractSummary>,
}

fn build_person_detail(
    person: db::people::Person,
    contracts: Vec<ContractSummary>,
) -> PersonDetailResponse {
    let address = match (
        person.street,
        person.house_number,
        person.city,
        person.postal_code,
        person.country_code,
    ) {
        (Some(street), Some(house_number), Some(city), Some(postal_code), Some(country_code)) => {
            Some(PersonAddressResponse {
                street,
                house_number,
                address_line_2: person.address_line_2,
                city,
                postal_code,
                country_code,
            })
        }
        _ => None,
    };
    PersonDetailResponse {
        id: person.id,
        first_name: person.first_name,
        last_name: person.last_name,
        email: person.email,
        phone: person.phone,
        date_of_birth: person.date_of_birth,
        address,
        note: person.note,
        status: person
            .status
            .parse()
            .expect("status column always holds a value the CHECK constraint allows"),
        created_at: person.created_at,
        updated_at: person.updated_at,
        contracts,
    }
}

async fn load_contracts_for_person(
    state: &AppState,
    person_id: Uuid,
    workspace_id: Uuid,
) -> Result<Vec<ContractSummary>, ApiError> {
    let rows = db::rental_contracts::list_for_person(&state.db_pool, person_id, workspace_id)
        .await
        .map_err(|err| map_db_error("listing contracts for person", err))?;
    let contract_ids: Vec<Uuid> = rows.iter().map(|c| c.id).collect();
    let all_parties = db::rental_contracts::list_parties_with_person_for_contracts(
        &state.db_pool,
        &contract_ids,
        workspace_id,
    )
    .await
    .map_err(|err| map_db_error("loading rental contract parties", err))?;
    let today = Utc::now().date_naive();
    Ok(rows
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
// GET /people
// ---------------------------------------------------------------------

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ListPeopleQuery {
    #[serde(default)]
    pub status: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PersonListResponse {
    pub people: Vec<PersonSummary>,
}

pub async fn list_people(
    State(state): State<AppState>,
    ctx: AuthContext,
    Query(query): Query<ListPeopleQuery>,
) -> Result<Json<PersonListResponse>, ApiError> {
    use db::people::PersonStatusFilter;

    let filter = match query.status.as_deref() {
        None | Some("active") => PersonStatusFilter::Active,
        Some("archived") => PersonStatusFilter::Archived,
        Some("all") => PersonStatusFilter::All,
        Some(_) => {
            return Err(ApiError::ValidationFailed(vec![
                domain::validation::FieldError::new(
                    "status",
                    "invalid_choice",
                    "status must be one of: active, archived, all.",
                ),
            ]))
        }
    };

    let people = db::people::list_for_workspace(&state.db_pool, ctx.workspace_id, filter)
        .await
        .map_err(|err| map_db_error("listing people", err))?;

    let person_ids: Vec<Uuid> = people.iter().map(|p| p.id).collect();
    let current_units = db::rental_contracts::list_current_units_for_persons(
        &state.db_pool,
        &person_ids,
        ctx.workspace_id,
    )
    .await
    .map_err(|err| map_db_error("loading current units for people", err))?;

    let summaries = people
        .into_iter()
        .map(|person| {
            let current = current_units.iter().find(|u| u.person_id == person.id);
            PersonSummary {
                id: person.id,
                first_name: person.first_name,
                last_name: person.last_name,
                email: person.email,
                phone: person.phone,
                status: parse_status(&person.status)
                    .expect("status column always holds a value the CHECK constraint allows"),
                current_property_name: current.map(|u| u.property_name.clone()),
                current_unit_name: current.map(|u| u.unit_name.clone()),
                additional_current_units_count: current
                    .map(|u| u.current_unit_count - 1)
                    .unwrap_or(0),
            }
        })
        .collect();

    Ok(Json(PersonListResponse { people: summaries }))
}

// ---------------------------------------------------------------------
// POST /people
// ---------------------------------------------------------------------

pub async fn create_person(
    State(state): State<AppState>,
    ctx: AuthContext,
    AppJson(body): AppJson<PersonInput>,
) -> Result<(StatusCode, Json<PersonDetailResponse>), ApiError> {
    let validated = domain::person::validate_new_person(NewPerson::from(&body))
        .map_err(ApiError::ValidationFailed)?;

    let person = db::people::create(&state.db_pool, ctx.workspace_id, &validated)
        .await
        .map_err(|err| map_db_error("creating person", err))?;

    Ok((
        StatusCode::CREATED,
        Json(build_person_detail(person, Vec::new())),
    ))
}

// ---------------------------------------------------------------------
// GET /people/:person_id
// ---------------------------------------------------------------------

pub async fn get_person(
    State(state): State<AppState>,
    ctx: AuthContext,
    AppPath(person_id): AppPath<Uuid>,
) -> Result<Json<PersonDetailResponse>, ApiError> {
    let person = db::people::find_by_id_and_workspace(&state.db_pool, person_id, ctx.workspace_id)
        .await
        .map_err(|err| map_db_error("loading person", err))?
        .ok_or(ApiError::PersonNotFound)?;

    let contracts = load_contracts_for_person(&state, person.id, ctx.workspace_id).await?;

    Ok(Json(build_person_detail(person, contracts)))
}

// ---------------------------------------------------------------------
// PATCH /people/:person_id
// ---------------------------------------------------------------------

/// Replaces a person's editable fields (contact, address, note) — every
/// field is required in the body, same convention as
/// `properties`/`units`. Workspace, id, timestamps, and status are never
/// accepted here — status changes only go through
/// `POST /people/:person_id/archive`.
pub async fn update_person(
    State(state): State<AppState>,
    ctx: AuthContext,
    AppPath(person_id): AppPath<Uuid>,
    AppJson(body): AppJson<PersonInput>,
) -> Result<Json<PersonDetailResponse>, ApiError> {
    let validated = domain::person::validate_new_person(NewPerson::from(&body))
        .map_err(ApiError::ValidationFailed)?;

    let person = db::people::update(&state.db_pool, person_id, ctx.workspace_id, &validated)
        .await
        .map_err(|err| map_db_error("updating person", err))?
        .ok_or(ApiError::PersonNotFound)?;

    let contracts = load_contracts_for_person(&state, person.id, ctx.workspace_id).await?;

    Ok(Json(build_person_detail(person, contracts)))
}

// ---------------------------------------------------------------------
// POST /people/:person_id/archive
// ---------------------------------------------------------------------

/// Idempotent: archiving an already-archived person returns its current
/// (still archived) state. Existing rental-contract party rows are never
/// touched — archiving only removes a person from the active
/// new-contract selector, not from history.
pub async fn archive_person(
    State(state): State<AppState>,
    ctx: AuthContext,
    AppPath(person_id): AppPath<Uuid>,
) -> Result<Json<PersonDetailResponse>, ApiError> {
    let person = db::people::archive(&state.db_pool, person_id, ctx.workspace_id)
        .await
        .map_err(|err| match err {
            db::people::ArchivePersonError::HasCurrentOrFutureContract => {
                ApiError::PersonHasCurrentOrFutureContract
            }
            db::people::ArchivePersonError::Database(err) => map_db_error("archiving person", err),
        })?
        .ok_or(ApiError::PersonNotFound)?;

    let contracts = load_contracts_for_person(&state, person.id, ctx.workspace_id).await?;

    Ok(Json(build_person_detail(person, contracts)))
}
