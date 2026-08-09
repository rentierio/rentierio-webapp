//! HTTP-level integration tests for the one-off contract adjustment
//! endpoints, against a real PostgreSQL instance.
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
/// adjustment test needs. Always starts 2027-01-01, indefinite, 1,450,000
/// minor units/month, CZK.
async fn create_contract_via_http(app: &axum::Router, token: &str) -> String {
    create_contract_via_http_starting(app, token, "2027-01-01").await
}

/// Like [`create_contract_via_http`], but with a caller-chosen `startsOn` —
/// needed by any test that also cancels the contract, since cancellation
/// requires `startsOn` to still be in the future relative to *today*
/// (unlike every other adjustment test here, which only cares about dates
/// relative to each other, not to the real clock).
async fn create_contract_via_http_starting(
    app: &axum::Router,
    token: &str,
    starts_on: &str,
) -> String {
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
                "startsOn": starts_on,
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

fn sample_adjustment_payload(kind: &str, amount_minor: i64, effective_on: &str) -> Value {
    json!({
        "kind": kind,
        "amountMinor": amount_minor,
        "currencyCode": "CZK",
        "effectiveOn": effective_on,
        "reason": "Late payment fee",
    })
}

async fn create_adjustment(
    app: &axum::Router,
    token: &str,
    contract_id: &str,
    payload: Value,
) -> axum::response::Response {
    app.clone()
        .oneshot(request(
            "POST",
            &format!("/rental-contracts/{contract_id}/adjustments"),
            token,
            Some(payload),
        ))
        .await
        .unwrap()
}

async fn list_adjustments(
    app: &axum::Router,
    token: &str,
    contract_id: &str,
) -> axum::response::Response {
    app.clone()
        .oneshot(request(
            "GET",
            &format!("/rental-contracts/{contract_id}/adjustments"),
            token,
            None,
        ))
        .await
        .unwrap()
}

async fn edit_planned_adjustment(
    app: &axum::Router,
    token: &str,
    contract_id: &str,
    adjustment_id: &str,
    payload: Value,
) -> axum::response::Response {
    app.clone()
        .oneshot(request(
            "PATCH",
            &format!("/rental-contracts/{contract_id}/adjustments/{adjustment_id}"),
            token,
            Some(payload),
        ))
        .await
        .unwrap()
}

async fn delete_planned_adjustment(
    app: &axum::Router,
    token: &str,
    contract_id: &str,
    adjustment_id: &str,
) -> axum::response::Response {
    app.clone()
        .oneshot(request(
            "DELETE",
            &format!("/rental-contracts/{contract_id}/adjustments/{adjustment_id}"),
            token,
            None,
        ))
        .await
        .unwrap()
}

// ---------------------------------------------------------------------

#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn creates_and_lists_an_adjustment() {
    let (app, state) = test_app().await;
    let (_workspace, token) = provision_workspace(&state, "adjustments-basic").await;
    let contract_id = create_contract_via_http(&app, &token).await;

    let response = create_adjustment(
        &app,
        &token,
        &contract_id,
        sample_adjustment_payload("debit", 5_000, "2027-03-15"),
    )
    .await;
    assert_eq!(response.status(), StatusCode::CREATED);
    let body = json_body(response).await;
    assert_eq!(body["contractId"], contract_id);
    assert_eq!(body["kind"], "debit");
    assert_eq!(body["amountMinor"], 5_000);
    assert_eq!(body["currencyCode"], "CZK");
    assert_eq!(body["effectiveOn"], "2027-03-15");
    assert_eq!(body["reason"], "Late payment fee");

    let listed = json_body(list_adjustments(&app, &token, &contract_id).await).await;
    let adjustments = listed["adjustments"].as_array().unwrap();
    assert_eq!(adjustments.len(), 1);
    assert_eq!(adjustments[0]["id"], body["id"]);
}

#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn lists_multiple_adjustments_ordered_by_effective_date() {
    let (app, state) = test_app().await;
    let (_workspace, token) = provision_workspace(&state, "adjustments-order").await;
    let contract_id = create_contract_via_http(&app, &token).await;

    create_adjustment(
        &app,
        &token,
        &contract_id,
        sample_adjustment_payload("debit", 5_000, "2027-06-01"),
    )
    .await;
    create_adjustment(
        &app,
        &token,
        &contract_id,
        sample_adjustment_payload("credit", 2_000, "2027-03-01"),
    )
    .await;

    let listed = json_body(list_adjustments(&app, &token, &contract_id).await).await;
    let adjustments = listed["adjustments"].as_array().unwrap();
    assert_eq!(adjustments.len(), 2);
    assert_eq!(adjustments[0]["effectiveOn"], "2027-03-01");
    assert_eq!(adjustments[1]["effectiveOn"], "2027-06-01");
}

