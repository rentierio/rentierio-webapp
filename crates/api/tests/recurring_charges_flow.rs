//! HTTP-level integration tests for the recurring-charge endpoints,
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
/// recurring-charge test needs.
async fn create_contract_via_http(app: &axum::Router, token: &str) -> String {
    create_contract_via_http_starting_on(app, token, "2027-01-01").await
}

/// Same as [`create_contract_via_http`], but with a caller-chosen
/// `starts_on` — needed by the planned-edit/-delete tests below, which
/// (unlike every other test in this file) have to construct a charge on
/// both sides of *real* "today": `edit_planned`/`delete_planned` read
/// `Utc::now()` directly, so a version's "hasn't started yet" status can't
/// be tested against the fixed, comfortably-future 2027-01-01 every other
/// test here uses.
async fn create_contract_via_http_starting_on(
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

fn sample_charge_payload(
    category: &str,
    custom_label: Option<&str>,
    amount_minor: i64,
    valid_from: &str,
    valid_to: Option<&str>,
) -> Value {
    json!({
        "category": category,
        "customLabel": custom_label,
        "amountMinor": amount_minor,
        "currencyCode": "CZK",
        "validFrom": valid_from,
        "validTo": valid_to,
        "dueDay": 15,
        "participatesInSettlement": category != "rent",
    })
}

async fn create_charge(
    app: &axum::Router,
    token: &str,
    contract_id: &str,
    payload: Value,
) -> axum::response::Response {
    app.clone()
        .oneshot(request(
            "POST",
            &format!("/rental-contracts/{contract_id}/recurring-charges"),
            token,
            Some(payload),
        ))
        .await
        .unwrap()
}

async fn list_charges(
    app: &axum::Router,
    token: &str,
    contract_id: &str,
) -> axum::response::Response {
    app.clone()
        .oneshot(request(
            "GET",
            &format!("/rental-contracts/{contract_id}/recurring-charges"),
            token,
            None,
        ))
        .await
        .unwrap()
}

async fn supersede_charge(
    app: &axum::Router,
    token: &str,
    contract_id: &str,
    charge_id: &str,
    payload: Value,
) -> axum::response::Response {
    app.clone()
        .oneshot(request(
            "POST",
            &format!("/rental-contracts/{contract_id}/recurring-charges/{charge_id}/supersede"),
            token,
            Some(payload),
        ))
        .await
        .unwrap()
}

async fn end_charge(
    app: &axum::Router,
    token: &str,
    contract_id: &str,
    charge_id: &str,
    valid_to: &str,
) -> axum::response::Response {
    app.clone()
        .oneshot(request(
            "POST",
            &format!("/rental-contracts/{contract_id}/recurring-charges/{charge_id}/end"),
            token,
            Some(json!({ "validTo": valid_to })),
        ))
        .await
        .unwrap()
}

async fn edit_planned_charge(
    app: &axum::Router,
    token: &str,
    contract_id: &str,
    charge_id: &str,
    amount_minor: i64,
    valid_from: &str,
) -> axum::response::Response {
    app.clone()
        .oneshot(request(
            "PATCH",
            &format!("/rental-contracts/{contract_id}/recurring-charges/{charge_id}"),
            token,
            Some(json!({ "amountMinor": amount_minor, "validFrom": valid_from })),
        ))
        .await
        .unwrap()
}

async fn delete_planned_charge(
    app: &axum::Router,
    token: &str,
    contract_id: &str,
    charge_id: &str,
) -> axum::response::Response {
    app.clone()
        .oneshot(request(
            "DELETE",
            &format!("/rental-contracts/{contract_id}/recurring-charges/{charge_id}"),
            token,
            None,
        ))
        .await
        .unwrap()
}

/// 1st of the month `months` away from *real* "today" — every contract
/// this file's planned-edit/-delete tests anchor on `starts_on = 1` (the
/// same day-of-month `create_contract_via_http`'s fixed 2027-01-01 already
/// uses), so every period start is trivially "the 1st of some month".
fn first_of_month_offset(months: i32) -> String {
    use chrono::Datelike;
    let today = Utc::now().date_naive();
    let total_months = today.year() * 12 + (today.month() as i32 - 1) + months;
    let year = total_months.div_euclid(12);
    let month = (total_months.rem_euclid(12) + 1) as u32;
    chrono::NaiveDate::from_ymd_opt(year, month, 1)
        .unwrap()
        .format("%Y-%m-%d")
        .to_string()
}

// ---------------------------------------------------------------------

#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn creates_and_lists_a_recurring_charge() {
    let (app, state) = test_app().await;
    let (_workspace, token) = provision_workspace(&state, "charges-create-list").await;
    let contract_id = create_contract_via_http(&app, &token).await;

    let response = create_charge(
        &app,
        &token,
        &contract_id,
        sample_charge_payload("water", None, 25_000, "2027-01-01", None),
    )
    .await;
    assert_eq!(response.status(), StatusCode::CREATED);
    let created = json_body(response).await;
    assert_eq!(created["category"], "water");
    assert_eq!(created["amountMinor"], 25_000);
    assert_eq!(created["currencyCode"], "CZK");
    assert!(created["validTo"].is_null());
    assert_eq!(created["contractId"], contract_id);

    let list_response = list_charges(&app, &token, &contract_id).await;
    assert_eq!(list_response.status(), StatusCode::OK);
    let listed = json_body(list_response).await;
    let charges = listed["charges"].as_array().unwrap();
    assert_eq!(charges.len(), 1);
    assert_eq!(charges[0]["id"], created["id"]);
}

