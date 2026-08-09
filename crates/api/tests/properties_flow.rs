//! HTTP-level integration tests for the property and unit endpoints,
//! against a real PostgreSQL instance.
//!
//! These exercise the full request/response contract (status codes, JSON
//! error shape, camelCase field names) and — most importantly — workspace
//! isolation across every endpoint, using at least two real workspaces per
//! isolation test rather than a single-workspace happy path. See
//! `.agents/architecture.md`'s workspace-isolation rule: a resource
//! belonging to another workspace must be indistinguishable from one that
//! does not exist.
//!
//! Every test requires PostgreSQL reachable at `DATABASE_URL` (`task
//! dev:up` + `task db:migrate`) and is `#[ignore]`-gated — run via `task
//! test:integration` or `task properties:test`.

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

/// Creates a fresh user and workspace (owner membership), returning the
/// workspace id and a ready-to-use access token for that (user, workspace)
/// pair.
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

fn sample_unit_payload(name: &str, floor_number: i32) -> Value {
    json!({
        "name": name,
        "unitNumber": null,
        "unitType": "apartment",
        "floorNumber": floor_number,
        "floorLabel": null,
        "disposition": "2+kk",
        "areaM2": 48.5,
        "note": null,
    })
}

async fn create_property(
    app: &axum::Router,
    token: &str,
    property: Value,
    units: Value,
) -> axum::response::Response {
    app.clone()
        .oneshot(request(
            "POST",
            "/properties",
            token,
            Some(json!({ "property": property, "units": units })),
        ))
        .await
        .unwrap()
}

// ---------------------------------------------------------------------
// POST /properties
// ---------------------------------------------------------------------

#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn creates_a_property_without_units() {
    let (app, state) = test_app().await;
    let (_workspace_id, token) = provision_workspace(&state, "create-no-units").await;

    let response = create_property(
        &app,
        &token,
        sample_property_payload("Dům Křižíkova"),
        json!([]),
    )
    .await;

    assert_eq!(response.status(), StatusCode::CREATED);
    let body = json_body(response).await;
    assert_eq!(body["name"], "Dům Křižíkova");
    assert_eq!(body["formattedAddress"], "Křižíkova 18, 18600 Praha");
    assert_eq!(body["units"].as_array().unwrap().len(), 0);
    assert_eq!(body["status"], "active");
}

#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn creates_a_property_with_multiple_units_on_different_floors() {
    let (app, state) = test_app().await;
    let (_workspace_id, token) = provision_workspace(&state, "create-multi-units").await;

    let response = create_property(
        &app,
        &token,
        sample_property_payload("Dům Křižíkova"),
        json!([
            sample_unit_payload("Přízemí vlevo", 0),
            sample_unit_payload("Byt 2", 1),
        ]),
    )
    .await;

    assert_eq!(response.status(), StatusCode::CREATED);
    let body = json_body(response).await;
    let units = body["units"].as_array().unwrap();
    assert_eq!(units.len(), 2);
    // Ordered by floor then name: ground floor before first floor.
    assert_eq!(units[0]["name"], "Přízemí vlevo");
    assert_eq!(units[1]["name"], "Byt 2");
}

#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn rejects_an_invalid_property_with_field_level_details() {
    let (app, state) = test_app().await;
    let (_workspace_id, token) = provision_workspace(&state, "create-invalid").await;

    let mut property = sample_property_payload("");
    property["countryCode"] = json!("XYZ");

    let response = create_property(&app, &token, property, json!([])).await;

    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    let body = json_body(response).await;
    assert_eq!(body["error"]["code"], "validation_failed");
    let fields: Vec<String> = body["error"]["details"]["fields"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f["field"].as_str().unwrap().to_string())
        .collect();
    assert!(fields.contains(&"name".to_string()));
    assert!(fields.contains(&"countryCode".to_string()));
}

