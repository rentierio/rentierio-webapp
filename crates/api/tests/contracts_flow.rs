//! HTTP-level integration tests for the person and rental-contract
//! endpoints, against a real PostgreSQL instance.
//!
//! See `properties_flow.rs`'s module doc comment for the shared
//! conventions this file follows (workspace isolation with at least two
//! real workspaces per isolation test, stable JSON error shapes).
//!
//! Every test requires PostgreSQL reachable at `DATABASE_URL` (`task
//! dev:up` + `task db:migrate`) and is `#[ignore]`-gated — run via `task
//! test:integration` or `task contracts:test`.

use std::sync::Arc;

use api::auth::jwt::{issue_access_token, AccessTokenClaims, AccessTokenRequest};
use api::config::Config;
use api::state::AppState;
use axum::body::{to_bytes, Body};
use axum::http::{header, Request, StatusCode};
use chrono::Utc;
use serde_json::{json, Value};
use tower::ServiceExt;
use uuid::Uuid;

fn test_database_url() -> String {
    std::env::var("DATABASE_URL").unwrap_or_else(|_| {
        "postgres://tenant_dev:tenant_dev_password@127.0.0.1:5432/tenant_dev".to_string()
    })
}

fn test_config() -> Config {
    Config {
        database_url: test_database_url(),
        ..Config::test_default()
    }
}

async fn test_app() -> (axum::Router, AppState) {
    let config = test_config();
    let pool = db::connect_lazy(&config.database_url).unwrap();
    let state = AppState {
        config: Arc::new(config),
        db_pool: pool,
    };
    (
        api::build_router(state.clone(), api::rate_limit::auth_governor_config()),
        state,
    )
}

fn unique_email(prefix: &str) -> String {
    format!("{prefix}-{}@example.test", Uuid::new_v4())
}

async fn provision_workspace(state: &AppState, prefix: &str) -> (Uuid, String) {
    let email = unique_email(prefix);
    let (user, _) = db::users::find_or_create(&state.db_pool, &email, &email)
        .await
        .unwrap();
    let (workspace, _) = db::memberships::create_workspace_with_owner(
        &state.db_pool,
        &format!("Workspace {prefix} {}", Uuid::new_v4()),
        user.id,
    )
    .await
    .unwrap();

    let token = issue_access_token(AccessTokenRequest {
        signing_key: &state.config.auth_jwt_signing_key,
        issuer: &state.config.auth_jwt_issuer,
        audience: &state.config.auth_jwt_audience,
        ttl_seconds: state.config.auth_access_token_ttl_seconds,
        claims: AccessTokenClaims {
            user_id: user.id,
            session_id: Uuid::new_v4(),
            workspace_id: workspace.id,
        },
        now: Utc::now(),
    })
    .unwrap();

    (workspace.id, token)
}

fn request(method: &str, uri: &str, token: &str, body: Option<Value>) -> Request<Body> {
    let mut builder = Request::builder()
        .method(method)
        .uri(uri)
        .header(header::AUTHORIZATION, format!("Bearer {token}"));
    let body = match body {
        Some(value) => {
            builder = builder.header(header::CONTENT_TYPE, "application/json");
            Body::from(value.to_string())
        }
        None => Body::empty(),
    };
    builder.body(body).unwrap()
}

async fn json_body(response: axum::response::Response) -> Value {
    let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    serde_json::from_slice(&bytes).unwrap()
}

fn sample_property_payload(name: &str) -> Value {
    json!({
        "name": name,
        "street": "Křižíkova",
        "houseNumber": "18",
        "addressLine2": null,
        "city": "Praha",
        "postalCode": "18600",
        "countryCode": "CZ",
        "note": null,
    })
}

fn sample_unit_payload(name: &str) -> Value {
    json!({
        "name": name,
        "unitNumber": null,
        "unitType": "apartment",
        "floorNumber": 0,
        "floorLabel": null,
        "disposition": "2+kk",
        "areaM2": 48.5,
        "note": null,
    })
}

/// Creates a property with one unit via the real HTTP API and returns
/// `(property_id, unit_id)`.
async fn create_unit_via_http(app: &axum::Router, token: &str) -> (String, String) {
    let response = app
        .clone()
        .oneshot(request(
            "POST",
            "/properties",
            token,
            Some(json!({
                "property": sample_property_payload("Dům Křižíkova"),
                "units": [sample_unit_payload("Byt 1")],
            })),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::CREATED);
    let body = json_body(response).await;
    (
        body["id"].as_str().unwrap().to_string(),
        body["units"][0]["id"].as_str().unwrap().to_string(),
    )
}

fn sample_person_payload(first_name: &str) -> Value {
    json!({
        "firstName": first_name,
        "lastName": "Novák",
        "email": format!("{first_name}-{}@example.test", Uuid::new_v4()),
        "phone": "+420 700 000 000",
        "dateOfBirth": "1990-01-01",
        "address": null,
        "note": null,
    })
}

async fn create_person_via_http(app: &axum::Router, token: &str, first_name: &str) -> String {
    let response = app
        .clone()
        .oneshot(request(
            "POST",
            "/people",
            token,
            Some(sample_person_payload(first_name)),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::CREATED);
    json_body(response).await["id"]
        .as_str()
        .unwrap()
        .to_string()
}

fn sample_contract_request(
    unit_id: &str,
    starts_on: &str,
    ends_on: Option<&str>,
    parties: Value,
) -> Value {
    json!({
        "unitId": unit_id,
        "contractNumber": "2027-001",
        "startsOn": starts_on,
        "endsOn": ends_on,
        "monthlyRentAmountMinor": 1_450_000,
        "currencyCode": "CZK",
        "paymentDueDay": 15,
        "requiredDepositAmountMinor": 2_900_000,
        "note": null,
        "parties": parties,
    })
}

async fn create_contract(
    app: &axum::Router,
    token: &str,
    unit_id: &str,
    starts_on: &str,
    ends_on: Option<&str>,
    parties: Value,
) -> axum::response::Response {
    app.clone()
        .oneshot(request(
            "POST",
            "/rental-contracts",
            token,
            Some(sample_contract_request(
                unit_id, starts_on, ends_on, parties,
            )),
        ))
        .await
        .unwrap()
}

fn new_tenant_party(first_name: &str, is_primary: bool) -> Value {
    json!({
        "type": "new",
        "person": {
            "firstName": first_name,
            "lastName": "Novák",
            "email": format!("{first_name}-{}@example.test", Uuid::new_v4()),
            "phone": null,
            "dateOfBirth": null,
            "address": null,
            "note": null,
        },
        "isPrimaryContact": is_primary,
    })
}

fn existing_tenant_party(person_id: &str, is_primary: bool) -> Value {
    json!({
        "type": "existing",
        "personId": person_id,
        "isPrimaryContact": is_primary,
    })
}

// ---------------------------------------------------------------------
// People CRUD
// ---------------------------------------------------------------------

#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn creates_reads_updates_and_archives_a_person() {
    let (app, state) = test_app().await;
    let (_workspace_id, token) = provision_workspace(&state, "person-crud").await;

    let create_response = app
        .clone()
        .oneshot(request(
            "POST",
            "/people",
            &token,
            Some(sample_person_payload("Jana")),
        ))
        .await
        .unwrap();
    assert_eq!(create_response.status(), StatusCode::CREATED);
    let created = json_body(create_response).await;
    let person_id = created["id"].as_str().unwrap().to_string();
    assert_eq!(created["status"], "active");
    assert_eq!(created["contracts"].as_array().unwrap().len(), 0);

    let get_response = app
        .clone()
        .oneshot(request(
            "GET",
            &format!("/people/{person_id}"),
            &token,
            None,
        ))
        .await
        .unwrap();
    assert_eq!(get_response.status(), StatusCode::OK);

    let mut updated_payload = sample_person_payload("Jana");
    updated_payload["lastName"] = json!("Nováková");
    let update_response = app
        .clone()
        .oneshot(request(
            "PATCH",
            &format!("/people/{person_id}"),
            &token,
            Some(updated_payload),
        ))
        .await
        .unwrap();
    assert_eq!(update_response.status(), StatusCode::OK);
    assert_eq!(json_body(update_response).await["lastName"], "Nováková");

    let archive_response = app
        .clone()
        .oneshot(request(
            "POST",
            &format!("/people/{person_id}/archive"),
            &token,
            None,
        ))
        .await
        .unwrap();
    assert_eq!(archive_response.status(), StatusCode::OK);
    assert_eq!(json_body(archive_response).await["status"], "archived");

    // Idempotent.
    let second_archive = app
        .clone()
        .oneshot(request(
            "POST",
            &format!("/people/{person_id}/archive"),
            &token,
            None,
        ))
        .await
        .unwrap();
    assert_eq!(second_archive.status(), StatusCode::OK);
}

#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn archived_people_are_excluded_from_the_default_list_but_visible_with_a_filter() {
    let (app, state) = test_app().await;
    let (_workspace_id, token) = provision_workspace(&state, "person-list-filter").await;

    let active_id = create_person_via_http(&app, &token, "Aktivní").await;
    let archived_id = create_person_via_http(&app, &token, "Archivovaný").await;
    app.clone()
        .oneshot(request(
            "POST",
            &format!("/people/{archived_id}/archive"),
            &token,
            None,
        ))
        .await
        .unwrap();

    let default_list = app
        .clone()
        .oneshot(request("GET", "/people", &token, None))
        .await
        .unwrap();
    let default_ids: Vec<String> = json_body(default_list).await["people"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["id"].as_str().unwrap().to_string())
        .collect();
    assert!(default_ids.contains(&active_id));
    assert!(!default_ids.contains(&archived_id));

    let all_list = app
        .clone()
        .oneshot(request("GET", "/people?status=all", &token, None))
        .await
        .unwrap();
    let all_ids: Vec<String> = json_body(all_list).await["people"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["id"].as_str().unwrap().to_string())
        .collect();
    assert!(all_ids.contains(&active_id));
    assert!(all_ids.contains(&archived_id));
}