#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn creates_a_custom_category_charge_with_a_label() {
    let (app, state) = test_app().await;
    let (_workspace, token) = provision_workspace(&state, "charges-custom").await;
    let contract_id = create_contract_via_http(&app, &token).await;

    let response = create_charge(
        &app,
        &token,
        &contract_id,
        sample_charge_payload("custom", Some("Parking"), 5_000, "2027-01-01", None),
    )
    .await;
    assert_eq!(response.status(), StatusCode::CREATED);
    let created = json_body(response).await;
    assert_eq!(created["category"], "custom");
    assert_eq!(created["customLabel"], "Parking");
}

#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn create_rejects_a_custom_label_on_a_non_custom_category_with_field_details() {
    let (app, state) = test_app().await;
    let (_workspace, token) = provision_workspace(&state, "charges-invalid-label").await;
    let contract_id = create_contract_via_http(&app, &token).await;

    let response = create_charge(
        &app,
        &token,
        &contract_id,
        sample_charge_payload("water", Some("Parking"), 25_000, "2027-01-01", None),
    )
    .await;
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    let body = json_body(response).await;
    assert_eq!(body["error"]["code"], "validation_failed");
    assert_eq!(
        body["error"]["details"]["fields"][0]["field"],
        "customLabel"
    );
}

#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn create_rejects_an_invalid_category() {
    let (app, state) = test_app().await;
    let (_workspace, token) = provision_workspace(&state, "charges-bad-category").await;
    let contract_id = create_contract_via_http(&app, &token).await;

    let response = create_charge(
        &app,
        &token,
        &contract_id,
        sample_charge_payload("rates", None, 25_000, "2027-01-01", None),
    )
    .await;
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    let body = json_body(response).await;
    assert_eq!(body["error"]["details"]["fields"][0]["field"], "category");
}

#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn create_rejects_a_period_overlapping_another_version_of_the_same_definition() {
    let (app, state) = test_app().await;
    let (_workspace, token) = provision_workspace(&state, "charges-overlap").await;
    let contract_id = create_contract_via_http(&app, &token).await;

    let first = create_charge(
        &app,
        &token,
        &contract_id,
        sample_charge_payload("water", None, 25_000, "2027-01-01", None),
    )
    .await;
    assert_eq!(first.status(), StatusCode::CREATED);

    let overlapping = create_charge(
        &app,
        &token,
        &contract_id,
        sample_charge_payload("water", None, 27_000, "2027-06-01", None),
    )
    .await;
    assert_eq!(overlapping.status(), StatusCode::CONFLICT);
    assert_eq!(
        json_body(overlapping).await["error"]["code"],
        "recurring_charge_period_conflict"
    );
}

/// A cancelled contract represents a tenancy that never started, so it
/// must never be able to receive a new charge either.
#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn create_rejects_a_charge_on_a_cancelled_contract() {
    let (app, state) = test_app().await;
    let (_workspace, token) = provision_workspace(&state, "charges-cancelled-contract").await;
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

    let response = create_charge(
        &app,
        &token,
        &contract_id,
        sample_charge_payload("water", None, 25_000, "2027-01-01", None),
    )
    .await;
    assert_eq!(response.status(), StatusCode::CONFLICT);
    assert_eq!(
        json_body(response).await["error"]["code"],
        "contract_cancelled"
    );
}