#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn rejects_a_creation_request_over_the_units_cap_without_persisting_anything() {
    let (app, state) = test_app().await;
    let (workspace_id, token) = provision_workspace(&state, "create-too-many-units").await;

    let units: Vec<Value> = (0..=domain::unit::MAX_UNITS_PER_CREATE_REQUEST)
        .map(|i| sample_unit_payload(&format!("Byt {i}"), 0))
        .collect();

    let response = create_property(
        &app,
        &token,
        sample_property_payload("Too Many Units House"),
        json!(units),
    )
    .await;

    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    let body = json_body(response).await;
    assert_eq!(body["error"]["code"], "validation_failed");
    let fields: Vec<String> = body["error"]["details"]["fields"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f["field"].as_str().unwrap().to_string())
        .collect();
    assert!(fields.contains(&"units".to_string()));

    let properties = db::properties::list_active_for_workspace(&state.db_pool, workspace_id)
        .await
        .unwrap();
    assert!(properties.is_empty());
}

#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn rejects_an_invalid_unit_with_an_indexed_field_path() {
    let (app, state) = test_app().await;
    let (_workspace_id, token) = provision_workspace(&state, "create-invalid-unit").await;

    let mut bad_unit = sample_unit_payload("", 0);
    bad_unit["unitType"] = json!("castle");

    let response = create_property(
        &app,
        &token,
        sample_property_payload("Dům Křižíkova"),
        json!([bad_unit]),
    )
    .await;

    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    let body = json_body(response).await;
    let fields: Vec<String> = body["error"]["details"]["fields"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f["field"].as_str().unwrap().to_string())
        .collect();
    assert!(fields.contains(&"units[0].name".to_string()));
    assert!(fields.contains(&"units[0].unitType".to_string()));
}

#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn rejects_duplicate_unit_names_within_one_request_and_persists_nothing() {
    let (app, state) = test_app().await;
    let (workspace_id, token) = provision_workspace(&state, "create-dup-units").await;

    let response = create_property(
        &app,
        &token,
        sample_property_payload("Dům Křižíkova"),
        json!([
            sample_unit_payload("Byt 1", 0),
            sample_unit_payload("byt 1", 0),
        ]),
    )
    .await;

    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    let body = json_body(response).await;
    assert_eq!(body["error"]["code"], "validation_failed");

    let properties = db::properties::list_active_for_workspace(&state.db_pool, workspace_id)
        .await
        .unwrap();
    assert!(
        properties.is_empty(),
        "no property must be persisted when unit validation fails"
    );
}

// ---------------------------------------------------------------------
// GET /properties, GET /properties/:id — workspace isolation
// ---------------------------------------------------------------------

#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn workspace_a_cannot_list_or_read_workspace_bs_property() {
    let (app, state) = test_app().await;
    let (_workspace_a, token_a) = provision_workspace(&state, "isolation-a").await;
    let (_workspace_b, token_b) = provision_workspace(&state, "isolation-b").await;

    let created = create_property(
        &app,
        &token_b,
        sample_property_payload("Workspace B's property"),
        json!([]),
    )
    .await;
    let created_body = json_body(created).await;
    let property_id = created_body["id"].as_str().unwrap();

    // Workspace A's list must never include workspace B's property.
    let list_response = app
        .clone()
        .oneshot(request("GET", "/properties", &token_a, None))
        .await
        .unwrap();
    let list_body = json_body(list_response).await;
    let listed_ids: Vec<&str> = list_body["properties"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["id"].as_str().unwrap())
        .collect();
    assert!(!listed_ids.contains(&property_id));

    // Workspace A reading workspace B's property directly by id must be a
    // 404, not a 403 — indistinguishable from a nonexistent property.
    let detail_response = app
        .clone()
        .oneshot(request(
            "GET",
            &format!("/properties/{property_id}"),
            &token_a,
            None,
        ))
        .await
        .unwrap();
    assert_eq!(detail_response.status(), StatusCode::NOT_FOUND);
    let detail_body = json_body(detail_response).await;
    assert_eq!(detail_body["error"]["code"], "property_not_found");

    // But workspace B itself can still read it.
    let owner_response = app
        .clone()
        .oneshot(request(
            "GET",
            &format!("/properties/{property_id}"),
            &token_b,
            None,
        ))
        .await
        .unwrap();
    assert_eq!(owner_response.status(), StatusCode::OK);
}