#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn workspace_a_cannot_read_update_or_archive_workspace_bs_person() {
    let (app, state) = test_app().await;
    let (_workspace_a, token_a) = provision_workspace(&state, "person-isolation-a").await;
    let (_workspace_b, token_b) = provision_workspace(&state, "person-isolation-b").await;

    let person_id = create_person_via_http(&app, &token_b, "Petr").await;

    let get_response = app
        .clone()
        .oneshot(request(
            "GET",
            &format!("/people/{person_id}"),
            &token_a,
            None,
        ))
        .await
        .unwrap();
    assert_eq!(get_response.status(), StatusCode::NOT_FOUND);
    assert_eq!(
        json_body(get_response).await["error"]["code"],
        "person_not_found"
    );

    let update_response = app
        .clone()
        .oneshot(request(
            "PATCH",
            &format!("/people/{person_id}"),
            &token_a,
            Some(sample_person_payload("Renamed")),
        ))
        .await
        .unwrap();
    assert_eq!(update_response.status(), StatusCode::NOT_FOUND);

    let archive_response = app
        .clone()
        .oneshot(request(
            "POST",
            &format!("/people/{person_id}/archive"),
            &token_a,
            None,
        ))
        .await
        .unwrap();
    assert_eq!(archive_response.status(), StatusCode::NOT_FOUND);
}

// ---------------------------------------------------------------------
// Contract creation
// ---------------------------------------------------------------------

#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn creates_a_contract_with_an_inline_new_tenant() {
    let (app, state) = test_app().await;
    let (_workspace_id, token) = provision_workspace(&state, "contract-new-tenant").await;
    let (_property_id, unit_id) = create_unit_via_http(&app, &token).await;

    let response = create_contract(
        &app,
        &token,
        &unit_id,
        "2027-01-01",
        Some("2027-12-31"),
        json!([new_tenant_party("Jan", true)]),
    )
    .await;

    assert_eq!(response.status(), StatusCode::CREATED);
    let body = json_body(response).await;
    assert_eq!(body["status"], "confirmed");
    assert_eq!(body["temporalState"], "upcoming");
    assert_eq!(body["parties"].as_array().unwrap().len(), 1);
    assert_eq!(body["parties"][0]["isPrimaryContact"], true);
}

#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn creates_a_contract_with_an_existing_tenant_and_reports_current_unit_on_the_person() {
    let (app, state) = test_app().await;
    let (_workspace_id, token) = provision_workspace(&state, "contract-existing-tenant").await;
    let (_property_id, unit_id) = create_unit_via_http(&app, &token).await;
    let person_id = create_person_via_http(&app, &token, "Eva").await;

    let today = Utc::now().date_naive();
    let response = create_contract(
        &app,
        &token,
        &unit_id,
        &today.to_string(),
        None,
        json!([existing_tenant_party(&person_id, true)]),
    )
    .await;
    assert_eq!(response.status(), StatusCode::CREATED);
    let body = json_body(response).await;
    assert_eq!(body["temporalState"], "active");

    let person_list = app
        .clone()
        .oneshot(request("GET", "/people", &token, None))
        .await
        .unwrap();
    let people = json_body(person_list).await;
    let person = people["people"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["id"] == person_id)
        .unwrap();
    assert!(person["currentUnitName"].is_string());
}

#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn creates_a_contract_with_multiple_tenants_and_exactly_one_primary_contact() {
    let (app, state) = test_app().await;
    let (_workspace_id, token) = provision_workspace(&state, "contract-multi-tenant").await;
    let (_property_id, unit_id) = create_unit_via_http(&app, &token).await;
    let existing_id = create_person_via_http(&app, &token, "Existing").await;

    let response = create_contract(
        &app,
        &token,
        &unit_id,
        "2027-01-01",
        None,
        json!([
            new_tenant_party("New", true),
            existing_tenant_party(&existing_id, false),
        ]),
    )
    .await;

    assert_eq!(response.status(), StatusCode::CREATED);
    let body = json_body(response).await;
    assert_eq!(body["parties"].as_array().unwrap().len(), 2);
}

#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn rejects_a_contract_with_no_primary_contact_and_persists_nothing() {
    let (app, state) = test_app().await;
    let (_workspace_id, token) = provision_workspace(&state, "contract-no-primary").await;
    let (_property_id, unit_id) = create_unit_via_http(&app, &token).await;

    let response = create_contract(
        &app,
        &token,
        &unit_id,
        "2027-01-01",
        None,
        json!([new_tenant_party("Jan", false)]),
    )
    .await;

    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    let body = json_body(response).await;
    assert_eq!(body["error"]["code"], "invalid_contract_parties");

    let list_response = app
        .clone()
        .oneshot(request("GET", "/rental-contracts", &token, None))
        .await
        .unwrap();
    let contracts = json_body(list_response).await;
    assert!(contracts["contracts"].as_array().unwrap().is_empty());
}

/// Regression test for a review finding: an unbounded `parties` array would
/// let an authenticated caller force an arbitrarily large number of row
/// inserts (and hold the unit/property locks) in one transaction. See
/// `domain::rental_contract::MAX_PARTIES`.
#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn rejects_a_contract_with_more_than_the_maximum_number_of_parties_and_persists_nothing() {
    let (app, state) = test_app().await;
    let (_workspace_id, token) = provision_workspace(&state, "contract-too-many-parties").await;
    let (_property_id, unit_id) = create_unit_via_http(&app, &token).await;

    let mut parties = vec![new_tenant_party("Primary", true)];
    for i in 0..20 {
        parties.push(new_tenant_party(&format!("Extra{i}"), false));
    }
    assert_eq!(parties.len(), 21);

    let response =
        create_contract(&app, &token, &unit_id, "2027-01-01", None, json!(parties)).await;

    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    let body = json_body(response).await;
    assert_eq!(body["error"]["code"], "invalid_contract_parties");

    let list_response = app
        .clone()
        .oneshot(request("GET", "/rental-contracts", &token, None))
        .await
        .unwrap();
    let contracts = json_body(list_response).await;
    assert!(contracts["contracts"].as_array().unwrap().is_empty());
}