/// A charge's currency must match its contract's — create_contract_via_http
/// always uses CZK.
#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn create_rejects_a_currency_mismatch_with_the_contract() {
    let (app, state) = test_app().await;
    let (_workspace, token) = provision_workspace(&state, "charges-currency-mismatch").await;
    let contract_id = create_contract_via_http(&app, &token).await;

    let mut payload = sample_charge_payload("water", None, 25_000, "2027-01-01", None);
    payload["currencyCode"] = json!("EUR");

    let response = create_charge(&app, &token, &contract_id, payload).await;
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    let body = json_body(response).await;
    assert_eq!(body["error"]["code"], "validation_failed");
    assert_eq!(
        body["error"]["details"]["fields"][0]["field"],
        "currencyCode"
    );
}

/// A charge cannot take effect before the tenancy itself begins —
/// create_contract_via_http always starts the contract on 2027-01-01.
#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn create_rejects_a_valid_from_before_the_contracts_starts_on() {
    let (app, state) = test_app().await;
    let (_workspace, token) = provision_workspace(&state, "charges-before-start").await;
    let contract_id = create_contract_via_http(&app, &token).await;

    let response = create_charge(
        &app,
        &token,
        &contract_id,
        sample_charge_payload("water", None, 25_000, "2026-12-31", None),
    )
    .await;
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    let body = json_body(response).await;
    assert_eq!(body["error"]["code"], "validation_failed");
    assert_eq!(body["error"]["details"]["fields"][0]["field"], "validFrom");
}

/// `create_contract_via_http`'s contract always starts `2027-01-01` (a
/// day-1 anchor), so a billing period only ever starts on the 1st of a
/// month — a charge cannot change its rate partway through one (see
/// `domain::recurring_charge`'s "billing periods" doc section).
#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn create_rejects_a_valid_from_that_is_not_a_period_start() {
    let (app, state) = test_app().await;
    let (_workspace, token) = provision_workspace(&state, "charges-not-period-start").await;
    let contract_id = create_contract_via_http(&app, &token).await;

    let response = create_charge(
        &app,
        &token,
        &contract_id,
        sample_charge_payload("water", None, 25_000, "2027-03-15", None),
    )
    .await;
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    let body = json_body(response).await;
    assert_eq!(body["error"]["code"], "validation_failed");
    assert_eq!(body["error"]["details"]["fields"][0]["field"], "validFrom");
    assert_eq!(
        body["error"]["details"]["fields"][0]["code"],
        "not_period_start"
    );
}

#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn different_categories_and_custom_labels_never_conflict_even_overlapping() {
    let (app, state) = test_app().await;
    let (_workspace, token) = provision_workspace(&state, "charges-no-conflict").await;
    let contract_id = create_contract_via_http(&app, &token).await;

    for payload in [
        sample_charge_payload("water", None, 25_000, "2027-01-01", None),
        sample_charge_payload("electricity", None, 30_000, "2027-01-01", None),
        sample_charge_payload("custom", Some("Parking"), 5_000, "2027-01-01", None),
        sample_charge_payload("custom", Some("Pet fee"), 3_000, "2027-01-01", None),
    ] {
        let response = create_charge(&app, &token, &contract_id, payload).await;
        assert_eq!(response.status(), StatusCode::CREATED);
    }

    let listed = json_body(list_charges(&app, &token, &contract_id).await).await;
    assert_eq!(listed["charges"].as_array().unwrap().len(), 4);
}

#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn workspace_a_cannot_create_or_list_charges_on_workspace_bs_contract() {
    let (app, state) = test_app().await;
    let (_workspace_a, token_a) = provision_workspace(&state, "charges-isolation-a").await;
    let (_workspace_b, token_b) = provision_workspace(&state, "charges-isolation-b").await;
    let contract_id = create_contract_via_http(&app, &token_b).await;

    let create_response = create_charge(
        &app,
        &token_a,
        &contract_id,
        sample_charge_payload("water", None, 25_000, "2027-01-01", None),
    )
    .await;
    assert_eq!(create_response.status(), StatusCode::NOT_FOUND);
    assert_eq!(
        json_body(create_response).await["error"]["code"],
        "contract_not_found"
    );

    let list_response = list_charges(&app, &token_a, &contract_id).await;
    assert_eq!(list_response.status(), StatusCode::NOT_FOUND);
    assert_eq!(
        json_body(list_response).await["error"]["code"],
        "contract_not_found"
    );
}