#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn create_rejects_a_non_positive_amount_with_field_details() {
    let (app, state) = test_app().await;
    let (_workspace, token) = provision_workspace(&state, "adjustments-amount").await;
    let contract_id = create_contract_via_http(&app, &token).await;

    let response = create_adjustment(
        &app,
        &token,
        &contract_id,
        sample_adjustment_payload("debit", 0, "2027-03-15"),
    )
    .await;
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    let body = json_body(response).await;
    assert_eq!(body["error"]["code"], "validation_failed");
    assert_eq!(
        body["error"]["details"]["fields"][0]["field"],
        "amountMinor"
    );
}

#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn create_rejects_a_blank_reason() {
    let (app, state) = test_app().await;
    let (_workspace, token) = provision_workspace(&state, "adjustments-reason").await;
    let contract_id = create_contract_via_http(&app, &token).await;

    let mut payload = sample_adjustment_payload("debit", 5_000, "2027-03-15");
    payload["reason"] = json!("   ");
    let response = create_adjustment(&app, &token, &contract_id, payload).await;
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    let body = json_body(response).await;
    assert_eq!(body["error"]["code"], "validation_failed");
    assert_eq!(body["error"]["details"]["fields"][0]["field"], "reason");
}

#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn create_rejects_a_currency_mismatch_with_the_contract() {
    let (app, state) = test_app().await;
    let (_workspace, token) = provision_workspace(&state, "adjustments-currency").await;
    let contract_id = create_contract_via_http(&app, &token).await;

    let mut payload = sample_adjustment_payload("debit", 5_000, "2027-03-15");
    payload["currencyCode"] = json!("EUR");
    let response = create_adjustment(&app, &token, &contract_id, payload).await;
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    let body = json_body(response).await;
    assert_eq!(body["error"]["code"], "validation_failed");
    assert_eq!(
        body["error"]["details"]["fields"][0]["field"],
        "currencyCode"
    );
}

#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn create_rejects_an_effective_on_before_the_contracts_starts_on() {
    let (app, state) = test_app().await;
    let (_workspace, token) = provision_workspace(&state, "adjustments-starts-on").await;
    // create_contract_via_http's contract always starts 2027-01-01.
    let contract_id = create_contract_via_http(&app, &token).await;

    let response = create_adjustment(
        &app,
        &token,
        &contract_id,
        sample_adjustment_payload("debit", 5_000, "2026-12-31"),
    )
    .await;
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    let body = json_body(response).await;
    assert_eq!(body["error"]["code"], "validation_failed");
    assert_eq!(
        body["error"]["details"]["fields"][0]["field"],
        "effectiveOn"
    );
}

#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn create_rejects_a_cancelled_contract() {
    let (app, state) = test_app().await;
    let (_workspace, token) = provision_workspace(&state, "adjustments-cancelled").await;
    // Cancellation requires startsOn to still be in the future relative to
    // today, unlike this file's other tests — a fixed future-looking date
    // like "2027-01-01" would silently stop being in the future one day.
    let future_start = (Utc::now().date_naive() + chrono::Duration::days(60)).to_string();
    let contract_id = create_contract_via_http_starting(&app, &token, &future_start).await;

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

    let response = create_adjustment(
        &app,
        &token,
        &contract_id,
        sample_adjustment_payload("debit", 5_000, &future_start),
    )
    .await;
    assert_eq!(response.status(), StatusCode::CONFLICT);
    assert_eq!(
        json_body(response).await["error"]["code"],
        "contract_cancelled"
    );
}

/// Regression test for a review finding on PR #77: an adjustment recorded
/// against a still-upcoming contract must not survive that contract being
/// cancelled — `db::rental_contracts::cancel` deletes it in the same
/// transaction as the status change (unit-tested directly in
/// `crates/db/src/rental_contracts.rs`); this covers the same behavior
/// through the real HTTP API end to end.
#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn cancelling_a_contract_clears_its_adjustments() {
    let (app, state) = test_app().await;
    let (_workspace, token) = provision_workspace(&state, "adjustments-cancel-clears").await;
    let future_start = (Utc::now().date_naive() + chrono::Duration::days(60)).to_string();
    let contract_id = create_contract_via_http_starting(&app, &token, &future_start).await;

    let create_response = create_adjustment(
        &app,
        &token,
        &contract_id,
        sample_adjustment_payload("debit", 5_000, &future_start),
    )
    .await;
    assert_eq!(create_response.status(), StatusCode::CREATED);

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

    let listed = json_body(list_adjustments(&app, &token, &contract_id).await).await;
    assert!(
        listed["adjustments"].as_array().unwrap().is_empty(),
        "a cancelled contract's tenancy never started and can never owe an adjustment"
    );
}