#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn rejects_duplicate_existing_person_in_parties() {
    let (app, state) = test_app().await;
    let (_workspace_id, token) = provision_workspace(&state, "contract-dup-party").await;
    let (_property_id, unit_id) = create_unit_via_http(&app, &token).await;
    let person_id = create_person_via_http(&app, &token, "Dup").await;

    let response = create_contract(
        &app,
        &token,
        &unit_id,
        "2027-01-01",
        None,
        json!([
            existing_tenant_party(&person_id, true),
            existing_tenant_party(&person_id, false),
        ]),
    )
    .await;

    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    assert_eq!(
        json_body(response).await["error"]["code"],
        "invalid_contract_parties"
    );
}

#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn rolls_back_atomically_when_an_existing_party_does_not_exist() {
    let (app, state) = test_app().await;
    let (_workspace_id, token) = provision_workspace(&state, "contract-rollback").await;
    let (_property_id, unit_id) = create_unit_via_http(&app, &token).await;

    let response = create_contract(
        &app,
        &token,
        &unit_id,
        "2027-01-01",
        None,
        json!([
            new_tenant_party("New", true),
            existing_tenant_party(&Uuid::new_v4().to_string(), false),
        ]),
    )
    .await;

    assert_eq!(response.status(), StatusCode::NOT_FOUND);
    assert_eq!(
        json_body(response).await["error"]["code"],
        "person_not_found"
    );

    // The inline "new" tenant must not have been persisted either.
    let list_response = app
        .clone()
        .oneshot(request("GET", "/people?status=all", &token, None))
        .await
        .unwrap();
    let people = json_body(list_response).await;
    assert!(people["people"].as_array().unwrap().is_empty());
}

#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn rejects_an_archived_existing_person_as_a_party() {
    let (app, state) = test_app().await;
    let (_workspace_id, token) = provision_workspace(&state, "contract-archived-person").await;
    let (_property_id, unit_id) = create_unit_via_http(&app, &token).await;
    let person_id = create_person_via_http(&app, &token, "Archived").await;
    app.clone()
        .oneshot(request(
            "POST",
            &format!("/people/{person_id}/archive"),
            &token,
            None,
        ))
        .await
        .unwrap();

    let response = create_contract(
        &app,
        &token,
        &unit_id,
        "2027-01-01",
        None,
        json!([existing_tenant_party(&person_id, true)]),
    )
    .await;

    assert_eq!(response.status(), StatusCode::CONFLICT);
    assert_eq!(
        json_body(response).await["error"]["code"],
        "person_archived"
    );
}

#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn overlapping_contracts_conflict_but_adjacent_ones_are_accepted() {
    let (app, state) = test_app().await;
    let (_workspace_id, token) = provision_workspace(&state, "contract-overlap").await;
    let (_property_id, unit_id) = create_unit_via_http(&app, &token).await;

    let first = create_contract(
        &app,
        &token,
        &unit_id,
        "2027-01-01",
        Some("2027-12-31"),
        json!([new_tenant_party("First", true)]),
    )
    .await;
    assert_eq!(first.status(), StatusCode::CREATED);

    let overlapping = create_contract(
        &app,
        &token,
        &unit_id,
        "2027-06-01",
        Some("2028-06-01"),
        json!([new_tenant_party("Second", true)]),
    )
    .await;
    assert_eq!(overlapping.status(), StatusCode::CONFLICT);
    assert_eq!(
        json_body(overlapping).await["error"]["code"],
        "contract_period_conflict"
    );

    let adjacent = create_contract(
        &app,
        &token,
        &unit_id,
        "2028-01-01",
        None,
        json!([new_tenant_party("Third", true)]),
    )
    .await;
    assert_eq!(adjacent.status(), StatusCode::CREATED);
}

#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn creating_a_contract_against_an_archived_unit_is_rejected() {
    let (app, state) = test_app().await;
    let (_workspace_id, token) = provision_workspace(&state, "contract-archived-unit").await;
    let (_property_id, unit_id) = create_unit_via_http(&app, &token).await;

    app.clone()
        .oneshot(request(
            "POST",
            &format!("/units/{unit_id}/archive"),
            &token,
            None,
        ))
        .await
        .unwrap();

    let response = create_contract(
        &app,
        &token,
        &unit_id,
        "2027-01-01",
        None,
        json!([new_tenant_party("Jan", true)]),
    )
    .await;
    assert_eq!(response.status(), StatusCode::CONFLICT);
    assert_eq!(json_body(response).await["error"]["code"], "unit_archived");
}

#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn creating_a_contract_against_a_unit_whose_property_is_archived_is_rejected() {
    let (app, state) = test_app().await;
    let (_workspace_id, token) = provision_workspace(&state, "contract-archived-property").await;
    let (property_id, unit_id) = create_unit_via_http(&app, &token).await;

    let archive_response = app
        .clone()
        .oneshot(request(
            "POST",
            &format!("/properties/{property_id}/archive"),
            &token,
            Some(json!({ "cascadeArchiveUnits": true })),
        ))
        .await
        .unwrap();
    assert_eq!(archive_response.status(), StatusCode::OK);

    let response = create_contract(
        &app,
        &token,
        &unit_id,
        "2027-01-01",
        None,
        json!([new_tenant_party("Jan", true)]),
    )
    .await;
    assert_eq!(response.status(), StatusCode::CONFLICT);
    assert_eq!(
        json_body(response).await["error"]["code"],
        "property_archived"
    );
}

// ---------------------------------------------------------------------
// Workspace isolation for contracts
// ---------------------------------------------------------------------

#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn workspace_a_cannot_create_a_contract_against_workspace_bs_unit() {
    let (app, state) = test_app().await;
    let (_workspace_a, token_a) = provision_workspace(&state, "contract-isolation-unit-a").await;
    let (_workspace_b, token_b) = provision_workspace(&state, "contract-isolation-unit-b").await;
    let (_property_id, unit_id) = create_unit_via_http(&app, &token_b).await;

    let response = create_contract(
        &app,
        &token_a,
        &unit_id,
        "2027-01-01",
        None,
        json!([new_tenant_party("Jan", true)]),
    )
    .await;
    assert_eq!(response.status(), StatusCode::NOT_FOUND);
    assert_eq!(json_body(response).await["error"]["code"], "unit_not_found");
}

/// A single request combining a workspace A unit with a workspace B
/// existing person must still be rejected — the unit ownership check
/// runs first, so this must not somehow succeed just because the unit
/// itself is valid for the caller.
#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn a_request_combining_the_callers_own_unit_with_another_workspaces_person_is_rejected() {
    let (app, state) = test_app().await;
    let (_workspace_a, token_a) = provision_workspace(&state, "contract-cross-combo-a").await;
    let (_workspace_b, token_b) = provision_workspace(&state, "contract-cross-combo-b").await;
    let (_property_id, unit_id) = create_unit_via_http(&app, &token_a).await;
    let person_in_b = create_person_via_http(&app, &token_b, "Cizí").await;

    let response = create_contract(
        &app,
        &token_a,
        &unit_id,
        "2027-01-01",
        None,
        json!([existing_tenant_party(&person_in_b, true)]),
    )
    .await;
    assert_eq!(response.status(), StatusCode::NOT_FOUND);
    assert_eq!(
        json_body(response).await["error"]["code"],
        "person_not_found"
    );

    // Nothing was persisted for workspace A either.
    let list_response = app
        .clone()
        .oneshot(request("GET", "/rental-contracts", &token_a, None))
        .await
        .unwrap();
    assert!(json_body(list_response).await["contracts"]
        .as_array()
        .unwrap()
        .is_empty());
}

