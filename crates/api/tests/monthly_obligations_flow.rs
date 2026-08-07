//! HTTP-level integration tests for the monthly-obligation endpoints,
//! against a real PostgreSQL instance.
//!
//! See `properties_flow.rs`'s module doc comment for the shared
//! conventions this file follows (workspace isolation with at least two
//! real workspaces per isolation test, stable JSON error shapes).
//!
//! Every test requires PostgreSQL reachable at `DATABASE_URL` (`task
//! dev:up` + `task db:migrate`) and is `#[ignore]`-gated — run via `task
//! test:integration`.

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

async fn create_unit_via_http(app: &axum::Router, token: &str) -> String {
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
    body["units"][0]["id"].as_str().unwrap().to_string()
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

/// Creates a property, a unit, and a confirmed rental contract on it via
/// the real HTTP API, returning the contract's id — the parent every
/// monthly-obligation test needs. Always starts 2027-01-01, indefinite,
/// 1,450,000 minor units/month, CZK.
async fn create_contract_via_http(app: &axum::Router, token: &str) -> String {
    let unit_id = create_unit_via_http(app, token).await;
    let response = app
        .clone()
        .oneshot(request(
            "POST",
            "/rental-contracts",
            token,
            Some(json!({
                "unitId": unit_id,
                "contractNumber": "2027-001",
                "startsOn": "2027-01-01",
                "endsOn": null,
                "monthlyRentAmountMinor": 1_450_000,
                "currencyCode": "CZK",
                "paymentDueDay": 15,
                "requiredDepositAmountMinor": 2_900_000,
                "note": null,
                "parties": [new_tenant_party("Jan", true)],
            })),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::CREATED);
    json_body(response).await["id"]
        .as_str()
        .unwrap()
        .to_string()
}

async fn create_water_charge(app: &axum::Router, token: &str, contract_id: &str) -> Value {
    let response = app
        .clone()
        .oneshot(request(
            "POST",
            &format!("/rental-contracts/{contract_id}/recurring-charges"),
            token,
            Some(json!({
                "category": "water",
                "customLabel": null,
                "amountMinor": 25_000,
                "currencyCode": "CZK",
                "validFrom": "2027-01-01",
                "validTo": null,
                "dueDay": 15,
                "participatesInSettlement": true,
            })),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::CREATED);
    json_body(response).await
}

async fn generate_obligations(
    app: &axum::Router,
    token: &str,
    contract_id: &str,
    period: &str,
) -> axum::response::Response {
    app.clone()
        .oneshot(request(
            "POST",
            &format!("/rental-contracts/{contract_id}/obligations/generate"),
            token,
            Some(json!({ "period": period })),
        ))
        .await
        .unwrap()
}

async fn list_obligations(
    app: &axum::Router,
    token: &str,
    contract_id: &str,
) -> axum::response::Response {
    app.clone()
        .oneshot(request(
            "GET",
            &format!("/rental-contracts/{contract_id}/obligations"),
            token,
            None,
        ))
        .await
        .unwrap()
}

// ---------------------------------------------------------------------

#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn generates_a_rent_fallback_when_no_charge_exists() {
    let (app, state) = test_app().await;
    let (_workspace, token) = provision_workspace(&state, "obligations-fallback").await;
    let contract_id = create_contract_via_http(&app, &token).await;

    let response = generate_obligations(&app, &token, &contract_id, "2027-03-01").await;
    assert_eq!(response.status(), StatusCode::OK);
    let body = json_body(response).await;
    let obligations = body["obligations"].as_array().unwrap();
    assert_eq!(obligations.len(), 1);
    assert!(obligations[0]["recurringChargeId"].is_null());
    assert_eq!(obligations[0]["category"], "rent");
    assert_eq!(obligations[0]["amountMinor"], 1_450_000);
    assert_eq!(obligations[0]["isProrated"], false);

    let listed = json_body(list_obligations(&app, &token, &contract_id).await).await;
    assert_eq!(listed["obligations"].as_array().unwrap().len(), 1);
}

#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn generates_a_charge_based_row_alongside_the_rent_fallback() {
    let (app, state) = test_app().await;
    let (_workspace, token) = provision_workspace(&state, "obligations-charge").await;
    let contract_id = create_contract_via_http(&app, &token).await;
    let charge = create_water_charge(&app, &token, &contract_id).await;

    let response = generate_obligations(&app, &token, &contract_id, "2027-03-01").await;
    assert_eq!(response.status(), StatusCode::OK);
    let body = json_body(response).await;
    let obligations = body["obligations"].as_array().unwrap();
    assert_eq!(
        obligations.len(),
        2,
        "the rent fallback plus the water charge"
    );

    let water = obligations
        .iter()
        .find(|o| o["recurringChargeId"] == charge["id"])
        .expect("a row for the water charge");
    assert_eq!(water["amountMinor"], 25_000);
    assert_eq!(water["category"], "water");
    assert_eq!(water["participatesInSettlement"], true);
}

/// Calling generate twice for the same period must replace, not
/// accumulate, rows — the acceptance criterion this test exists for is
/// "generation is idempotent".
#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn regenerating_the_same_period_does_not_duplicate_rows() {
    let (app, state) = test_app().await;
    let (_workspace, token) = provision_workspace(&state, "obligations-idempotent").await;
    let contract_id = create_contract_via_http(&app, &token).await;
    create_water_charge(&app, &token, &contract_id).await;

    generate_obligations(&app, &token, &contract_id, "2027-03-01").await;
    let second = generate_obligations(&app, &token, &contract_id, "2027-03-01").await;
    assert_eq!(second.status(), StatusCode::OK);
    let second_body = json_body(second).await;
    assert_eq!(second_body["obligations"].as_array().unwrap().len(), 2);

    let listed = json_body(list_obligations(&app, &token, &contract_id).await).await;
    assert_eq!(listed["obligations"].as_array().unwrap().len(), 2);
}