fn new_tenant_party(first_name: &str, is_primary: bool) -> Value {
    json!({
        "type": "new",
        "person": {
            "firstName": first_name,
            "lastName": "Nováková",
            "email": format!("{first_name}-{}@example.test", Uuid::new_v4()),
            "phone": null,
            "dateOfBirth": null,
            "address": null,
            "note": null,
        },
        "isPrimaryContact": is_primary,
    })
}

fn sample_contract_request(unit_id: &str, starts_on: &str, parties: Value) -> Value {
    json!({
        "unitId": unit_id,
        "contractNumber": "2027-001",
        "startsOn": starts_on,
        "endsOn": null,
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
    parties: Value,
) -> axum::response::Response {
    app.clone()
        .oneshot(request(
            "POST",
            "/rental-contracts",
            token,
            Some(sample_contract_request(unit_id, starts_on, parties)),
        ))
        .await
        .unwrap()
}

/// The property-detail endpoint's `units[].currentTenant` is derived on
/// every read from whichever contract currently occupies the unit — never
/// stored on the unit itself (see CLAUDE.md's "Properties and units" rule).
#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn property_detail_derives_each_units_current_tenant() {
    let (app, state) = test_app().await;
    let (_workspace, token) = provision_workspace(&state, "current-tenant").await;

    let created = create_property(
        &app,
        &token,
        sample_property_payload("Dům Křižíkova"),
        json!([
            sample_unit_payload("Byt 1", 0),
            sample_unit_payload("Byt 2", 1)
        ]),
    )
    .await;
    let created_body = json_body(created).await;
    let property_id = created_body["id"].as_str().unwrap().to_string();
    let occupied_unit_id = created_body["units"][0]["id"].as_str().unwrap().to_string();
    let vacant_unit_id = created_body["units"][1]["id"].as_str().unwrap().to_string();

    // Freshly created units have no contract yet, so no tenant either.
    for unit in created_body["units"].as_array().unwrap() {
        assert!(unit["currentTenant"].is_null());
    }

    let today = Utc::now().date_naive().to_string();
    let contract_response = create_contract(
        &app,
        &token,
        &occupied_unit_id,
        &today,
        json!([new_tenant_party("Jana", true)]),
    )
    .await;
    assert_eq!(contract_response.status(), StatusCode::CREATED);
    let contract_id = json_body(contract_response).await["id"]
        .as_str()
        .unwrap()
        .to_string();

    let detail_response = app
        .clone()
        .oneshot(request(
            "GET",
            &format!("/properties/{property_id}"),
            &token,
            None,
        ))
        .await
        .unwrap();
    let detail_body = json_body(detail_response).await;
    let units = detail_body["units"].as_array().unwrap();
    let occupied = units
        .iter()
        .find(|unit| unit["id"] == occupied_unit_id)
        .unwrap();
    let vacant = units
        .iter()
        .find(|unit| unit["id"] == vacant_unit_id)
        .unwrap();

    assert_eq!(occupied["currentTenant"]["contractId"], contract_id);
    assert_eq!(occupied["currentTenant"]["firstName"], "Jana");
    assert_eq!(occupied["currentTenant"]["lastName"], "Nováková");
    assert!(vacant["currentTenant"].is_null());
}

#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn workspace_a_cannot_update_or_archive_workspace_bs_property() {
    let (app, state) = test_app().await;
    let (_workspace_a, token_a) = provision_workspace(&state, "isolation-update-a").await;
    let (_workspace_b, token_b) = provision_workspace(&state, "isolation-update-b").await;

    let created = create_property(
        &app,
        &token_b,
        sample_property_payload("Workspace B's property"),
        json!([]),
    )
    .await;
    let property_id = json_body(created).await["id"].as_str().unwrap().to_string();

    let update_response = app
        .clone()
        .oneshot(request(
            "PATCH",
            &format!("/properties/{property_id}"),
            &token_a,
            Some(sample_property_payload("Renamed by workspace A")),
        ))
        .await
        .unwrap();
    assert_eq!(update_response.status(), StatusCode::NOT_FOUND);

    let archive_response = app
        .clone()
        .oneshot(request(
            "POST",
            &format!("/properties/{property_id}/archive"),
            &token_a,
            Some(json!({ "cascadeArchiveUnits": false })),
        ))
        .await
        .unwrap();
    assert_eq!(archive_response.status(), StatusCode::NOT_FOUND);

    // Confirm workspace B's property really is untouched.
    let still_theirs = app
        .clone()
        .oneshot(request(
            "GET",
            &format!("/properties/{property_id}"),
            &token_b,
            None,
        ))
        .await
        .unwrap();
    let still_theirs_body = json_body(still_theirs).await;
    assert_eq!(still_theirs_body["name"], "Workspace B's property");
    assert_eq!(still_theirs_body["status"], "active");
}