#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn workspace_a_cannot_read_update_cancel_or_terminate_workspace_bs_contract() {
    let (app, state) = test_app().await;
    let (_workspace_a, token_a) = provision_workspace(&state, "contract-isolation-a").await;
    let (_workspace_b, token_b) = provision_workspace(&state, "contract-isolation-b").await;
    let (_property_id, unit_id) = create_unit_via_http(&app, &token_b).await;

    let created = create_contract(
        &app,
        &token_b,
        &unit_id,
        "2027-01-01",
        Some("2027-12-31"),
        json!([new_tenant_party("Jan", true)]),
    )
    .await;
    let contract_id = json_body(created).await["id"].as_str().unwrap().to_string();

    let get_response = app
        .clone()
        .oneshot(request(
            "GET",
            &format!("/rental-contracts/{contract_id}"),
            &token_a,
            None,
        ))
        .await
        .unwrap();
    assert_eq!(get_response.status(), StatusCode::NOT_FOUND);
    assert_eq!(
        json_body(get_response).await["error"]["code"],
        "contract_not_found"
    );

    let update_response = app
        .clone()
        .oneshot(request(
            "PATCH",
            &format!("/rental-contracts/{contract_id}"),
            &token_a,
            Some(sample_contract_request(
                &unit_id,
                "2027-01-01",
                Some("2027-12-31"),
                json!([]),
            )),
        ))
        .await
        .unwrap();
    assert_eq!(update_response.status(), StatusCode::NOT_FOUND);
    assert_eq!(
        json_body(update_response).await["error"]["code"],
        "contract_not_found"
    );

    let cancel_response = app
        .clone()
        .oneshot(request(
            "POST",
            &format!("/rental-contracts/{contract_id}/cancel"),
            &token_a,
            None,
        ))
        .await
        .unwrap();
    assert_eq!(cancel_response.status(), StatusCode::NOT_FOUND);

    let terminate_response = app
        .clone()
        .oneshot(request(
            "POST",
            &format!("/rental-contracts/{contract_id}/terminate"),
            &token_a,
            Some(json!({ "terminatedOn": "2027-06-01" })),
        ))
        .await
        .unwrap();
    assert_eq!(terminate_response.status(), StatusCode::NOT_FOUND);

    // Still confirmed from workspace B's point of view.
    let still_theirs = app
        .clone()
        .oneshot(request(
            "GET",
            &format!("/rental-contracts/{contract_id}"),
            &token_b,
            None,
        ))
        .await
        .unwrap();
    assert_eq!(json_body(still_theirs).await["status"], "confirmed");
}

// ---------------------------------------------------------------------
// PATCH /rental-contracts/:contract_id
// ---------------------------------------------------------------------

#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn updates_a_confirmed_contracts_metadata() {
    let (app, state) = test_app().await;
    let (_workspace_id, token) = provision_workspace(&state, "contract-update").await;
    let (_property_id, unit_id) = create_unit_via_http(&app, &token).await;

    let created = create_contract(
        &app,
        &token,
        &unit_id,
        "2027-01-01",
        Some("2027-12-31"),
        json!([new_tenant_party("Jan", true)]),
    )
    .await;
    let contract_id = json_body(created).await["id"].as_str().unwrap().to_string();

    let mut updated_payload =
        sample_contract_request(&unit_id, "2027-01-01", Some("2027-12-31"), json!([]));
    updated_payload["contractNumber"] = json!("2027-updated");

    let response = app
        .clone()
        .oneshot(request(
            "PATCH",
            &format!("/rental-contracts/{contract_id}"),
            &token,
            Some(updated_payload),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body = json_body(response).await;
    assert_eq!(body["contractNumber"], "2027-updated");
    // Parties are preserved untouched by an update.
    assert_eq!(body["parties"].as_array().unwrap().len(), 1);
}

/// Once signed, `monthlyRentAmountMinor`/`endsOn`/`paymentDueDay` can never
/// change via `PATCH` — see CLAUDE.md's "People and rental contracts"
/// section. Rent changes go through the `rent`-category recurring charge;
/// `endsOn`/`paymentDueDay` changes go through
/// `POST .../pending-ends-on-change`/`pending-payment-due-day-change`
/// instead (see the tests below). Each locked field is rejected
/// independently, even when submitted alongside a still-editable one.
#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn update_rejects_changes_to_locked_fields() {
    let (app, state) = test_app().await;
    let (_workspace_id, token) = provision_workspace(&state, "contract-update-locked").await;
    let (_property_id, unit_id) = create_unit_via_http(&app, &token).await;

    let created = create_contract(
        &app,
        &token,
        &unit_id,
        "2027-01-01",
        Some("2027-12-31"),
        json!([new_tenant_party("Jan", true)]),
    )
    .await;
    let contract_id = json_body(created).await["id"].as_str().unwrap().to_string();

    for (field, value) in [
        ("monthlyRentAmountMinor", json!(1_600_000)),
        ("endsOn", json!("2028-12-31")),
        ("paymentDueDay", json!(20)),
    ] {
        let mut payload =
            sample_contract_request(&unit_id, "2027-01-01", Some("2027-12-31"), json!([]));
        payload[field] = value;
        payload["note"] = json!("Trying to sneak a metadata change in too");

        let response = app
            .clone()
            .oneshot(request(
                "PATCH",
                &format!("/rental-contracts/{contract_id}"),
                &token,
                Some(payload),
            ))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::BAD_REQUEST, "field: {field}");
        let body = json_body(response).await;
        assert_eq!(body["error"]["code"], "validation_failed");
        assert!(
            body["error"]["details"]["fields"]
                .as_array()
                .unwrap()
                .iter()
                .any(|f| f["field"] == field && f["code"] == "locked"),
            "expected a locked error for {field}, got {body:?}"
        );
    }
}