#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn create_allows_a_terminated_contract() {
    let (app, state) = test_app().await;
    let (_workspace, token) = provision_workspace(&state, "adjustments-terminated").await;
    let contract_id = create_contract_via_http(&app, &token).await;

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

    let response = create_adjustment(
        &app,
        &token,
        &contract_id,
        sample_adjustment_payload("debit", 5_000, "2027-03-15"),
    )
    .await;
    assert_eq!(response.status(), StatusCode::CREATED);
}

#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn workspace_a_cannot_create_or_list_adjustments_on_workspace_bs_contract() {
    let (app, state) = test_app().await;
    let (_workspace_a, token_a) = provision_workspace(&state, "adjustments-isolation-a").await;
    let (_workspace_b, token_b) = provision_workspace(&state, "adjustments-isolation-b").await;
    let contract_id = create_contract_via_http(&app, &token_b).await;

    let create_response = create_adjustment(
        &app,
        &token_a,
        &contract_id,
        sample_adjustment_payload("debit", 5_000, "2027-03-15"),
    )
    .await;
    assert_eq!(create_response.status(), StatusCode::NOT_FOUND);
    assert_eq!(
        json_body(create_response).await["error"]["code"],
        "contract_not_found"
    );

    let list_response = list_adjustments(&app, &token_a, &contract_id).await;
    assert_eq!(list_response.status(), StatusCode::NOT_FOUND);
    assert_eq!(
        json_body(list_response).await["error"]["code"],
        "contract_not_found"
    );
}

/// A contract starting well in the past, so both a not-yet-effective
/// (future `effectiveOn`) and an already-effective (today or earlier)
/// adjustment can be created against it — needed for the planned-edit/
/// -delete tests below, which check behavior relative to the real clock.
async fn create_contract_via_http_starting_in_the_past(app: &axum::Router, token: &str) -> String {
    let past_start = (Utc::now().date_naive() - chrono::Duration::days(60)).to_string();
    create_contract_via_http_starting(app, token, &past_start).await
}

#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn edit_planned_updates_a_not_yet_effective_adjustment() {
    let (app, state) = test_app().await;
    let (_workspace, token) = provision_workspace(&state, "adjustments-edit").await;
    let contract_id = create_contract_via_http_starting_in_the_past(&app, &token).await;
    let future = (Utc::now().date_naive() + chrono::Duration::days(10)).to_string();

    let created = json_body(
        create_adjustment(
            &app,
            &token,
            &contract_id,
            sample_adjustment_payload("debit", 5_000, &future),
        )
        .await,
    )
    .await;
    let adjustment_id = created["id"].as_str().unwrap();

    let new_effective_on = (Utc::now().date_naive() + chrono::Duration::days(15)).to_string();
    let response = edit_planned_adjustment(
        &app,
        &token,
        &contract_id,
        adjustment_id,
        sample_adjustment_payload("credit", 2_000, &new_effective_on),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let body = json_body(response).await;
    assert_eq!(body["id"], adjustment_id);
    assert_eq!(body["kind"], "credit");
    assert_eq!(body["amountMinor"], 2_000);
    assert_eq!(body["effectiveOn"], new_effective_on);

    let listed = json_body(list_adjustments(&app, &token, &contract_id).await).await;
    let adjustments = listed["adjustments"].as_array().unwrap();
    assert_eq!(adjustments.len(), 1);
    assert_eq!(adjustments[0]["kind"], "credit");
}