#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn supersedes_the_currently_open_version_and_returns_previous_and_current() {
    let (app, state) = test_app().await;
    let (_workspace, token) = provision_workspace(&state, "charges-supersede").await;
    let contract_id = create_contract_via_http(&app, &token).await;

    let created = json_body(
        create_charge(
            &app,
            &token,
            &contract_id,
            sample_charge_payload("water", None, 25_000, "2027-01-01", None),
        )
        .await,
    )
    .await;
    let charge_id = created["id"].as_str().unwrap();

    let response = supersede_charge(
        &app,
        &token,
        &contract_id,
        charge_id,
        json!({
            "amountMinor": 27_500,
            "currencyCode": "CZK",
            "validFrom": "2027-07-01",
            "validTo": null,
            "dueDay": 15,
            "participatesInSettlement": true,
        }),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let body = json_body(response).await;
    assert_eq!(body["previous"]["id"], charge_id);
    assert_eq!(body["previous"]["validTo"], "2027-06-30");
    assert_ne!(body["current"]["id"], charge_id);
    assert_eq!(body["current"]["amountMinor"], 27_500);
    assert_eq!(body["current"]["validFrom"], "2027-07-01");
    assert!(body["current"]["validTo"].is_null());

    let listed = json_body(list_charges(&app, &token, &contract_id).await).await;
    assert_eq!(
        listed["charges"].as_array().unwrap().len(),
        2,
        "history must be preserved, not overwritten"
    );
}

/// The cancelled-contract rejection isn't specific to `create` — `supersede`
/// also inserts a brand-new row and needs the identical guard.
#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn supersede_rejects_a_charge_on_a_cancelled_contract() {
    let (app, state) = test_app().await;
    let (_workspace, token) = provision_workspace(&state, "charges-supersede-cancelled").await;
    let contract_id = create_contract_via_http(&app, &token).await;

    let created = json_body(
        create_charge(
            &app,
            &token,
            &contract_id,
            sample_charge_payload("water", None, 25_000, "2027-01-01", None),
        )
        .await,
    )
    .await;
    let charge_id = created["id"].as_str().unwrap();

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

    let response = supersede_charge(
        &app,
        &token,
        &contract_id,
        charge_id,
        json!({
            "amountMinor": 27_500,
            "currencyCode": "CZK",
            "validFrom": "2027-07-01",
            "validTo": null,
            "dueDay": 15,
            "participatesInSettlement": true,
        }),
    )
    .await;
    assert_eq!(response.status(), StatusCode::CONFLICT);
    assert_eq!(
        json_body(response).await["error"]["code"],
        "contract_cancelled"
    );
}

#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn supersede_rejects_a_valid_from_not_after_the_current_version() {
    let (app, state) = test_app().await;
    let (_workspace, token) = provision_workspace(&state, "charges-supersede-invalid").await;
    let contract_id = create_contract_via_http(&app, &token).await;

    let created = json_body(
        create_charge(
            &app,
            &token,
            &contract_id,
            sample_charge_payload("water", None, 25_000, "2027-01-01", None),
        )
        .await,
    )
    .await;
    let charge_id = created["id"].as_str().unwrap();

    let response = supersede_charge(
        &app,
        &token,
        &contract_id,
        charge_id,
        json!({
            "amountMinor": 27_500,
            "currencyCode": "CZK",
            "validFrom": "2027-01-01",
            "validTo": null,
            "dueDay": 15,
            "participatesInSettlement": true,
        }),
    )
    .await;
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    let body = json_body(response).await;
    assert_eq!(body["error"]["code"], "validation_failed");
    assert_eq!(body["error"]["details"]["fields"][0]["field"], "validFrom");
}

#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn supersede_rejects_an_already_closed_version_with_409() {
    let (app, state) = test_app().await;
    let (_workspace, token) = provision_workspace(&state, "charges-supersede-closed").await;
    let contract_id = create_contract_via_http(&app, &token).await;

    let created = json_body(
        create_charge(
            &app,
            &token,
            &contract_id,
            sample_charge_payload("water", None, 25_000, "2027-01-01", Some("2027-03-31")),
        )
        .await,
    )
    .await;
    let charge_id = created["id"].as_str().unwrap();

    let response = supersede_charge(
        &app,
        &token,
        &contract_id,
        charge_id,
        json!({
            "amountMinor": 27_500,
            "currencyCode": "CZK",
            "validFrom": "2027-04-01",
            "validTo": null,
            "dueDay": 15,
            "participatesInSettlement": true,
        }),
    )
    .await;
    assert_eq!(response.status(), StatusCode::CONFLICT);
    assert_eq!(
        json_body(response).await["error"]["code"],
        "invalid_recurring_charge_transition"
    );
}