#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn update_cannot_change_currency_after_a_deposit_movement() {
    let (app, state) = test_app().await;
    let (_workspace_id, token) =
        provision_workspace(&state, "contract-update-deposit-currency").await;
    let (_property_id, unit_id) = create_unit_via_http(&app, &token).await;
    let created = create_contract(
        &app,
        &token,
        &unit_id,
        "2027-01-01",
        Some("2027-12-31"),
        json!([new_tenant_party("Jan", true)]),
    )
    .await;
    let contract_id = json_body(created).await["id"].as_str().unwrap().to_string();

    let deposit_response = app
        .clone()
        .oneshot(request(
            "POST",
            &format!("/rental-contracts/{contract_id}/deposit-transactions"),
            &token,
            Some(json!({
                "kind": "receipt", "amountMinor": 500_000, "occurredOn": "2027-01-02",
                "reason": null, "reversesTransactionId": null,
            })),
        ))
        .await
        .unwrap();
    assert_eq!(deposit_response.status(), StatusCode::CREATED);

    let mut update = sample_contract_request(&unit_id, "2027-01-01", Some("2027-12-31"), json!([]));
    update["currencyCode"] = json!("EUR");
    let response = app
        .clone()
        .oneshot(request(
            "PATCH",
            &format!("/rental-contracts/{contract_id}"),
            &token,
            Some(update),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    let body = json_body(response).await;
    assert_eq!(body["error"]["code"], "validation_failed");
    assert!(body["error"]["details"]["fields"]
        .as_array()
        .unwrap()
        .iter()
        .any(
            |field| field["field"] == "currencyCode" && field["code"] == "immutable_after_deposit"
        ));
}

/// Regression test for a review finding on PR #77: an adjustment's
/// `currencyCode` is validated against the contract's only at creation
/// time and never revalidated afterward, so a later currency change could
/// otherwise leave an existing adjustment silently mismatched — the same
/// risk `update_cannot_change_currency_after_a_deposit_movement` already
/// covers for the deposit ledger.
#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn update_cannot_change_currency_after_an_adjustment() {
    let (app, state) = test_app().await;
    let (_workspace_id, token) =
        provision_workspace(&state, "contract-update-adjustment-currency").await;
    let (_property_id, unit_id) = create_unit_via_http(&app, &token).await;
    let created = create_contract(
        &app,
        &token,
        &unit_id,
        "2027-01-01",
        Some("2027-12-31"),
        json!([new_tenant_party("Jan", true)]),
    )
    .await;
    let contract_id = json_body(created).await["id"].as_str().unwrap().to_string();

    let adjustment_response = app
        .clone()
        .oneshot(request(
            "POST",
            &format!("/rental-contracts/{contract_id}/adjustments"),
            &token,
            Some(json!({
                "kind": "debit", "amountMinor": 5_000, "currencyCode": "CZK",
                "effectiveOn": "2027-01-02", "reason": "Late payment fee",
            })),
        ))
        .await
        .unwrap();
    assert_eq!(adjustment_response.status(), StatusCode::CREATED);

    let mut update = sample_contract_request(&unit_id, "2027-01-01", Some("2027-12-31"), json!([]));
    update["currencyCode"] = json!("EUR");
    let response = app
        .clone()
        .oneshot(request(
            "PATCH",
            &format!("/rental-contracts/{contract_id}"),
            &token,
            Some(update),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    let body = json_body(response).await;
    assert_eq!(body["error"]["code"], "validation_failed");
    assert!(body["error"]["details"]["fields"]
        .as_array()
        .unwrap()
        .iter()
        .any(|field| field["field"] == "currencyCode"
            && field["code"] == "immutable_after_adjustment"));
}

/// Regression test for a review finding: `ContractInput` requires `unitId`
/// on the wire for symmetry with contract creation, but `PATCH` used to
/// silently ignore it rather than rejecting a mismatch — which would have
/// let a caller believe they'd reassigned a contract to a different unit
/// when nothing had actually changed.
#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn update_rejects_a_request_whose_unit_id_does_not_match_the_contracts_actual_unit() {
    let (app, state) = test_app().await;
    let (_workspace_id, token) = provision_workspace(&state, "contract-update-unit-mismatch").await;
    let (_property_id, unit_id) = create_unit_via_http(&app, &token).await;
    let (_other_property_id, other_unit_id) = create_unit_via_http(&app, &token).await;

    let created = create_contract(
        &app,
        &token,
        &unit_id,
        "2027-01-01",
        Some("2027-12-31"),
        json!([new_tenant_party("Jan", true)]),
    )
    .await;
    let contract_id = json_body(created).await["id"].as_str().unwrap().to_string();

    let mismatched_payload =
        sample_contract_request(&other_unit_id, "2027-01-01", Some("2027-12-31"), json!([]));
    let response = app
        .clone()
        .oneshot(request(
            "PATCH",
            &format!("/rental-contracts/{contract_id}"),
            &token,
            Some(mismatched_payload),
        ))
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    let body = json_body(response).await;
    assert_eq!(body["error"]["code"], "validation_failed");
    let fields = body["error"]["details"]["fields"].as_array().unwrap();
    assert!(fields.iter().any(|f| f["field"] == "unitId"));

    // The contract's terms must be untouched by the rejected request.
    let get_response = app
        .clone()
        .oneshot(request(
            "GET",
            &format!("/rental-contracts/{contract_id}"),
            &token,
            None,
        ))
        .await
        .unwrap();
    assert_eq!(json_body(get_response).await["unitId"], unit_id);
}

// ---------------------------------------------------------------------
// POST/DELETE /rental-contracts/:contract_id/pending-ends-on-change
// POST/DELETE /rental-contracts/:contract_id/pending-payment-due-day-change
// ---------------------------------------------------------------------

#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn proposes_edits_and_cancels_a_pending_ends_on_change() {
    let (app, state) = test_app().await;
    let (_workspace_id, token) = provision_workspace(&state, "contract-pending-ends-on").await;
    let (_property_id, unit_id) = create_unit_via_http(&app, &token).await;
    let created = create_contract(
        &app,
        &token,
        &unit_id,
        "2027-01-01",
        Some("2027-12-31"),
        json!([new_tenant_party("Jan", true)]),
    )
    .await;
    let contract_id = json_body(created).await["id"].as_str().unwrap().to_string();

    let propose_response = app
        .clone()
        .oneshot(request(
            "POST",
            &format!("/rental-contracts/{contract_id}/pending-ends-on-change"),
            &token,
            Some(json!({ "endsOn": "2028-12-31", "note": "Prodloužení o rok." })),
        ))
        .await
        .unwrap();
    assert_eq!(propose_response.status(), StatusCode::OK);
    let body = json_body(propose_response).await;
    assert_eq!(body["pendingEndsOnChange"]["endsOn"], "2028-12-31");
    assert_eq!(body["pendingEndsOnChange"]["note"], "Prodloužení o rok.");
    // The contract's own real endsOn is untouched — the proposal is not
    // yet real.
    assert_eq!(body["endsOn"], "2027-12-31");

    // Proposing again replaces the slot rather than accumulating history.
    let replace_response = app
        .clone()
        .oneshot(request(
            "POST",
            &format!("/rental-contracts/{contract_id}/pending-ends-on-change"),
            &token,
            Some(json!({ "endsOn": null, "note": "Raději na dobu neurčitou." })),
        ))
        .await
        .unwrap();
    assert_eq!(replace_response.status(), StatusCode::OK);
    let body = json_body(replace_response).await;
    assert_eq!(body["pendingEndsOnChange"]["endsOn"], Value::Null);
    assert_eq!(
        body["pendingEndsOnChange"]["note"],
        "Raději na dobu neurčitou."
    );

    let cancel_response = app
        .clone()
        .oneshot(request(
            "DELETE",
            &format!("/rental-contracts/{contract_id}/pending-ends-on-change"),
            &token,
            None,
        ))
        .await
        .unwrap();
    assert_eq!(cancel_response.status(), StatusCode::OK);
    assert_eq!(
        json_body(cancel_response).await["pendingEndsOnChange"],
        Value::Null
    );
}

#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn pending_ends_on_change_rejects_a_value_identical_to_the_current_one() {
    let (app, state) = test_app().await;
    let (_workspace_id, token) =
        provision_workspace(&state, "contract-pending-ends-on-unchanged").await;
    let (_property_id, unit_id) = create_unit_via_http(&app, &token).await;
    let created = create_contract(
        &app,
        &token,
        &unit_id,
        "2027-01-01",
        Some("2027-12-31"),
        json!([new_tenant_party("Jan", true)]),
    )
    .await;
    let contract_id = json_body(created).await["id"].as_str().unwrap().to_string();

    let response = app
        .clone()
        .oneshot(request(
            "POST",
            &format!("/rental-contracts/{contract_id}/pending-ends-on-change"),
            &token,
            Some(json!({ "endsOn": "2027-12-31", "note": "Reason" })),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    let body = json_body(response).await;
    assert_eq!(body["error"]["code"], "validation_failed");
    assert!(body["error"]["details"]["fields"]
        .as_array()
        .unwrap()
        .iter()
        .any(|f| f["field"] == "endsOn" && f["code"] == "unchanged"));
}

#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn pending_ends_on_change_rejects_a_cancelled_contract() {
    let (app, state) = test_app().await;
    let (_workspace_id, token) =
        provision_workspace(&state, "contract-pending-ends-on-cancelled").await;
    let (_property_id, unit_id) = create_unit_via_http(&app, &token).await;
    let future_start = (Utc::now().date_naive() + chrono::Duration::days(60)).to_string();
    let created = create_contract(
        &app,
        &token,
        &unit_id,
        &future_start,
        None,
        json!([new_tenant_party("Jan", true)]),
    )
    .await;
    let contract_id = json_body(created).await["id"].as_str().unwrap().to_string();
    let cancel_response = app
        .clone()
        .oneshot(request(
            "POST",
            &format!("/rental-contracts/{contract_id}/cancel"),
            &token,
            None,
        ))
        .await
        .unwrap();
    assert_eq!(cancel_response.status(), StatusCode::OK);

    let propose_response = app
        .clone()
        .oneshot(request(
            "POST",
            &format!("/rental-contracts/{contract_id}/pending-ends-on-change"),
            &token,
            Some(json!({ "endsOn": "2029-01-01", "note": "Reason" })),
        ))
        .await
        .unwrap();
    assert_eq!(propose_response.status(), StatusCode::CONFLICT);
    assert_eq!(
        json_body(propose_response).await["error"]["code"],
        "invalid_contract_transition"
    );

    let cancel_pending_response = app
        .clone()
        .oneshot(request(
            "DELETE",
            &format!("/rental-contracts/{contract_id}/pending-ends-on-change"),
            &token,
            None,
        ))
        .await
        .unwrap();
    assert_eq!(cancel_pending_response.status(), StatusCode::CONFLICT);
    assert_eq!(
        json_body(cancel_pending_response).await["error"]["code"],
        "invalid_contract_transition"
    );
}