#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn workspace_a_cannot_create_read_update_or_archive_a_unit_under_workspace_bs_property() {
    let (app, state) = test_app().await;
    let (_workspace_a, token_a) = provision_workspace(&state, "isolation-unit-a").await;
    let (_workspace_b, token_b) = provision_workspace(&state, "isolation-unit-b").await;

    let created = create_property(
        &app,
        &token_b,
        sample_property_payload("Workspace B's property"),
        json!([sample_unit_payload("Byt 1", 0)]),
    )
    .await;
    let created_body = json_body(created).await;
    let property_id = created_body["id"].as_str().unwrap().to_string();
    let unit_id = created_body["units"][0]["id"].as_str().unwrap().to_string();

    // Cannot create a unit under another workspace's property.
    let create_response = app
        .clone()
        .oneshot(request(
            "POST",
            &format!("/properties/{property_id}/units"),
            &token_a,
            Some(sample_unit_payload("Byt 2", 1)),
        ))
        .await
        .unwrap();
    assert_eq!(create_response.status(), StatusCode::NOT_FOUND);
    let create_body = json_body(create_response).await;
    assert_eq!(create_body["error"]["code"], "property_not_found");

    // Cannot list, read, update, or archive the existing unit either.
    let list_response = app
        .clone()
        .oneshot(request(
            "GET",
            &format!("/properties/{property_id}/units"),
            &token_a,
            None,
        ))
        .await
        .unwrap();
    assert_eq!(list_response.status(), StatusCode::NOT_FOUND);

    let get_response = app
        .clone()
        .oneshot(request("GET", &format!("/units/{unit_id}"), &token_a, None))
        .await
        .unwrap();
    assert_eq!(get_response.status(), StatusCode::NOT_FOUND);
    let get_body = json_body(get_response).await;
    assert_eq!(get_body["error"]["code"], "unit_not_found");

    let update_response = app
        .clone()
        .oneshot(request(
            "PATCH",
            &format!("/units/{unit_id}"),
            &token_a,
            Some(sample_unit_payload("Renamed", 0)),
        ))
        .await
        .unwrap();
    assert_eq!(update_response.status(), StatusCode::NOT_FOUND);

    let archive_response = app
        .clone()
        .oneshot(request(
            "POST",
            &format!("/units/{unit_id}/archive"),
            &token_a,
            None,
        ))
        .await
        .unwrap();
    assert_eq!(archive_response.status(), StatusCode::NOT_FOUND);

    // Still active and unchanged from workspace B's point of view.
    let still_theirs = app
        .clone()
        .oneshot(request("GET", &format!("/units/{unit_id}"), &token_b, None))
        .await
        .unwrap();
    let still_theirs_body = json_body(still_theirs).await;
    assert_eq!(still_theirs_body["name"], "Byt 1");
    assert_eq!(still_theirs_body["status"], "active");
}

// ---------------------------------------------------------------------
// Archive behavior
// ---------------------------------------------------------------------

#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn archiving_a_property_with_active_units_requires_cascade_confirmation() {
    let (app, state) = test_app().await;
    let (_workspace_id, token) = provision_workspace(&state, "archive-no-cascade").await;

    let created = create_property(
        &app,
        &token,
        sample_property_payload("Dům Křižíkova"),
        json!([sample_unit_payload("Byt 1", 0)]),
    )
    .await;
    let property_id = json_body(created).await["id"].as_str().unwrap().to_string();

    let response = app
        .clone()
        .oneshot(request(
            "POST",
            &format!("/properties/{property_id}/archive"),
            &token,
            Some(json!({ "cascadeArchiveUnits": false })),
        ))
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::CONFLICT);
    let body = json_body(response).await;
    assert_eq!(body["error"]["code"], "property_has_active_units");
    assert_eq!(body["error"]["details"]["activeUnitCount"], 1);
}

