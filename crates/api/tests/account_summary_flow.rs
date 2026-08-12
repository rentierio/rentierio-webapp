//! HTTP-level integration tests for the contract account summary/arrears
//! endpoint, against a real PostgreSQL instance.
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
use chrono::{Datelike, NaiveDate, Utc};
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

/// Creates a property, a unit, and a confirmed rental contract starting
/// well in the past relative to the real clock, so any period this file's
/// tests generate (including "this month") always falls inside its
/// occupied window.
async fn create_contract_via_http(app: &axum::Router, token: &str) -> String {
    let unit_id = create_unit_via_http(app, token).await;
    let starts_on = (Utc::now().date_naive() - chrono::Duration::days(365)).to_string();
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

async fn generate_obligations(
    app: &axum::Router,
    token: &str,
    contract_id: &str,
    period: NaiveDate,
) {
    let response = app
        .clone()
        .oneshot(request(
            "POST",
            &format!("/rental-contracts/{contract_id}/obligations/generate"),
            token,
            Some(json!({ "period": period.to_string() })),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
}

async fn create_payment(
    app: &axum::Router,
    token: &str,
    contract_id: &str,
    amount_minor: i64,
    received_on: &str,
) -> Value {
    let response = app
        .clone()
        .oneshot(request(
            "POST",
            &format!("/rental-contracts/{contract_id}/payments"),
            token,
            Some(json!({
                "amountMinor": amount_minor,
                "currencyCode": "CZK",
                "receivedOn": received_on,
                "method": "bank_transfer",
                "reference": null,
                "note": null,
            })),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::CREATED);
    json_body(response).await
}

async fn create_adjustment(
    app: &axum::Router,
    token: &str,
    contract_id: &str,
    kind: &str,
    amount_minor: i64,
    effective_on: &str,
) {
    let response = app
        .clone()
        .oneshot(request(
            "POST",
            &format!("/rental-contracts/{contract_id}/adjustments"),
            token,
            Some(json!({
                "kind": kind,
                "amountMinor": amount_minor,
                "currencyCode": "CZK",
                "effectiveOn": effective_on,
                "reason": "Test adjustment",
            })),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::CREATED);
}

fn today() -> NaiveDate {
    Utc::now().date_naive()
}

/// The first of the calendar month `offset` months from today (negative
/// for the past, positive for the future) — every payment test in this
/// file that also needs a period whose *due date* is clearly before or
/// after "now" uses this rather than a hardcoded year, since a payment's
/// own `receivedOn` must never be in the future relative to the real
/// clock (`domain::payment::validate_new_payment`), unlike this file's
/// other, payment-free tests, which can safely use fixed 2027-dated
/// periods that only ever compare against each other.
fn months_from_today(offset: i32) -> NaiveDate {
    let base = today();
    let total = base.year() * 12 + (base.month() as i32 - 1) + offset;
    let year = total.div_euclid(12);
    let month = (total.rem_euclid(12) + 1) as u32;
    NaiveDate::from_ymd_opt(year, month, 1).unwrap()
}

async fn get_account_summary(
    app: &axum::Router,
    token: &str,
    contract_id: &str,
    as_of: Option<&str>,
) -> axum::response::Response {
    let uri = match as_of {
        Some(date) => format!("/rental-contracts/{contract_id}/account-summary?asOf={date}"),
        None => format!("/rental-contracts/{contract_id}/account-summary"),
    };
    app.clone()
        .oneshot(request("GET", &uri, token, None))
        .await
        .unwrap()
}

// ---------------------------------------------------------------------

#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn an_untouched_contract_has_an_all_zero_summary() {
    let (app, state) = test_app().await;
    let (_workspace, token) = provision_workspace(&state, "account-summary-zero").await;
    let contract_id = create_contract_via_http(&app, &token).await;

    let response = get_account_summary(&app, &token, &contract_id, None).await;
    assert_eq!(response.status(), StatusCode::OK);
    let body = json_body(response).await;
    assert_eq!(body["expectedAmountMinor"], 0);
    assert_eq!(body["paidAmountMinor"], 0);
    assert_eq!(body["overdueAmountMinor"], 0);
    assert_eq!(body["prepaidAmountMinor"], 0);
    assert_eq!(body["unallocatedAmountMinor"], 0);
    assert_eq!(body["periods"].as_array().unwrap().len(), 0);
}

#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn a_generated_but_unpaid_period_is_overdue_as_of_a_later_date() {
    let (app, state) = test_app().await;
    let (_workspace, token) = provision_workspace(&state, "account-summary-overdue").await;
    let contract_id = create_contract_via_http(&app, &token).await;
    let period = NaiveDate::from_ymd_opt(2027, 3, 1).unwrap();
    generate_obligations(&app, &token, &contract_id, period).await;

    let response = get_account_summary(&app, &token, &contract_id, Some("2027-03-20")).await;
    assert_eq!(response.status(), StatusCode::OK);
    let body = json_body(response).await;
    assert_eq!(body["expectedAmountMinor"], 1_450_000);
    assert_eq!(body["overdueAmountMinor"], 1_450_000);
    assert_eq!(body["prepaidAmountMinor"], 0);
    let periods = body["periods"].as_array().unwrap();
    assert_eq!(periods.len(), 1);
    assert_eq!(periods[0]["periodStart"], "2027-03-01");
    assert_eq!(periods[0]["dueOn"], "2027-03-15");
    assert_eq!(periods[0]["currencyCode"], "CZK");
    assert_eq!(periods[0]["status"], "overdue");
}

#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn a_period_not_yet_due_is_neither_expected_nor_overdue() {
    let (app, state) = test_app().await;
    let (_workspace, token) = provision_workspace(&state, "account-summary-upcoming").await;
    let contract_id = create_contract_via_http(&app, &token).await;
    let period = NaiveDate::from_ymd_opt(2027, 4, 1).unwrap();
    generate_obligations(&app, &token, &contract_id, period).await;

    let response = get_account_summary(&app, &token, &contract_id, Some("2027-03-20")).await;
    let body = json_body(response).await;
    assert_eq!(body["expectedAmountMinor"], 0);
    assert_eq!(body["overdueAmountMinor"], 0);
    let periods = body["periods"].as_array().unwrap();
    assert_eq!(periods[0]["status"], "upcoming");
}

#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn a_payment_received_after_as_of_does_not_count_toward_the_snapshot() {
    let (app, state) = test_app().await;
    let (_workspace, token) = provision_workspace(&state, "account-summary-future-payment").await;
    let contract_id = create_contract_via_http(&app, &token).await;
    let period = months_from_today(-2);
    generate_obligations(&app, &token, &contract_id, period).await;
    let received_on = today().to_string();
    create_payment(&app, &token, &contract_id, 1_450_000, &received_on).await;

    let as_of_before = (today() - chrono::Duration::days(1)).to_string();
    let response = get_account_summary(&app, &token, &contract_id, Some(&as_of_before)).await;
    let body = json_body(response).await;
    assert_eq!(body["paidAmountMinor"], 0);
    assert_eq!(body["overdueAmountMinor"], 1_450_000);

    let as_of_after = today().to_string();
    let later = get_account_summary(&app, &token, &contract_id, Some(&as_of_after)).await;
    let later_body = json_body(later).await;
    assert_eq!(later_body["paidAmountMinor"], 1_450_000);
    assert_eq!(later_body["overdueAmountMinor"], 0);
}

#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn reversing_a_payment_drops_the_period_back_to_overdue() {
    let (app, state) = test_app().await;
    let (_workspace, token) = provision_workspace(&state, "account-summary-reversal").await;
    let contract_id = create_contract_via_http(&app, &token).await;
    let period = NaiveDate::from_ymd_opt(2027, 3, 1).unwrap();
    generate_obligations(&app, &token, &contract_id, period).await;
    let today = Utc::now().date_naive().to_string();
    let payment = create_payment(&app, &token, &contract_id, 1_450_000, &today).await;
    let payment_id = payment["id"].as_str().unwrap();

    let reverse_response = app
        .clone()
        .oneshot(request(
            "POST",
            &format!("/rental-contracts/{contract_id}/payments/{payment_id}/reverse"),
            &token,
            Some(json!({ "reason": "Recorded against the wrong contract" })),
        ))
        .await
        .unwrap();
    assert_eq!(reverse_response.status(), StatusCode::CREATED);

    let response = get_account_summary(&app, &token, &contract_id, None).await;
    let body = json_body(response).await;
    assert_eq!(body["paidAmountMinor"], 0);
    assert_eq!(body["unallocatedAmountMinor"], 0);
}