#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn proposes_edits_and_cancels_a_pending_payment_due_day_change() {
    let (app, state) = test_app().await;
    let (_workspace_id, token) = provision_workspace(&state, "contract-pending-due-day").await;
    let (_property_id, unit_id) = create_unit_via_http(&app, &token).await;
    let created = create_contract(
        &app,
        &token,
        &unit_id,
        "2027-01-01",
        Some("2027-12-31"),
        json!([new_tenant_party("Jan", true)]),
    )
    .await;
    let contract_id = json_body(created).await["id"].as_str().unwrap().to_string();

    let propose_response = app
        .clone()
        .oneshot(request(
            "POST",
            &format!("/rental-contracts/{contract_id}/pending-payment-due-day-change"),
            &token,
            Some(json!({ "paymentDueDay": 20, "note": "Výplata je později." })),
        ))
        .await
        .unwrap();
    assert_eq!(propose_response.status(), StatusCode::OK);
    let body = json_body(propose_response).await;
    assert_eq!(body["pendingPaymentDueDayChange"]["paymentDueDay"], 20);
    assert_eq!(
        body["pendingPaymentDueDayChange"]["note"],
        "Výplata je později."
    );
    // The contract's own real paymentDueDay is untouched.
    assert_eq!(body["paymentDueDay"], 15);

    let cancel_response = app
        .clone()
        .oneshot(request(
            "DELETE",
            &format!("/rental-contracts/{contract_id}/pending-payment-due-day-change"),
            &token,
            None,
        ))
        .await
        .unwrap();
    assert_eq!(cancel_response.status(), StatusCode::OK);
    assert_eq!(
        json_body(cancel_response).await["pendingPaymentDueDayChange"],
        Value::Null
    );
}

#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn pending_payment_due_day_change_rejects_out_of_range_and_unchanged() {
    let (app, state) = test_app().await;
    let (_workspace_id, token) =
        provision_workspace(&state, "contract-pending-due-day-invalid").await;
    let (_property_id, unit_id) = create_unit_via_http(&app, &token).await;
    let created = create_contract(
        &app,
        &token,
        &unit_id,
        "2027-01-01",
        Some("2027-12-31"),
        json!([new_tenant_party("Jan", true)]),
    )
    .await;
    let contract_id = json_body(created).await["id"].as_str().unwrap().to_string();

    let out_of_range_response = app
        .clone()
        .oneshot(request(
            "POST",
            &format!("/rental-contracts/{contract_id}/pending-payment-due-day-change"),
            &token,
            Some(json!({ "paymentDueDay": 32, "note": "Reason" })),
        ))
        .await
        .unwrap();
    assert_eq!(out_of_range_response.status(), StatusCode::BAD_REQUEST);
    assert!(
        json_body(out_of_range_response).await["error"]["details"]["fields"]
            .as_array()
            .unwrap()
            .iter()
            .any(|f| f["field"] == "paymentDueDay" && f["code"] == "out_of_range")
    );

    let unchanged_response = app
        .clone()
        .oneshot(request(
            "POST",
            &format!("/rental-contracts/{contract_id}/pending-payment-due-day-change"),
            &token,
            Some(json!({ "paymentDueDay": 15, "note": "Reason" })),
        ))
        .await
        .unwrap();
    assert_eq!(unchanged_response.status(), StatusCode::BAD_REQUEST);
    assert!(
        json_body(unchanged_response).await["error"]["details"]["fields"]
            .as_array()
            .unwrap()
            .iter()
            .any(|f| f["field"] == "paymentDueDay" && f["code"] == "unchanged")
    );
}

#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn workspace_a_cannot_propose_or_cancel_pending_changes_on_workspace_bs_contract() {
    let (app, state) = test_app().await;
    let (_workspace_a, token_a) = provision_workspace(&state, "contract-pending-isolation-a").await;
    let (_workspace_b, token_b) = provision_workspace(&state, "contract-pending-isolation-b").await;
    let (_property_id, unit_id) = create_unit_via_http(&app, &token_b).await;
    let created = create_contract(
        &app,
        &token_b,
        &unit_id,
        "2027-01-01",
        Some("2027-12-31"),
        json!([new_tenant_party("Jan", true)]),
    )
    .await;
    let contract_id = json_body(created).await["id"].as_str().unwrap().to_string();

    for (method, uri) in [
        (
            "POST",
            format!("/rental-contracts/{contract_id}/pending-ends-on-change"),
        ),
        (
            "DELETE",
            format!("/rental-contracts/{contract_id}/pending-ends-on-change"),
        ),
        (
            "POST",
            format!("/rental-contracts/{contract_id}/pending-payment-due-day-change"),
        ),
        (
            "DELETE",
            format!("/rental-contracts/{contract_id}/pending-payment-due-day-change"),
        ),
    ] {
        let body = if method == "POST" && uri.contains("ends-on") {
            Some(json!({ "endsOn": "2028-01-01", "note": "Reason" }))
        } else if method == "POST" {
            Some(json!({ "paymentDueDay": 20, "note": "Reason" }))
        } else {
            None
        };
        let response = app
            .clone()
            .oneshot(request(method, &uri, &token_a, body))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::NOT_FOUND, "{method} {uri}");
        assert_eq!(
            json_body(response).await["error"]["code"],
            "contract_not_found"
        );
    }
}

#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn update_rechecks_overlap_and_rejects_a_conflicting_period() {
    let (app, state) = test_app().await;
    let (_workspace_id, token) = provision_workspace(&state, "contract-update-overlap").await;
    let (_property_id, unit_id) = create_unit_via_http(&app, &token).await;

    let first = create_contract(
        &app,
        &token,
        &unit_id,
        "2027-01-01",
        Some("2027-06-30"),
        json!([new_tenant_party("First", true)]),
    )
    .await;
    let _first_id = json_body(first).await["id"].as_str().unwrap().to_string();

    let second = create_contract(
        &app,
        &token,
        &unit_id,
        "2027-07-01",
        Some("2027-12-31"),
        json!([new_tenant_party("Second", true)]),
    )
    .await;
    let second_id = json_body(second).await["id"].as_str().unwrap().to_string();

    // Moving the second contract's start date earlier to overlap the
    // first's fixed period must fail — `startsOn` is still directly
    // editable via `PATCH` (only `endsOn`/`monthlyRentAmountMinor`/
    // `paymentDueDay` are locked once signed), so this is the only field
    // left that can still trigger a conflict through this endpoint.
    let mut moved_earlier_payload =
        sample_contract_request(&unit_id, "2027-06-01", Some("2027-12-31"), json!([]));
    moved_earlier_payload["contractNumber"] = json!(null);
    let response = app
        .clone()
        .oneshot(request(
            "PATCH",
            &format!("/rental-contracts/{second_id}"),
            &token,
            Some(moved_earlier_payload),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::CONFLICT);
    assert_eq!(
        json_body(response).await["error"]["code"],
        "contract_period_conflict"
    );
}

#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn update_rejects_a_cancelled_contract_and_an_archived_unit() {
    let (app, state) = test_app().await;
    let (_workspace_id, token) = provision_workspace(&state, "contract-update-invalid").await;
    let (_property_id, unit_id) = create_unit_via_http(&app, &token).await;

    let cancelled = create_contract(
        &app,
        &token,
        &unit_id,
        "2027-01-01",
        Some("2027-12-31"),
        json!([new_tenant_party("Jan", true)]),
    )
    .await;
    let cancelled_id = json_body(cancelled).await["id"]
        .as_str()
        .unwrap()
        .to_string();
    app.clone()
        .oneshot(request(
            "POST",
            &format!("/rental-contracts/{cancelled_id}/cancel"),
            &token,
            None,
        ))
        .await
        .unwrap();

    let response = app
        .clone()
        .oneshot(request(
            "PATCH",
            &format!("/rental-contracts/{cancelled_id}"),
            &token,
            Some(sample_contract_request(
                &unit_id,
                "2027-01-01",
                Some("2027-12-31"),
                json!([]),
            )),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::CONFLICT);
    assert_eq!(
        json_body(response).await["error"]["code"],
        "invalid_contract_transition"
    );

    // Any edit at all on an already-archived unit's contract must be
    // rejected — the unit-active check runs unconditionally on every
    // update, regardless of which (still-editable) field actually
    // changed. Extending `endsOn` itself to "resurrect" occupancy into the
    // present/future — this test's original scenario — is no longer even
    // reachable through `update` now that `endsOn` is locked once a
    // contract is signed (see `update_rejects_changes_to_locked_fields`).
    let (_property_id2, unit_id2) = create_unit_via_http(&app, &token).await;
    let ended = create_contract(
        &app,
        &token,
        &unit_id2,
        "2020-01-01",
        Some("2020-12-31"),
        json!([new_tenant_party("Past", true)]),
    )
    .await;
    let ended_id = json_body(ended).await["id"].as_str().unwrap().to_string();
    let archive_response = app
        .clone()
        .oneshot(request(
            "POST",
            &format!("/units/{unit_id2}/archive"),
            &token,
            None,
        ))
        .await
        .unwrap();
    assert_eq!(archive_response.status(), StatusCode::OK);

    let mut noted_payload =
        sample_contract_request(&unit_id2, "2020-01-01", Some("2020-12-31"), json!([]));
    noted_payload["note"] = json!("Trying to edit anyway");
    let noted_response = app
        .clone()
        .oneshot(request(
            "PATCH",
            &format!("/rental-contracts/{ended_id}"),
            &token,
            Some(noted_payload),
        ))
        .await
        .unwrap();
    assert_eq!(noted_response.status(), StatusCode::CONFLICT);
    assert_eq!(
        json_body(noted_response).await["error"]["code"],
        "unit_archived"
    );
}