#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn edit_planned_rejects_an_already_effective_adjustment() {
    let (app, state) = test_app().await;
    let (_workspace, token) = provision_workspace(&state, "adjustments-edit-effective").await;
    let contract_id = create_contract_via_http_starting_in_the_past(&app, &token).await;
    let today = Utc::now().date_naive().to_string();

    let created = json_body(
        create_adjustment(
            &app,
            &token,
            &contract_id,
            sample_adjustment_payload("debit", 5_000, &today),
        )
        .await,
    )
    .await;
    let adjustment_id = created["id"].as_str().unwrap();

    let response = edit_planned_adjustment(
        &app,
        &token,
        &contract_id,
        adjustment_id,
        sample_adjustment_payload("debit", 6_000, &today),
    )
    .await;
    assert_eq!(response.status(), StatusCode::CONFLICT);
    assert_eq!(
        json_body(response).await["error"]["code"],
        "adjustment_already_effective"
    );
}

#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn delete_planned_removes_a_not_yet_effective_adjustment() {
    let (app, state) = test_app().await;
    let (_workspace, token) = provision_workspace(&state, "adjustments-delete").await;
    let contract_id = create_contract_via_http_starting_in_the_past(&app, &token).await;
    let future = (Utc::now().date_naive() + chrono::Duration::days(10)).to_string();

    let created = json_body(
        create_adjustment(
            &app,
            &token,
            &contract_id,
            sample_adjustment_payload("debit", 5_000, &future),
        )
        .await,
    )
    .await;
    let adjustment_id = created["id"].as_str().unwrap();

    let response = delete_planned_adjustment(&app, &token, &contract_id, adjustment_id).await;
    assert_eq!(response.status(), StatusCode::NO_CONTENT);

    let listed = json_body(list_adjustments(&app, &token, &contract_id).await).await;
    assert!(listed["adjustments"].as_array().unwrap().is_empty());
}

#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn delete_planned_rejects_an_already_effective_adjustment() {
    let (app, state) = test_app().await;
    let (_workspace, token) = provision_workspace(&state, "adjustments-delete-effective").await;
    let contract_id = create_contract_via_http_starting_in_the_past(&app, &token).await;
    let today = Utc::now().date_naive().to_string();

    let created = json_body(
        create_adjustment(
            &app,
            &token,
            &contract_id,
            sample_adjustment_payload("debit", 5_000, &today),
        )
        .await,
    )
    .await;
    let adjustment_id = created["id"].as_str().unwrap();

    let response = delete_planned_adjustment(&app, &token, &contract_id, adjustment_id).await;
    assert_eq!(response.status(), StatusCode::CONFLICT);
    assert_eq!(
        json_body(response).await["error"]["code"],
        "adjustment_already_effective"
    );
}

#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn workspace_a_cannot_edit_or_delete_adjustment_on_workspace_bs_contract() {
    let (app, state) = test_app().await;
    let (_workspace_a, token_a) = provision_workspace(&state, "adjustments-edit-isolation-a").await;
    let (_workspace_b, token_b) = provision_workspace(&state, "adjustments-edit-isolation-b").await;
    let contract_id = create_contract_via_http_starting_in_the_past(&app, &token_b).await;
    let future = (Utc::now().date_naive() + chrono::Duration::days(10)).to_string();

    let created = json_body(
        create_adjustment(
            &app,
            &token_b,
            &contract_id,
            sample_adjustment_payload("debit", 5_000, &future),
        )
        .await,
    )
    .await;
    let adjustment_id = created["id"].as_str().unwrap();

    let edit_response = edit_planned_adjustment(
        &app,
        &token_a,
        &contract_id,
        adjustment_id,
        sample_adjustment_payload("debit", 6_000, &future),
    )
    .await;
    assert_eq!(edit_response.status(), StatusCode::NOT_FOUND);
    assert_eq!(
        json_body(edit_response).await["error"]["code"],
        "contract_not_found"
    );

    let delete_response =
        delete_planned_adjustment(&app, &token_a, &contract_id, adjustment_id).await;
    assert_eq!(delete_response.status(), StatusCode::NOT_FOUND);
    assert_eq!(
        json_body(delete_response).await["error"]["code"],
        "contract_not_found"
    );
}

#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn every_adjustment_endpoint_requires_authentication() {
    let (app, _state) = test_app().await;
    let contract_id = Uuid::new_v4();
    let adjustment_id = Uuid::new_v4();

    for (method, uri) in [
        (
            "GET",
            format!("/rental-contracts/{contract_id}/adjustments"),
        ),
        (
            "POST",
            format!("/rental-contracts/{contract_id}/adjustments"),
        ),
        (
            "PATCH",
            format!("/rental-contracts/{contract_id}/adjustments/{adjustment_id}"),
        ),
        (
            "DELETE",
            format!("/rental-contracts/{contract_id}/adjustments/{adjustment_id}"),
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