#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn workspace_a_cannot_supersede_or_end_workspace_bs_charge() {
    let (app, state) = test_app().await;
    let (_workspace_a, token_a) = provision_workspace(&state, "charges-cross-supersede-a").await;
    let (_workspace_b, token_b) = provision_workspace(&state, "charges-cross-supersede-b").await;
    let contract_id = create_contract_via_http(&app, &token_b).await;
    let created = json_body(
        create_charge(
            &app,
            &token_b,
            &contract_id,
            sample_charge_payload("water", None, 25_000, "2027-01-01", None),
        )
        .await,
    )
    .await;
    let charge_id = created["id"].as_str().unwrap();

    // Workspace A doesn't even know the contract, so it 404s as
    // contract_not_found before ever reaching the charge lookup.
    let supersede_response = supersede_charge(
        &app,
        &token_a,
        &contract_id,
        charge_id,
        json!({
            "amountMinor": 27_500,
            "currencyCode": "CZK",
            "validFrom": "2027-07-01",
            "validTo": null,
            "dueDay": 15,
            "participatesInSettlement": true,
        }),
    )
    .await;
    assert_eq!(supersede_response.status(), StatusCode::NOT_FOUND);
    assert_eq!(
        json_body(supersede_response).await["error"]["code"],
        "contract_not_found"
    );

    let end_response = end_charge(&app, &token_a, &contract_id, charge_id, "2027-12-31").await;
    assert_eq!(end_response.status(), StatusCode::NOT_FOUND);
    assert_eq!(
        json_body(end_response).await["error"]["code"],
        "contract_not_found"
    );
}

#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn supersede_returns_404_for_a_charge_belonging_to_a_different_contract() {
    let (app, state) = test_app().await;
    let (_workspace, token) = provision_workspace(&state, "charges-wrong-contract").await;
    let contract_a = create_contract_via_http(&app, &token).await;
    let contract_b = create_contract_via_http(&app, &token).await;

    let created = json_body(
        create_charge(
            &app,
            &token,
            &contract_a,
            sample_charge_payload("water", None, 25_000, "2027-01-01", None),
        )
        .await,
    )
    .await;
    let charge_id = created["id"].as_str().unwrap();

    // contract_b exists in this same workspace, but this charge belongs
    // to contract_a — the path's contract_id must not let it through.
    let response = supersede_charge(
        &app,
        &token,
        &contract_b,
        charge_id,
        json!({
            "amountMinor": 27_500,
            "currencyCode": "CZK",
            "validFrom": "2027-07-01",
            "validTo": null,
            "dueDay": 15,
            "participatesInSettlement": true,
        }),
    )
    .await;
    assert_eq!(response.status(), StatusCode::NOT_FOUND);
    assert_eq!(
        json_body(response).await["error"]["code"],
        "recurring_charge_not_found"
    );
}

#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn ends_the_currently_open_version_with_no_replacement() {
    let (app, state) = test_app().await;
    let (_workspace, token) = provision_workspace(&state, "charges-end").await;
    let contract_id = create_contract_via_http(&app, &token).await;

    let created = json_body(
        create_charge(
            &app,
            &token,
            &contract_id,
            sample_charge_payload("internet", None, 50_000, "2027-01-01", None),
        )
        .await,
    )
    .await;
    let charge_id = created["id"].as_str().unwrap();

    let response = end_charge(&app, &token, &contract_id, charge_id, "2027-12-31").await;
    assert_eq!(response.status(), StatusCode::OK);
    let body = json_body(response).await;
    assert_eq!(body["id"], charge_id);
    assert_eq!(body["validTo"], "2027-12-31");

    let listed = json_body(list_charges(&app, &token, &contract_id).await).await;
    assert_eq!(
        listed["charges"].as_array().unwrap().len(),
        1,
        "ending never inserts a replacement"
    );
}

#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn end_rejects_an_already_ended_version_with_409() {
    let (app, state) = test_app().await;
    let (_workspace, token) = provision_workspace(&state, "charges-end-twice").await;
    let contract_id = create_contract_via_http(&app, &token).await;

    let created = json_body(
        create_charge(
            &app,
            &token,
            &contract_id,
            sample_charge_payload("internet", None, 50_000, "2027-01-01", None),
        )
        .await,
    )
    .await;
    let charge_id = created["id"].as_str().unwrap();

    let first_end = end_charge(&app, &token, &contract_id, charge_id, "2027-12-31").await;
    assert_eq!(first_end.status(), StatusCode::OK);

    let second_end = end_charge(&app, &token, &contract_id, charge_id, "2028-12-31").await;
    assert_eq!(second_end.status(), StatusCode::CONFLICT);
    assert_eq!(
        json_body(second_end).await["error"]["code"],
        "invalid_recurring_charge_transition"
    );
}