// ---------------------------------------------------------------------
// Lifecycle: cancel, terminate
// ---------------------------------------------------------------------

#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn cancels_a_future_contract_and_frees_the_period() {
    let (app, state) = test_app().await;
    let (_workspace_id, token) = provision_workspace(&state, "contract-cancel").await;
    let (_property_id, unit_id) = create_unit_via_http(&app, &token).await;

    let created = create_contract(
        &app,
        &token,
        &unit_id,
        "2027-01-01",
        Some("2027-12-31"),
        json!([new_tenant_party("Jan", true)]),
    )
    .await;
    let contract_id = json_body(created).await["id"].as_str().unwrap().to_string();

    let cancel_response = app
        .clone()
        .oneshot(request(
            "POST",
            &format!("/rental-contracts/{contract_id}/cancel"),
            &token,
            None,
        ))
        .await
        .unwrap();
    assert_eq!(cancel_response.status(), StatusCode::OK);
    assert_eq!(json_body(cancel_response).await["status"], "cancelled");

    // The now-cancelled period no longer blocks a new overlapping contract.
    let overlapping = create_contract(
        &app,
        &token,
        &unit_id,
        "2027-06-01",
        Some("2027-12-31"),
        json!([new_tenant_party("New", true)]),
    )
    .await;
    assert_eq!(overlapping.status(), StatusCode::CREATED);
}

#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn cancel_rejects_a_future_contract_with_money_held_as_deposit() {
    let (app, state) = test_app().await;
    let (_workspace_id, token) = provision_workspace(&state, "contract-cancel-held-deposit").await;
    let (_property_id, unit_id) = create_unit_via_http(&app, &token).await;
    let created = create_contract(
        &app,
        &token,
        &unit_id,
        "2027-01-01",
        Some("2027-12-31"),
        json!([new_tenant_party("Jan", true)]),
    )
    .await;
    let contract_id = json_body(created).await["id"].as_str().unwrap().to_string();

    let deposit_response = app
        .clone()
        .oneshot(request(
            "POST",
            &format!("/rental-contracts/{contract_id}/deposit-transactions"),
            &token,
            Some(json!({
                "kind": "receipt", "amountMinor": 500_000, "occurredOn": "2027-01-02",
                "reason": null, "reversesTransactionId": null,
            })),
        ))
        .await
        .unwrap();
    assert_eq!(deposit_response.status(), StatusCode::CREATED);

    let cancel_response = app
        .clone()
        .oneshot(request(
            "POST",
            &format!("/rental-contracts/{contract_id}/cancel"),
            &token,
            None,
        ))
        .await
        .unwrap();
    assert_eq!(cancel_response.status(), StatusCode::CONFLICT);
    assert_eq!(
        json_body(cancel_response).await["error"]["code"],
        "contract_has_held_deposit"
    );
}

#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn terminates_a_current_contract_and_preserves_the_planned_end_date() {
    let (app, state) = test_app().await;
    let (_workspace_id, token) = provision_workspace(&state, "contract-terminate").await;
    let (_property_id, unit_id) = create_unit_via_http(&app, &token).await;

    let created = create_contract(
        &app,
        &token,
        &unit_id,
        "2027-01-01",
        Some("2027-12-31"),
        json!([new_tenant_party("Jan", true)]),
    )
    .await;
    let contract_id = json_body(created).await["id"].as_str().unwrap().to_string();

    let terminate_response = app
        .clone()
        .oneshot(request(
            "POST",
            &format!("/rental-contracts/{contract_id}/terminate"),
            &token,
            Some(json!({ "terminatedOn": "2027-06-30" })),
        ))
        .await
        .unwrap();
    assert_eq!(terminate_response.status(), StatusCode::OK);
    let body = json_body(terminate_response).await;
    assert_eq!(body["status"], "terminated");
    assert_eq!(body["terminatedOn"], "2027-06-30");
    assert_eq!(
        body["endsOn"], "2027-12-31",
        "the planned end date must be preserved"
    );

    // A new contract can now start right after the termination date.
    let after = create_contract(
        &app,
        &token,
        &unit_id,
        "2027-07-01",
        Some("2027-12-31"),
        json!([new_tenant_party("New", true)]),
    )
    .await;
    assert_eq!(after.status(), StatusCode::CREATED);
}

/// Regression test for a bug found by review of commit f5fe9d7:
/// `list_current_units_for_persons` must require `starts_on <= CURRENT_DATE`
/// on its terminated branch, same as its confirmed branch — a contract
/// terminated before it ever started (a future tenancy called off early)
/// must not be reported as who occupies the unit *today*, even though it
/// correctly still blocks unit/property archival (see
/// `unit_has_current_or_future_contract`, which deliberately has no such
/// guard). A terminated contract that *has* already started but whose
/// `terminatedOn` is still in the future (notice given, not yet moved out)
/// must still show up, which is the entire point of that OR branch.
#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn a_contract_terminated_before_it_started_is_not_reported_as_current_occupancy() {
    let (app, state) = test_app().await;
    let (_workspace_id, token) =
        provision_workspace(&state, "contract-terminated-before-start").await;
    let (_property_id, unit_id) = create_unit_via_http(&app, &token).await;
    let person_id = create_person_via_http(&app, &token, "Future").await;

    let created = create_contract(
        &app,
        &token,
        &unit_id,
        "2099-01-01",
        Some("2099-12-31"),
        json!([existing_tenant_party(&person_id, true)]),
    )
    .await;
    let contract_id = json_body(created).await["id"].as_str().unwrap().to_string();

    let terminate_response = app
        .clone()
        .oneshot(request(
            "POST",
            &format!("/rental-contracts/{contract_id}/terminate"),
            &token,
            Some(json!({ "terminatedOn": "2099-06-30" })),
        ))
        .await
        .unwrap();
    assert_eq!(terminate_response.status(), StatusCode::OK);

    let person_list = app
        .clone()
        .oneshot(request("GET", "/people", &token, None))
        .await
        .unwrap();
    let people = json_body(person_list).await;
    let person = people["people"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["id"] == person_id)
        .unwrap();
    assert!(
        person["currentUnitName"].is_null(),
        "a contract terminated before its starts_on has passed must not count as current occupancy"
    );
}