#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn archiving_a_property_with_cascade_archives_its_units_too() {
    let (app, state) = test_app().await;
    let (_workspace_id, token) = provision_workspace(&state, "archive-cascade").await;

    let created = create_property(
        &app,
        &token,
        sample_property_payload("Dům Křižíkova"),
        json!([
            sample_unit_payload("Byt 1", 0),
            sample_unit_payload("Byt 2", 1)
        ]),
    )
    .await;
    let property_id = json_body(created).await["id"].as_str().unwrap().to_string();

    let response = app
        .clone()
        .oneshot(request(
            "POST",
            &format!("/properties/{property_id}/archive"),
            &token,
            Some(json!({ "cascadeArchiveUnits": true })),
        ))
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::OK);
    let body = json_body(response).await;
    assert_eq!(body["status"], "archived");
    assert_eq!(
        body["units"].as_array().unwrap().len(),
        0,
        "active units list is now empty"
    );
}

#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn archiving_a_unit_is_idempotent_and_removes_it_from_the_active_list() {
    let (app, state) = test_app().await;
    let (_workspace_id, token) = provision_workspace(&state, "archive-unit-idempotent").await;

    let created = create_property(
        &app,
        &token,
        sample_property_payload("Dům Křižíkova"),
        json!([sample_unit_payload("Byt 1", 0)]),
    )
    .await;
    let created_body = json_body(created).await;
    let property_id = created_body["id"].as_str().unwrap().to_string();
    let unit_id = created_body["units"][0]["id"].as_str().unwrap().to_string();

    for _ in 0..2 {
        let response = app
            .clone()
            .oneshot(request(
                "POST",
                &format!("/units/{unit_id}/archive"),
                &token,
                None,
            ))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let body = json_body(response).await;
        assert_eq!(body["status"], "archived");
    }

    let detail_response = app
        .clone()
        .oneshot(request(
            "GET",
            &format!("/properties/{property_id}"),
            &token,
            None,
        ))
        .await
        .unwrap();
    let detail_body = json_body(detail_response).await;
    assert_eq!(detail_body["units"].as_array().unwrap().len(), 0);
}

#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn creating_a_unit_with_a_duplicate_name_via_http_returns_409() {
    let (app, state) = test_app().await;
    let (_workspace_id, token) = provision_workspace(&state, "duplicate-unit-http").await;

    let created = create_property(
        &app,
        &token,
        sample_property_payload("Dům Křižíkova"),
        json!([sample_unit_payload("Byt 1", 0)]),
    )
    .await;
    let property_id = json_body(created).await["id"].as_str().unwrap().to_string();

    let response = app
        .clone()
        .oneshot(request(
            "POST",
            &format!("/properties/{property_id}/units"),
            &token,
            Some(sample_unit_payload("byt 1", 1)),
        ))
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::CONFLICT);
    let body = json_body(response).await;
    assert_eq!(body["error"]["code"], "duplicate_unit_name");
}

// ---------------------------------------------------------------------
// Authentication requirement
// ---------------------------------------------------------------------

#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn every_property_endpoint_requires_authentication() {
    let (app, _state) = test_app().await;

    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/properties")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    let body = json_body(response).await;
    assert_eq!(body["error"]["code"], "authentication_required");
}

#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn a_malformed_property_id_in_the_path_returns_a_stable_400() {
    let (app, state) = test_app().await;
    let (_workspace_id, token) = provision_workspace(&state, "malformed-id").await;

    let response = app
        .clone()
        .oneshot(request("GET", "/properties/not-a-uuid", &token, None))
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    let body = json_body(response).await;
    assert_eq!(body["error"]["code"], "invalid_request");
}

// ---------------------------------------------------------------------
// Archived records are read-only
// ---------------------------------------------------------------------