#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn a_debit_adjustment_adds_to_expected_only_once_effective() {
    let (app, state) = test_app().await;
    let (_workspace, token) = provision_workspace(&state, "account-summary-debit").await;
    let contract_id = create_contract_via_http(&app, &token).await;
    create_adjustment(&app, &token, &contract_id, "debit", 5_000, "2027-03-01").await;

    let before = get_account_summary(&app, &token, &contract_id, Some("2027-02-28")).await;
    assert_eq!(json_body(before).await["expectedAmountMinor"], 0);

    let after = get_account_summary(&app, &token, &contract_id, Some("2027-03-01")).await;
    assert_eq!(json_body(after).await["expectedAmountMinor"], 5_000);
}

#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn a_credit_adjustment_reduces_expected() {
    let (app, state) = test_app().await;
    let (_workspace, token) = provision_workspace(&state, "account-summary-credit").await;
    let contract_id = create_contract_via_http(&app, &token).await;
    let period = NaiveDate::from_ymd_opt(2027, 3, 1).unwrap();
    generate_obligations(&app, &token, &contract_id, period).await;
    create_adjustment(&app, &token, &contract_id, "credit", 200_000, "2027-03-01").await;

    let response = get_account_summary(&app, &token, &contract_id, Some("2027-03-20")).await;
    let body = json_body(response).await;
    assert_eq!(body["expectedAmountMinor"], 1_450_000 - 200_000);
}