/// A person can legitimately be a tenant on more than one currently
/// occupied unit at once (e.g. an apartment and a separately rented
/// garage). The people list only ever shows one "current unit" per row, but
/// `additionalCurrentUnitsCount` must still surface that a second one
/// exists rather than silently dropping it.
#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn a_person_with_two_concurrent_contracts_reports_an_additional_units_count() {
    let (app, state) = test_app().await;
    let (_workspace_id, token) = provision_workspace(&state, "person-concurrent-units").await;
    let (_property_a, unit_a) = create_unit_via_http(&app, &token).await;
    let (_property_b, unit_b) = create_unit_via_http(&app, &token).await;
    let person_id = create_person_via_http(&app, &token, "Dual").await;

    let today = Utc::now().date_naive();
    let first = create_contract(
        &app,
        &token,
        &unit_a,
        &today.to_string(),
        None,
        json!([existing_tenant_party(&person_id, true)]),
    )
    .await;
    assert_eq!(first.status(), StatusCode::CREATED);

    let second = create_contract(
        &app,
        &token,
        &unit_b,
        &today.to_string(),
        None,
        json!([existing_tenant_party(&person_id, true)]),
    )
    .await;
    assert_eq!(second.status(), StatusCode::CREATED);

    let person_list = app
        .clone()
        .oneshot(request("GET", "/people", &token, None))
        .await
        .unwrap();
    let people = json_body(person_list).await;
    let person = people["people"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["id"] == person_id)
        .unwrap();
    assert!(person["currentUnitName"].is_string());
    assert_eq!(person["additionalCurrentUnitsCount"], 1);
}

/// A person who is a party on a contract that currently occupies (or will
/// occupy) a unit must not be archivable — archiving would make a current
/// or upcoming tenant's contact record read-only, mirroring the unit/
/// property archive-blocking rule.
#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn archiving_a_person_with_a_current_or_future_contract_is_rejected() {
    let (app, state) = test_app().await;
    let (_workspace_id, token) = provision_workspace(&state, "person-archive-blocked").await;
    let (_property_id, unit_id) = create_unit_via_http(&app, &token).await;
    let person_id = create_person_via_http(&app, &token, "Tenant").await;

    let created = create_contract(
        &app,
        &token,
        &unit_id,
        "2099-01-01",
        None,
        json!([existing_tenant_party(&person_id, true)]),
    )
    .await;
    assert_eq!(created.status(), StatusCode::CREATED);

    let archive_response = app
        .clone()
        .oneshot(request(
            "POST",
            &format!("/people/{person_id}/archive"),
            &token,
            None,
        ))
        .await
        .unwrap();
    assert_eq!(archive_response.status(), StatusCode::CONFLICT);
    assert_eq!(
        json_body(archive_response).await["error"]["code"],
        "person_has_current_or_future_contract"
    );
}

#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn a_terminated_contract_cannot_be_cancelled_and_a_cancelled_one_cannot_be_terminated() {
    let (app, state) = test_app().await;
    let (_workspace_id, token) = provision_workspace(&state, "contract-invalid-transition").await;
    let (_property_id, unit_id) = create_unit_via_http(&app, &token).await;

    let terminated = create_contract(
        &app,
        &token,
        &unit_id,
        "2027-01-01",
        Some("2027-12-31"),
        json!([new_tenant_party("Jan", true)]),
    )
    .await;
    let terminated_id = json_body(terminated).await["id"]
        .as_str()
        .unwrap()
        .to_string();
    app.clone()
        .oneshot(request(
            "POST",
            &format!("/rental-contracts/{terminated_id}/terminate"),
            &token,
            Some(json!({ "terminatedOn": "2027-06-30" })),
        ))
        .await
        .unwrap();

    let cancel_after_terminate = app
        .clone()
        .oneshot(request(
            "POST",
            &format!("/rental-contracts/{terminated_id}/cancel"),
            &token,
            None,
        ))
        .await
        .unwrap();
    assert_eq!(cancel_after_terminate.status(), StatusCode::CONFLICT);
    assert_eq!(
        json_body(cancel_after_terminate).await["error"]["code"],
        "invalid_contract_transition"
    );

    let (_property_id2, unit_id2) = create_unit_via_http(&app, &token).await;
    let cancelled = create_contract(
        &app,
        &token,
        &unit_id2,
        "2027-01-01",
        None,
        json!([new_tenant_party("Eva", true)]),
    )
    .await;
    let cancelled_id = json_body(cancelled).await["id"]
        .as_str()
        .unwrap()
        .to_string();
    app.clone()
        .oneshot(request(
            "POST",
            &format!("/rental-contracts/{cancelled_id}/cancel"),
            &token,
            None,
        ))
        .await
        .unwrap();

    let terminate_after_cancel = app
        .clone()
        .oneshot(request(
            "POST",
            &format!("/rental-contracts/{cancelled_id}/terminate"),
            &token,
            Some(json!({ "terminatedOn": "2027-06-01" })),
        ))
        .await
        .unwrap();
    assert_eq!(terminate_after_cancel.status(), StatusCode::CONFLICT);
    assert_eq!(
        json_body(terminate_after_cancel).await["error"]["code"],
        "invalid_contract_transition"
    );
}

// ---------------------------------------------------------------------
// Unit contract listing and archive interaction
// ---------------------------------------------------------------------

#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn lists_a_units_contracts_and_blocks_archival_while_current_or_future() {
    let (app, state) = test_app().await;
    let (_workspace_id, token) = provision_workspace(&state, "contract-unit-listing").await;
    let (property_id, unit_id) = create_unit_via_http(&app, &token).await;

    let created = create_contract(
        &app,
        &token,
        &unit_id,
        "2099-01-01",
        None,
        json!([new_tenant_party("Future", true)]),
    )
    .await;
    assert_eq!(created.status(), StatusCode::CREATED);

    let unit_contracts = app
        .clone()
        .oneshot(request(
            "GET",
            &format!("/units/{unit_id}/rental-contracts"),
            &token,
            None,
        ))
        .await
        .unwrap();
    assert_eq!(unit_contracts.status(), StatusCode::OK);
    let body = json_body(unit_contracts).await;
    assert_eq!(body["contracts"].as_array().unwrap().len(), 1);
    assert_eq!(body["contracts"][0]["temporalState"], "upcoming");

    let archive_unit_response = app
        .clone()
        .oneshot(request(
            "POST",
            &format!("/units/{unit_id}/archive"),
            &token,
            None,
        ))
        .await
        .unwrap();
    assert_eq!(archive_unit_response.status(), StatusCode::CONFLICT);
    assert_eq!(
        json_body(archive_unit_response).await["error"]["code"],
        "unit_has_current_or_future_contract"
    );

    let archive_property_response = app
        .clone()
        .oneshot(request(
            "POST",
            &format!("/properties/{property_id}/archive"),
            &token,
            Some(json!({ "cascadeArchiveUnits": true })),
        ))
        .await
        .unwrap();
    assert_eq!(archive_property_response.status(), StatusCode::CONFLICT);
    assert_eq!(
        json_body(archive_property_response).await["error"]["code"],
        "property_has_current_or_future_contract"
    );
}

#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn historical_contracts_do_not_block_unit_or_property_archival() {
    let (app, state) = test_app().await;
    let (_workspace_id, token) = provision_workspace(&state, "contract-historical-archive").await;
    let (property_id, unit_id) = create_unit_via_http(&app, &token).await;

    let created = create_contract(
        &app,
        &token,
        &unit_id,
        "2020-01-01",
        Some("2020-12-31"),
        json!([new_tenant_party("Past", true)]),
    )
    .await;
    assert_eq!(created.status(), StatusCode::CREATED);

    let archive_unit_response = app
        .clone()
        .oneshot(request(
            "POST",
            &format!("/units/{unit_id}/archive"),
            &token,
            None,
        ))
        .await
        .unwrap();
    assert_eq!(archive_unit_response.status(), StatusCode::OK);

    let archive_property_response = app
        .clone()
        .oneshot(request(
            "POST",
            &format!("/properties/{property_id}/archive"),
            &token,
            Some(json!({ "cascadeArchiveUnits": false })),
        ))
        .await
        .unwrap();
    assert_eq!(archive_property_response.status(), StatusCode::OK);
}

// ---------------------------------------------------------------------
// Authentication requirement
// ---------------------------------------------------------------------

#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn every_people_and_contract_endpoint_requires_authentication() {
    let (app, _state) = test_app().await;

    for uri in ["/people", "/rental-contracts"] {
        let response = app
            .clone()
            .oneshot(Request::builder().uri(uri).body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
        assert_eq!(
            json_body(response).await["error"]["code"],
            "authentication_required"
        );
    }
}