#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn archiving_a_property_with_no_request_body_defaults_to_no_cascade() {
    let (app, state) = test_app().await;
    let (_workspace_id, token) = provision_workspace(&state, "archive-no-body").await;

    let created = create_property(
        &app,
        &token,
        sample_property_payload("Dům Křižíkova"),
        json!([]),
    )
    .await;
    let property_id = json_body(created).await["id"].as_str().unwrap().to_string();

    // No body and no Content-Type at all — every field must default.
    let response = app
        .clone()
        .oneshot(request(
            "POST",
            &format!("/properties/{property_id}/archive"),
            &token,
            None,
        ))
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::OK);
    let body = json_body(response).await;
    assert_eq!(body["status"], "archived");
}

#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn an_archived_property_cannot_be_updated_or_gain_new_units() {
    let (app, state) = test_app().await;
    let (_workspace_id, token) = provision_workspace(&state, "archived-immutable-property").await;

    let created = create_property(
        &app,
        &token,
        sample_property_payload("Dům Křižíkova"),
        json!([]),
    )
    .await;
    let property_id = json_body(created).await["id"].as_str().unwrap().to_string();

    let archive_response = app
        .clone()
        .oneshot(request(
            "POST",
            &format!("/properties/{property_id}/archive"),
            &token,
            Some(json!({ "cascadeArchiveUnits": false })),
        ))
        .await
        .unwrap();
    assert_eq!(archive_response.status(), StatusCode::OK);

    let update_response = app
        .clone()
        .oneshot(request(
            "PATCH",
            &format!("/properties/{property_id}"),
            &token,
            Some(sample_property_payload("Renamed after archival")),
        ))
        .await
        .unwrap();
    assert_eq!(update_response.status(), StatusCode::NOT_FOUND);
    let update_body = json_body(update_response).await;
    assert_eq!(update_body["error"]["code"], "property_not_found");

    let create_unit_response = app
        .clone()
        .oneshot(request(
            "POST",
            &format!("/properties/{property_id}/units"),
            &token,
            Some(sample_unit_payload("Byt 1", 0)),
        ))
        .await
        .unwrap();
    assert_eq!(create_unit_response.status(), StatusCode::NOT_FOUND);
    let create_unit_body = json_body(create_unit_response).await;
    assert_eq!(create_unit_body["error"]["code"], "property_not_found");
}

#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn an_archived_unit_cannot_be_updated() {
    let (app, state) = test_app().await;
    let (_workspace_id, token) = provision_workspace(&state, "archived-immutable-unit").await;

    let created = create_property(
        &app,
        &token,
        sample_property_payload("Dům Křižíkova"),
        json!([sample_unit_payload("Byt 1", 0)]),
    )
    .await;
    let created_body = json_body(created).await;
    let unit_id = created_body["units"][0]["id"].as_str().unwrap().to_string();

    let archive_response = app
        .clone()
        .oneshot(request(
            "POST",
            &format!("/units/{unit_id}/archive"),
            &token,
            None,
        ))
        .await
        .unwrap();
    assert_eq!(archive_response.status(), StatusCode::OK);

    let update_response = app
        .clone()
        .oneshot(request(
            "PATCH",
            &format!("/units/{unit_id}"),
            &token,
            Some(sample_unit_payload("Renamed", 0)),
        ))
        .await
        .unwrap();
    assert_eq!(update_response.status(), StatusCode::NOT_FOUND);
    let update_body = json_body(update_response).await;
    assert_eq!(update_body["error"]["code"], "unit_not_found");
}

#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn updating_a_unit_to_a_duplicate_name_via_http_returns_409() {
    let (app, state) = test_app().await;
    let (_workspace_id, token) = provision_workspace(&state, "update-duplicate-unit-http").await;

    let created = create_property(
        &app,
        &token,
        sample_property_payload("Dům Křižíkova"),
        json!([
            sample_unit_payload("Byt 1", 0),
            sample_unit_payload("Byt 2", 1)
        ]),
    )
    .await;
    let created_body = json_body(created).await;
    let second_unit_id = created_body["units"][1]["id"].as_str().unwrap().to_string();

    let response = app
        .clone()
        .oneshot(request(
            "PATCH",
            &format!("/units/{second_unit_id}"),
            &token,
            Some(sample_unit_payload("byt 1", 1)),
        ))
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::CONFLICT);
    let body = json_body(response).await;
    assert_eq!(body["error"]["code"], "duplicate_unit_name");
}