#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn end_rejects_a_valid_to_before_valid_from() {
    let (app, state) = test_app().await;
    let (_workspace, token) = provision_workspace(&state, "charges-end-invalid").await;
    let contract_id = create_contract_via_http(&app, &token).await;

    let created = json_body(
        create_charge(
            &app,
            &token,
            &contract_id,
            sample_charge_payload("internet", None, 50_000, "2027-06-01", None),
        )
        .await,
    )
    .await;
    let charge_id = created["id"].as_str().unwrap();

    let response = end_charge(&app, &token, &contract_id, charge_id, "2027-01-01").await;
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    assert_eq!(
        json_body(response).await["error"]["code"],
        "validation_failed"
    );
}

#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn every_recurring_charge_endpoint_requires_authentication() {
    let (app, _state) = test_app().await;
    let contract_id = Uuid::new_v4();
    let charge_id = Uuid::new_v4();

    for (method, uri) in [
        (
            "GET",
            format!("/rental-contracts/{contract_id}/recurring-charges"),
        ),
        (
            "POST",
            format!("/rental-contracts/{contract_id}/recurring-charges"),
        ),
        (
            "POST",
            format!("/rental-contracts/{contract_id}/recurring-charges/{charge_id}/supersede"),
        ),
        (
            "POST",
            format!("/rental-contracts/{contract_id}/recurring-charges/{charge_id}/end"),
        ),
        (
            "PATCH",
            format!("/rental-contracts/{contract_id}/recurring-charges/{charge_id}"),
        ),
        (
            "DELETE",
            format!("/rental-contracts/{contract_id}/recurring-charges/{charge_id}"),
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

// ---------------------------------------------------------------------
// PATCH/DELETE .../recurring-charges/:charge_id — editing/deleting a
// not-yet-effective planned version in place.
// ---------------------------------------------------------------------

#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn edit_planned_updates_amount_and_period_of_a_not_yet_started_version() {
    let (app, state) = test_app().await;
    let (_workspace, token) = provision_workspace(&state, "charges-edit-planned").await;
    let contract_id = create_contract_via_http(&app, &token).await;

    let original = json_body(
        create_charge(
            &app,
            &token,
            &contract_id,
            sample_charge_payload("water", None, 25_000, "2027-01-01", None),
        )
        .await,
    )
    .await;
    let scheduled = json_body(
        supersede_charge(
            &app,
            &token,
            &contract_id,
            original["id"].as_str().unwrap(),
            json!({
                "amountMinor": 30_000,
                "currencyCode": "CZK",
                "validFrom": "2027-07-01",
                "validTo": null,
                "dueDay": 15,
                "participatesInSettlement": true,
            }),
        )
        .await,
    )
    .await["current"]
        .clone();

    let response = edit_planned_charge(
        &app,
        &token,
        &contract_id,
        scheduled["id"].as_str().unwrap(),
        32_000,
        "2027-08-01",
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let edited = json_body(response).await;
    assert_eq!(edited["id"], scheduled["id"]);
    assert_eq!(edited["amountMinor"], 32_000);
    assert_eq!(edited["validFrom"], "2027-08-01");
    assert!(edited["validTo"].is_null());

    let listed = json_body(list_charges(&app, &token, &contract_id).await).await;
    let charges = listed["charges"].as_array().unwrap();
    assert_eq!(charges.len(), 2, "no new row was inserted");
    let original_row = charges.iter().find(|c| c["id"] == original["id"]).unwrap();
    assert_eq!(
        original_row["validTo"], "2027-07-31",
        "the previous version's boundary follows the edited validFrom"
    );
}

#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn edit_planned_rejects_an_already_closed_version_with_409() {
    let (app, state) = test_app().await;
    let (_workspace, token) = provision_workspace(&state, "charges-edit-closed").await;
    let contract_id = create_contract_via_http(&app, &token).await;

    let original = json_body(
        create_charge(
            &app,
            &token,
            &contract_id,
            sample_charge_payload("water", None, 25_000, "2027-01-01", None),
        )
        .await,
    )
    .await;
    supersede_charge(
        &app,
        &token,
        &contract_id,
        original["id"].as_str().unwrap(),
        json!({
            "amountMinor": 30_000,
            "currencyCode": "CZK",
            "validFrom": "2027-07-01",
            "validTo": null,
            "dueDay": 15,
            "participatesInSettlement": true,
        }),
    )
    .await;

    let response = edit_planned_charge(
        &app,
        &token,
        &contract_id,
        original["id"].as_str().unwrap(),
        26_000,
        "2027-09-01",
    )
    .await;
    assert_eq!(response.status(), StatusCode::CONFLICT);
    assert_eq!(
        json_body(response).await["error"]["code"],
        "invalid_recurring_charge_transition"
    );
}

#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn edit_planned_returns_404_for_a_charge_belonging_to_a_different_contract() {
    let (app, state) = test_app().await;
    let (_workspace, token) = provision_workspace(&state, "charges-edit-wrong-contract").await;
    let contract_a = create_contract_via_http(&app, &token).await;
    let contract_b = create_contract_via_http(&app, &token).await;

    let created = json_body(
        create_charge(
            &app,
            &token,
            &contract_a,
            sample_charge_payload("water", None, 25_000, "2027-07-01", None),
        )
        .await,
    )
    .await;

    let response = edit_planned_charge(
        &app,
        &token,
        &contract_b,
        created["id"].as_str().unwrap(),
        26_000,
        "2027-08-01",
    )
    .await;
    assert_eq!(response.status(), StatusCode::NOT_FOUND);
    assert_eq!(
        json_body(response).await["error"]["code"],
        "recurring_charge_not_found"
    );
}