#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn generate_rejects_a_period_not_on_the_first_of_a_month_with_field_details() {
    let (app, state) = test_app().await;
    let (_workspace, token) = provision_workspace(&state, "obligations-invalid-period").await;
    let contract_id = create_contract_via_http(&app, &token).await;

    let response = generate_obligations(&app, &token, &contract_id, "2027-03-02").await;
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    let body = json_body(response).await;
    assert_eq!(body["error"]["code"], "validation_failed");
    assert_eq!(body["error"]["details"]["fields"][0]["field"], "period");
}

#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn generate_rejects_a_period_far_outside_the_supported_year_range() {
    let (app, state) = test_app().await;
    let (_workspace, token) = provision_workspace(&state, "obligations-period-range").await;
    let contract_id = create_contract_via_http(&app, &token).await;

    let response = generate_obligations(&app, &token, &contract_id, "9999-01-01").await;
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    let body = json_body(response).await;
    assert_eq!(body["error"]["code"], "validation_failed");
    assert_eq!(body["error"]["details"]["fields"][0]["field"], "period");
}

#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn generate_rejects_a_cancelled_contract() {
    let (app, state) = test_app().await;
    let (_workspace, token) = provision_workspace(&state, "obligations-cancelled").await;
    let contract_id = create_contract_via_http(&app, &token).await;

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

    let response = generate_obligations(&app, &token, &contract_id, "2027-03-01").await;
    assert_eq!(response.status(), StatusCode::CONFLICT);
    assert_eq!(
        json_body(response).await["error"]["code"],
        "contract_cancelled"
    );
}

#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn workspace_a_cannot_generate_or_list_obligations_on_workspace_bs_contract() {
    let (app, state) = test_app().await;
    let (_workspace_a, token_a) = provision_workspace(&state, "obligations-isolation-a").await;
    let (_workspace_b, token_b) = provision_workspace(&state, "obligations-isolation-b").await;
    let contract_id = create_contract_via_http(&app, &token_b).await;

    let generate_response = generate_obligations(&app, &token_a, &contract_id, "2027-03-01").await;
    assert_eq!(generate_response.status(), StatusCode::NOT_FOUND);
    assert_eq!(
        json_body(generate_response).await["error"]["code"],
        "contract_not_found"
    );

    let list_response = list_obligations(&app, &token_a, &contract_id).await;
    assert_eq!(list_response.status(), StatusCode::NOT_FOUND);
    assert_eq!(
        json_body(list_response).await["error"]["code"],
        "contract_not_found"
    );
}

#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn every_monthly_obligation_endpoint_requires_authentication() {
    let (app, _state) = test_app().await;
    let contract_id = Uuid::new_v4();

    for (method, uri) in [
        (
            "GET",
            format!("/rental-contracts/{contract_id}/obligations"),
        ),
        (
            "POST",
            format!("/rental-contracts/{contract_id}/obligations/generate"),
        ),
    ] {
        let response = app
            .clone()
            .oneshot(
                Request::builder()
                    .method(method)
                    .uri(uri)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
        assert_eq!(
            json_body(response).await["error"]["code"],
            "authentication_required"
        );
    }
}