#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn an_overpayment_beyond_every_generated_period_is_unallocated() {
    let (app, state) = test_app().await;
    let (_workspace, token) = provision_workspace(&state, "account-summary-overpay").await;
    let contract_id = create_contract_via_http(&app, &token).await;
    let period = months_from_today(-2);
    generate_obligations(&app, &token, &contract_id, period).await;
    let received_on = today().to_string();
    create_payment(&app, &token, &contract_id, 2_000_000, &received_on).await;

    let response = get_account_summary(&app, &token, &contract_id, None).await;
    let body = json_body(response).await;
    assert_eq!(body["paidAmountMinor"], 2_000_000);
    assert_eq!(body["overdueAmountMinor"], 0);
    assert_eq!(body["unallocatedAmountMinor"], 550_000);
}

#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn a_manual_reallocation_is_reflected_as_overdue_and_prepaid_together() {
    let (app, state) = test_app().await;
    let (_workspace, token) = provision_workspace(&state, "account-summary-reallocate").await;
    let contract_id = create_contract_via_http(&app, &token).await;
    let overdue_period = months_from_today(-2);
    let future_period = months_from_today(2);
    generate_obligations(&app, &token, &contract_id, overdue_period).await;
    generate_obligations(&app, &token, &contract_id, future_period).await;
    let received_on = today().to_string();
    let payment = create_payment(&app, &token, &contract_id, 1_450_000, &received_on).await;
    let payment_id = payment["id"].as_str().unwrap();

    let reallocate_response = app
        .clone()
        .oneshot(request(
            "POST",
            &format!("/rental-contracts/{contract_id}/payments/{payment_id}/reallocate"),
            &token,
            Some(json!({
                "reason": "Tenant clarified this covered a later month",
                "allocations": [{ "periodStart": future_period.to_string(), "amountMinor": 1_450_000 }],
            })),
        ))
        .await
        .unwrap();
    assert_eq!(reallocate_response.status(), StatusCode::OK);

    let response = get_account_summary(&app, &token, &contract_id, None).await;
    let body = json_body(response).await;
    assert_eq!(body["overdueAmountMinor"], 1_450_000);
    assert_eq!(body["prepaidAmountMinor"], 1_450_000);
    assert_eq!(body["unallocatedAmountMinor"], 0);
}

#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn account_summary_404s_for_a_missing_contract() {
    let (app, state) = test_app().await;
    let (_workspace, token) = provision_workspace(&state, "account-summary-missing").await;
    let missing_id = Uuid::new_v4();

    let response = get_account_summary(&app, &token, &missing_id.to_string(), None).await;
    assert_eq!(response.status(), StatusCode::NOT_FOUND);
    assert_eq!(
        json_body(response).await["error"]["code"],
        "contract_not_found"
    );
}

#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn account_summary_rejects_an_as_of_outside_the_supported_range() {
    let (app, state) = test_app().await;
    let (_workspace, token) = provision_workspace(&state, "account-summary-as-of-range").await;
    let contract_id = create_contract_via_http(&app, &token).await;

    let response = get_account_summary(&app, &token, &contract_id, Some("1899-12-31")).await;
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    assert_eq!(
        json_body(response).await["error"]["code"],
        "validation_failed"
    );
}

#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn workspace_a_cannot_read_workspace_bs_account_summary() {
    let (app, state) = test_app().await;
    let (_workspace_a, token_a) = provision_workspace(&state, "account-summary-isolation-a").await;
    let (_workspace_b, token_b) = provision_workspace(&state, "account-summary-isolation-b").await;
    let contract_id = create_contract_via_http(&app, &token_b).await;
    generate_obligations(
        &app,
        &token_b,
        &contract_id,
        NaiveDate::from_ymd_opt(2027, 3, 1).unwrap(),
    )
    .await;

    let response = get_account_summary(&app, &token_a, &contract_id, Some("2027-03-20")).await;
    assert_eq!(response.status(), StatusCode::NOT_FOUND);
    assert_eq!(
        json_body(response).await["error"]["code"],
        "contract_not_found"
    );
}

#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn account_summary_endpoint_requires_authentication() {
    let (app, _state) = test_app().await;
    let contract_id = Uuid::new_v4();

    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .method("GET")
                .uri(format!("/rental-contracts/{contract_id}/account-summary"))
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