/// `edit_planned`/`delete_planned` read *real* `Utc::now()`, so — unlike
/// every other test in this file — this one needs a contract that started
/// well before real "today", so a charge effective from its very start is
/// genuinely already effective.
#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn edit_planned_rejects_a_version_that_has_already_become_effective() {
    let (app, state) = test_app().await;
    let (_workspace, token) = provision_workspace(&state, "charges-edit-effective").await;
    let contract_starts_on = first_of_month_offset(-6);
    let contract_id = create_contract_via_http_starting_on(&app, &token, &contract_starts_on).await;

    let already_effective = json_body(
        create_charge(
            &app,
            &token,
            &contract_id,
            sample_charge_payload("water", None, 25_000, &contract_starts_on, None),
        )
        .await,
    )
    .await;

    let response = edit_planned_charge(
        &app,
        &token,
        &contract_id,
        already_effective["id"].as_str().unwrap(),
        26_000,
        &first_of_month_offset(1),
    )
    .await;
    assert_eq!(response.status(), StatusCode::CONFLICT);
    assert_eq!(
        json_body(response).await["error"]["code"],
        "recurring_charge_version_already_effective"
    );
}

#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn edit_planned_rejects_a_submitted_valid_from_that_is_not_in_the_future() {
    let (app, state) = test_app().await;
    let (_workspace, token) = provision_workspace(&state, "charges-edit-backdate").await;
    let contract_starts_on = first_of_month_offset(-6);
    let contract_id = create_contract_via_http_starting_on(&app, &token, &contract_starts_on).await;

    let original = json_body(
        create_charge(
            &app,
            &token,
            &contract_id,
            sample_charge_payload("water", None, 25_000, &contract_starts_on, None),
        )
        .await,
    )
    .await;
    let scheduled = json_body(
        supersede_charge(
            &app,
            &token,
            &contract_id,
            original["id"].as_str().unwrap(),
            json!({
                "amountMinor": 30_000,
                "currencyCode": "CZK",
                "validFrom": first_of_month_offset(1),
                "validTo": null,
                "dueDay": 15,
                "participatesInSettlement": true,
            }),
        )
        .await,
    )
    .await["current"]
        .clone();

    // The 1st of the current month is never in the future.
    let response = edit_planned_charge(
        &app,
        &token,
        &contract_id,
        scheduled["id"].as_str().unwrap(),
        30_500,
        &first_of_month_offset(0),
    )
    .await;
    assert_eq!(response.status(), StatusCode::CONFLICT);
    assert_eq!(
        json_body(response).await["error"]["code"],
        "recurring_charge_version_already_effective"
    );
}

#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn delete_planned_reopens_the_previous_version() {
    let (app, state) = test_app().await;
    let (_workspace, token) = provision_workspace(&state, "charges-delete-planned").await;
    let contract_id = create_contract_via_http(&app, &token).await;

    let original = json_body(
        create_charge(
            &app,
            &token,
            &contract_id,
            sample_charge_payload("water", None, 25_000, "2027-01-01", None),
        )
        .await,
    )
    .await;
    let scheduled = json_body(
        supersede_charge(
            &app,
            &token,
            &contract_id,
            original["id"].as_str().unwrap(),
            json!({
                "amountMinor": 30_000,
                "currencyCode": "CZK",
                "validFrom": "2027-07-01",
                "validTo": null,
                "dueDay": 15,
                "participatesInSettlement": true,
            }),
        )
        .await,
    )
    .await["current"]
        .clone();

    let response = delete_planned_charge(
        &app,
        &token,
        &contract_id,
        scheduled["id"].as_str().unwrap(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::NO_CONTENT);

    let listed = json_body(list_charges(&app, &token, &contract_id).await).await;
    let charges = listed["charges"].as_array().unwrap();
    assert_eq!(
        charges.len(),
        1,
        "the cancelled planned change leaves no trace"
    );
    assert_eq!(charges[0]["id"], original["id"]);
    assert!(
        charges[0]["validTo"].is_null(),
        "the previous version is reopened, as if the change had never been scheduled"
    );
}

#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn delete_planned_of_the_only_version_removes_it_entirely() {
    let (app, state) = test_app().await;
    let (_workspace, token) = provision_workspace(&state, "charges-delete-only").await;
    let contract_id = create_contract_via_http(&app, &token).await;

    let scheduled = json_body(
        create_charge(
            &app,
            &token,
            &contract_id,
            sample_charge_payload("water", None, 25_000, "2027-07-01", None),
        )
        .await,
    )
    .await;

    let response = delete_planned_charge(
        &app,
        &token,
        &contract_id,
        scheduled["id"].as_str().unwrap(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::NO_CONTENT);

    let listed = json_body(list_charges(&app, &token, &contract_id).await).await;
    assert!(listed["charges"].as_array().unwrap().is_empty());
}

#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn delete_planned_rejects_an_already_closed_version_with_409() {
    let (app, state) = test_app().await;
    let (_workspace, token) = provision_workspace(&state, "charges-delete-closed").await;
    let contract_id = create_contract_via_http(&app, &token).await;

    let original = json_body(
        create_charge(
            &app,
            &token,
            &contract_id,
            sample_charge_payload("water", None, 25_000, "2027-01-01", None),
        )
        .await,
    )
    .await;
    supersede_charge(
        &app,
        &token,
        &contract_id,
        original["id"].as_str().unwrap(),
        json!({
            "amountMinor": 30_000,
            "currencyCode": "CZK",
            "validFrom": "2027-07-01",
            "validTo": null,
            "dueDay": 15,
            "participatesInSettlement": true,
        }),
    )
    .await;

    let response =
        delete_planned_charge(&app, &token, &contract_id, original["id"].as_str().unwrap()).await;
    assert_eq!(response.status(), StatusCode::CONFLICT);
    assert_eq!(
        json_body(response).await["error"]["code"],
        "invalid_recurring_charge_transition"
    );
}

#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn delete_planned_rejects_a_version_that_has_already_become_effective() {
    let (app, state) = test_app().await;
    let (_workspace, token) = provision_workspace(&state, "charges-delete-effective").await;
    let contract_starts_on = first_of_month_offset(-6);
    let contract_id = create_contract_via_http_starting_on(&app, &token, &contract_starts_on).await;

    let already_effective = json_body(
        create_charge(
            &app,
            &token,
            &contract_id,
            sample_charge_payload("water", None, 25_000, &contract_starts_on, None),
        )
        .await,
    )
    .await;

    let response = delete_planned_charge(
        &app,
        &token,
        &contract_id,
        already_effective["id"].as_str().unwrap(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::CONFLICT);
    assert_eq!(
        json_body(response).await["error"]["code"],
        "recurring_charge_version_already_effective"
    );
}

#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn workspace_a_cannot_edit_or_delete_workspace_bs_planned_charge() {
    let (app, state) = test_app().await;
    let (_workspace_a, token_a) = provision_workspace(&state, "charges-cross-edit-a").await;
    let (_workspace_b, token_b) = provision_workspace(&state, "charges-cross-edit-b").await;
    let contract_id = create_contract_via_http(&app, &token_b).await;
    let created = json_body(
        create_charge(
            &app,
            &token_b,
            &contract_id,
            sample_charge_payload("water", None, 25_000, "2027-07-01", None),
        )
        .await,
    )
    .await;
    let charge_id = created["id"].as_str().unwrap();

    let edit_response = edit_planned_charge(
        &app,
        &token_a,
        &contract_id,
        charge_id,
        26_000,
        "2027-08-01",
    )
    .await;
    assert_eq!(edit_response.status(), StatusCode::NOT_FOUND);
    assert_eq!(
        json_body(edit_response).await["error"]["code"],
        "contract_not_found"
    );

    let delete_response = delete_planned_charge(&app, &token_a, &contract_id, charge_id).await;
    assert_eq!(delete_response.status(), StatusCode::NOT_FOUND);
    assert_eq!(
        json_body(delete_response).await["error"]["code"],
        "contract_not_found"
    );
}
