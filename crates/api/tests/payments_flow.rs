//! HTTP-level integration tests for the manual payment record endpoints,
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

/// Creates a property, a unit, and a confirmed rental contract on it via
/// the real HTTP API, returning the contract's id — the parent every
/// payment test needs. Always starts 2027-01-01, indefinite, 1,450,000
/// minor units/month, CZK.
async fn create_contract_via_http(app: &axum::Router, token: &str) -> String {
    create_contract_via_http_starting(app, token, "2027-01-01").await
}

/// Like [`create_contract_via_http`], but with a caller-chosen `startsOn` —
/// needed by any test that also cancels the contract, since cancellation
/// requires `startsOn` to still be in the future relative to *today*.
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

fn sample_payment_payload(amount_minor: i64, received_on: &str) -> Value {
    json!({
        "amountMinor": amount_minor,
        "currencyCode": "CZK",
        "receivedOn": received_on,
        "method": "bank_transfer",
        "reference": "VS 2027001",
        "note": null,
    })
}

/// A `receivedOn` a payment test can safely use: `receivedOn` must never be
/// in the future relative to the *real* clock (`domain::payment::
/// validate_new_payment`), unlike this file's other fixed 2027-dated
/// values (contract `startsOn`, adjustment-style `effectiveOn` on other
/// flows), which only ever compare against each other, not against today.
fn days_ago(days: i64) -> String {
    (Utc::now().date_naive() - chrono::Duration::days(days)).to_string()
}

async fn create_payment(
    app: &axum::Router,
    token: &str,
    contract_id: &str,
    payload: Value,
) -> axum::response::Response {
    app.clone()
        .oneshot(request(
            "POST",
            &format!("/rental-contracts/{contract_id}/payments"),
            token,
            Some(payload),
        ))
        .await
        .unwrap()
}

async fn list_payments(
    app: &axum::Router,
    token: &str,
    contract_id: &str,
) -> axum::response::Response {
    app.clone()
        .oneshot(request(
            "GET",
            &format!("/rental-contracts/{contract_id}/payments"),
            token,
            None,
        ))
        .await
        .unwrap()
}

async fn reverse_payment(
    app: &axum::Router,
    token: &str,
    contract_id: &str,
    payment_id: &str,
    reason: &str,
) -> axum::response::Response {
    app.clone()
        .oneshot(request(
            "POST",
            &format!("/rental-contracts/{contract_id}/payments/{payment_id}/reverse"),
            token,
            Some(json!({ "reason": reason })),
        ))
        .await
        .unwrap()
}

async fn reallocate_payment(
    app: &axum::Router,
    token: &str,
    contract_id: &str,
    payment_id: &str,
    reason: &str,
    allocations: Vec<(NaiveDate, i64)>,
) -> axum::response::Response {
    app.clone()
        .oneshot(request(
            "POST",
            &format!("/rental-contracts/{contract_id}/payments/{payment_id}/reallocate"),
            token,
            Some(json!({
                "reason": reason,
                "allocations": allocations
                    .into_iter()
                    .map(|(period_start, amount_minor)| json!({
                        "periodStart": period_start.to_string(),
                        "amountMinor": amount_minor,
                    }))
                    .collect::<Vec<_>>(),
            })),
        ))
        .await
        .unwrap()
}

async fn list_payment_reallocations(
    app: &axum::Router,
    token: &str,
    contract_id: &str,
    payment_id: &str,
) -> axum::response::Response {
    app.clone()
        .oneshot(request(
            "GET",
            &format!("/rental-contracts/{contract_id}/payments/{payment_id}/reallocations"),
            token,
            None,
        ))
        .await
        .unwrap()
}

async fn get_allocation_periods(
    app: &axum::Router,
    token: &str,
    contract_id: &str,
    payment_id: Option<&str>,
) -> axum::response::Response {
    let uri = match payment_id {
        Some(id) => {
            format!("/rental-contracts/{contract_id}/payment-allocation-periods?paymentId={id}")
        }
        None => format!("/rental-contracts/{contract_id}/payment-allocation-periods"),
    };
    app.clone()
        .oneshot(request("GET", &uri, token, None))
        .await
        .unwrap()
}

/// Viewing the payment schedule is what generates "this month"/"next
/// month"'s `monthly_obligations` rows (see `payment_schedule_flow.rs`'s
/// module doc comment) — every allocation-engine test needs this before
/// there's anything for an ad-hoc payment to allocate against.
async fn get_payment_schedule(app: &axum::Router, token: &str) -> axum::response::Response {
    app.clone()
        .oneshot(request("GET", "/payment-schedule", token, None))
        .await
        .unwrap()
}

fn current_period_start() -> NaiveDate {
    let today = Utc::now().date_naive();
    NaiveDate::from_ymd_opt(today.year(), today.month(), 1).unwrap()
}

fn next_period_start() -> NaiveDate {
    let current = current_period_start();
    if current.month() == 12 {
        NaiveDate::from_ymd_opt(current.year() + 1, 1, 1).unwrap()
    } else {
        NaiveDate::from_ymd_opt(current.year(), current.month() + 1, 1).unwrap()
    }
}

async fn cancel_contract(
    app: &axum::Router,
    token: &str,
    contract_id: &str,
) -> axum::response::Response {
    app.clone()
        .oneshot(request(
            "POST",
            &format!("/rental-contracts/{contract_id}/cancel"),
            token,
            None,
        ))
        .await
        .unwrap()
}

// ---------------------------------------------------------------------

#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn creates_and_lists_a_payment() {
    let (app, state) = test_app().await;
    let (_workspace, token) = provision_workspace(&state, "payments-basic").await;
    let contract_id = create_contract_via_http(&app, &token).await;

    let received_on = days_ago(30);
    let response = create_payment(
        &app,
        &token,
        &contract_id,
        sample_payment_payload(145_000, &received_on),
    )
    .await;
    assert_eq!(response.status(), StatusCode::CREATED);
    let body = json_body(response).await;
    assert_eq!(body["contractId"], contract_id);
    assert_eq!(body["kind"], "receipt");
    assert_eq!(body["amountMinor"], 145_000);
    assert_eq!(body["currencyCode"], "CZK");
    assert_eq!(body["receivedOn"], received_on);
    assert_eq!(body["method"], "bank_transfer");
    assert_eq!(body["reference"], "VS 2027001");
    assert_eq!(body["source"], "manual");
    // No monthly obligations have been generated for this contract yet
    // (nothing has triggered it), so there's nothing to allocate to.
    assert_eq!(body["allocations"], json!([]));

    let listed = json_body(list_payments(&app, &token, &contract_id).await).await;
    let payments = listed["payments"].as_array().unwrap();
    assert_eq!(payments.len(), 1);
    assert_eq!(payments[0]["id"], body["id"]);
    assert_eq!(payments[0]["allocations"], json!([]));
}

#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn lists_multiple_payments_ordered_by_received_date() {
    let (app, state) = test_app().await;
    let (_workspace, token) = provision_workspace(&state, "payments-order").await;
    let contract_id = create_contract_via_http(&app, &token).await;

    let earlier = days_ago(60);
    let later = days_ago(10);
    create_payment(
        &app,
        &token,
        &contract_id,
        sample_payment_payload(145_000, &later),
    )
    .await;
    create_payment(
        &app,
        &token,
        &contract_id,
        sample_payment_payload(145_000, &earlier),
    )
    .await;

    let listed = json_body(list_payments(&app, &token, &contract_id).await).await;
    let payments = listed["payments"].as_array().unwrap();
    assert_eq!(payments.len(), 2);
    assert_eq!(payments[0]["receivedOn"], earlier);
    assert_eq!(payments[1]["receivedOn"], later);
}

#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn create_rejects_a_non_positive_amount_with_field_details() {
    let (app, state) = test_app().await;
    let (_workspace, token) = provision_workspace(&state, "payments-amount").await;
    let contract_id = create_contract_via_http(&app, &token).await;

    let response = create_payment(
        &app,
        &token,
        &contract_id,
        sample_payment_payload(0, &days_ago(30)),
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
async fn create_rejects_a_currency_mismatch_with_the_contract() {
    let (app, state) = test_app().await;
    let (_workspace, token) = provision_workspace(&state, "payments-currency").await;
    let contract_id = create_contract_via_http(&app, &token).await;

    let mut payload = sample_payment_payload(145_000, &days_ago(30));
    payload["currencyCode"] = json!("EUR");
    let response = create_payment(&app, &token, &contract_id, payload).await;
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
async fn create_rejects_a_received_on_in_the_future() {
    let (app, state) = test_app().await;
    let (_workspace, token) = provision_workspace(&state, "payments-future").await;
    let contract_id = create_contract_via_http(&app, &token).await;
    let far_future = (Utc::now().date_naive() + chrono::Duration::days(3650)).to_string();

    let response = create_payment(
        &app,
        &token,
        &contract_id,
        sample_payment_payload(145_000, &far_future),
    )
    .await;
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    let body = json_body(response).await;
    assert_eq!(body["error"]["code"], "validation_failed");
    assert_eq!(body["error"]["details"]["fields"][0]["field"], "receivedOn");
}

#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn create_rejects_a_cancelled_contract() {
    let (app, state) = test_app().await;
    let (_workspace, token) = provision_workspace(&state, "payments-cancelled").await;
    // Cancellation requires startsOn to still be in the future relative to
    // today, unlike this file's other tests — a fixed future-looking date
    // like "2027-01-01" would silently stop being in the future one day.
    let future_start = (Utc::now().date_naive() + chrono::Duration::days(60)).to_string();
    let contract_id = create_contract_via_http_starting(&app, &token, &future_start).await;

    let cancel_response = cancel_contract(&app, &token, &contract_id).await;
    assert_eq!(cancel_response.status(), StatusCode::OK);

    let today = Utc::now().date_naive().to_string();
    let response = create_payment(
        &app,
        &token,
        &contract_id,
        sample_payment_payload(145_000, &today),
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
async fn create_allows_a_terminated_contract() {
    let (app, state) = test_app().await;
    let (_workspace, token) = provision_workspace(&state, "payments-terminated").await;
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

    let response = create_payment(
        &app,
        &token,
        &contract_id,
        sample_payment_payload(145_000, &days_ago(30)),
    )
    .await;
    assert_eq!(response.status(), StatusCode::CREATED);
}

#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn workspace_a_cannot_create_or_list_payments_on_workspace_bs_contract() {
    let (app, state) = test_app().await;
    let (_workspace_a, token_a) = provision_workspace(&state, "payments-isolation-a").await;
    let (_workspace_b, token_b) = provision_workspace(&state, "payments-isolation-b").await;
    let contract_id = create_contract_via_http(&app, &token_b).await;

    let create_response = create_payment(
        &app,
        &token_a,
        &contract_id,
        sample_payment_payload(145_000, &days_ago(30)),
    )
    .await;
    assert_eq!(create_response.status(), StatusCode::NOT_FOUND);
    assert_eq!(
        json_body(create_response).await["error"]["code"],
        "contract_not_found"
    );

    let list_response = list_payments(&app, &token_a, &contract_id).await;
    assert_eq!(list_response.status(), StatusCode::NOT_FOUND);
    assert_eq!(
        json_body(list_response).await["error"]["code"],
        "contract_not_found"
    );
}

#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn reverses_a_payment_and_lists_both_rows() {
    let (app, state) = test_app().await;
    let (_workspace, token) = provision_workspace(&state, "payments-reverse").await;
    let contract_id = create_contract_via_http(&app, &token).await;

    let created = json_body(
        create_payment(
            &app,
            &token,
            &contract_id,
            sample_payment_payload(145_000, &days_ago(30)),
        )
        .await,
    )
    .await;
    let payment_id = created["id"].as_str().unwrap();

    let response = reverse_payment(
        &app,
        &token,
        &contract_id,
        payment_id,
        "Entered twice by mistake",
    )
    .await;
    assert_eq!(response.status(), StatusCode::CREATED);
    let reversal = json_body(response).await;
    assert_eq!(reversal["kind"], "reversal");
    assert_eq!(reversal["amountMinor"], -145_000);
    assert_eq!(reversal["reversesPaymentId"], payment_id);
    assert_eq!(reversal["note"], "Entered twice by mistake");

    let listed = json_body(list_payments(&app, &token, &contract_id).await).await;
    assert_eq!(listed["payments"].as_array().unwrap().len(), 2);
}

/// Phase 3, PR 3.3's headline behavior over HTTP: an ad-hoc payment larger
/// than the oldest outstanding period spills the remainder into the next
/// one, oldest due date first, and both effects are visible through the
/// public API — the payment's own `allocations` and the "Platby" page's
/// schedule listing.
#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn create_auto_allocates_an_overpayment_across_two_periods() {
    let (app, state) = test_app().await;
    let (_workspace, token) = provision_workspace(&state, "payments-allocate").await;
    // Must start well in the past relative to the real clock, not the
    // fixed 2027 literal `create_contract_via_http` uses, so "this
    // month"/"next month" generation actually falls inside the contract's
    // occupied window — see `payment_schedule_flow.rs`'s identical note.
    let contract_id = create_contract_via_http_starting(&app, &token, &days_ago(365)).await;
    get_payment_schedule(&app, &token).await;

    let created = json_body(
        create_payment(
            &app,
            &token,
            &contract_id,
            sample_payment_payload(1_450_000 + 725_000, &days_ago(1)),
        )
        .await,
    )
    .await;
    let allocations = created["allocations"].as_array().unwrap();
    assert_eq!(allocations.len(), 2);
    assert_eq!(
        allocations[0]["periodStart"],
        current_period_start().to_string()
    );
    assert_eq!(allocations[0]["amountMinor"], 1_450_000);
    assert_eq!(
        allocations[1]["periodStart"],
        next_period_start().to_string()
    );
    assert_eq!(allocations[1]["amountMinor"], 725_000);

    let schedule = json_body(get_payment_schedule(&app, &token).await).await;
    let entries = schedule["entries"].as_array().unwrap();
    let current_entry = entries
        .iter()
        .find(|e| {
            e["contractId"] == contract_id && e["periodStart"] == current_period_start().to_string()
        })
        .unwrap();
    assert_eq!(current_entry["status"], "paid");
    let next_entry = entries
        .iter()
        .find(|e| {
            e["contractId"] == contract_id && e["periodStart"] == next_period_start().to_string()
        })
        .unwrap();
    assert_eq!(next_entry["paidAmountMinor"], 725_000);
    assert_ne!(next_entry["status"], "paid");
}

/// Reversing an ad-hoc payment that was auto-allocated across two periods
/// must drop both back to unpaid, not just one.
#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn reversing_an_ad_hoc_payment_mirrors_every_allocation() {
    let (app, state) = test_app().await;
    let (_workspace, token) = provision_workspace(&state, "payments-reverse-allocate").await;
    let contract_id = create_contract_via_http_starting(&app, &token, &days_ago(365)).await;
    get_payment_schedule(&app, &token).await;

    let created = json_body(
        create_payment(
            &app,
            &token,
            &contract_id,
            sample_payment_payload(1_450_000 + 725_000, &days_ago(1)),
        )
        .await,
    )
    .await;
    let payment_id = created["id"].as_str().unwrap();

    let reversal = json_body(
        reverse_payment(
            &app,
            &token,
            &contract_id,
            payment_id,
            "Recorded twice by mistake",
        )
        .await,
    )
    .await;
    let reversal_allocations = reversal["allocations"].as_array().unwrap();
    assert_eq!(reversal_allocations.len(), 2);
    assert!(reversal_allocations
        .iter()
        .any(|a| a["periodStart"] == current_period_start().to_string()
            && a["amountMinor"] == -1_450_000));
    assert!(reversal_allocations.iter().any(|a| a["periodStart"]
        == next_period_start().to_string()
        && a["amountMinor"] == -725_000));

    let schedule = json_body(get_payment_schedule(&app, &token).await).await;
    let entries = schedule["entries"].as_array().unwrap();
    for entry in entries.iter().filter(|e| e["contractId"] == contract_id) {
        assert_eq!(entry["paidAmountMinor"], 0);
    }
}

/// `list_payments` batches every payment's allocations in one query (see
/// `api::payments::routes::list_payments`'s doc comment) and re-groups
/// them by `paymentId` in Rust — the only way a bug there could hide is by
/// mapping one payment's allocation onto a *different* payment in the same
/// response. With two payments on the same contract that each land on a
/// different period (the first fully covers "this month", so the second
/// spills onto "next month"), a swapped mapping would put the wrong period
/// on the wrong payment; asserting each by its own id catches that.
#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn list_payments_maps_allocations_to_the_correct_payment_among_several() {
    let (app, state) = test_app().await;
    let (_workspace, token) = provision_workspace(&state, "payments-map-allocations").await;
    let contract_id = create_contract_via_http_starting(&app, &token, &days_ago(365)).await;
    get_payment_schedule(&app, &token).await;

    let first = json_body(
        create_payment(
            &app,
            &token,
            &contract_id,
            sample_payment_payload(1_450_000, &days_ago(2)),
        )
        .await,
    )
    .await;
    let first_id = first["id"].as_str().unwrap().to_string();

    let second = json_body(
        create_payment(
            &app,
            &token,
            &contract_id,
            sample_payment_payload(1_450_000, &days_ago(1)),
        )
        .await,
    )
    .await;
    let second_id = second["id"].as_str().unwrap().to_string();

    let listed = json_body(list_payments(&app, &token, &contract_id).await).await;
    let payments = listed["payments"].as_array().unwrap();
    assert_eq!(payments.len(), 2);

    let first_listed = payments
        .iter()
        .find(|p| p["id"] == first_id)
        .expect("first payment present in listing");
    let first_allocations = first_listed["allocations"].as_array().unwrap();
    assert_eq!(first_allocations.len(), 1);
    assert_eq!(
        first_allocations[0]["periodStart"],
        current_period_start().to_string()
    );
    assert_eq!(first_allocations[0]["amountMinor"], 1_450_000);

    let second_listed = payments
        .iter()
        .find(|p| p["id"] == second_id)
        .expect("second payment present in listing");
    let second_allocations = second_listed["allocations"].as_array().unwrap();
    assert_eq!(second_allocations.len(), 1);
    assert_eq!(
        second_allocations[0]["periodStart"],
        next_period_start().to_string()
    );
    assert_eq!(second_allocations[0]["amountMinor"], 1_450_000);
}

#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn reverse_rejects_a_blank_reason() {
    let (app, state) = test_app().await;
    let (_workspace, token) = provision_workspace(&state, "payments-reverse-reason").await;
    let contract_id = create_contract_via_http(&app, &token).await;

    let created = json_body(
        create_payment(
            &app,
            &token,
            &contract_id,
            sample_payment_payload(145_000, &days_ago(30)),
        )
        .await,
    )
    .await;
    let payment_id = created["id"].as_str().unwrap();

    let response = reverse_payment(&app, &token, &contract_id, payment_id, "   ").await;
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    assert_eq!(
        json_body(response).await["error"]["code"],
        "validation_failed"
    );
}

#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn reverse_rejects_a_payment_that_was_already_reversed() {
    let (app, state) = test_app().await;
    let (_workspace, token) = provision_workspace(&state, "payments-reverse-twice").await;
    let contract_id = create_contract_via_http(&app, &token).await;

    let created = json_body(
        create_payment(
            &app,
            &token,
            &contract_id,
            sample_payment_payload(145_000, &days_ago(30)),
        )
        .await,
    )
    .await;
    let payment_id = created["id"].as_str().unwrap();
    reverse_payment(&app, &token, &contract_id, payment_id, "First reversal").await;

    let response = reverse_payment(&app, &token, &contract_id, payment_id, "Second attempt").await;
    assert_eq!(response.status(), StatusCode::CONFLICT);
    assert_eq!(
        json_body(response).await["error"]["code"],
        "payment_already_reversed"
    );
}

#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn reverse_rejects_reversing_a_reversal() {
    let (app, state) = test_app().await;
    let (_workspace, token) = provision_workspace(&state, "payments-reverse-reversal").await;
    let contract_id = create_contract_via_http(&app, &token).await;

    let created = json_body(
        create_payment(
            &app,
            &token,
            &contract_id,
            sample_payment_payload(145_000, &days_ago(30)),
        )
        .await,
    )
    .await;
    let payment_id = created["id"].as_str().unwrap();
    let reversal =
        json_body(reverse_payment(&app, &token, &contract_id, payment_id, "Entered twice").await)
            .await;
    let reversal_id = reversal["id"].as_str().unwrap();

    let response = reverse_payment(
        &app,
        &token,
        &contract_id,
        reversal_id,
        "Trying to reverse the reversal",
    )
    .await;
    assert_eq!(response.status(), StatusCode::CONFLICT);
    assert_eq!(
        json_body(response).await["error"]["code"],
        "invalid_payment_reversal"
    );
}

#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn workspace_a_cannot_reverse_a_payment_on_workspace_bs_contract() {
    let (app, state) = test_app().await;
    let (_workspace_a, token_a) = provision_workspace(&state, "payments-reverse-isolation-a").await;
    let (_workspace_b, token_b) = provision_workspace(&state, "payments-reverse-isolation-b").await;
    let contract_id = create_contract_via_http(&app, &token_b).await;

    let created = json_body(
        create_payment(
            &app,
            &token_b,
            &contract_id,
            sample_payment_payload(145_000, &days_ago(30)),
        )
        .await,
    )
    .await;
    let payment_id = created["id"].as_str().unwrap();

    let response = reverse_payment(&app, &token_a, &contract_id, payment_id, "Reason").await;
    assert_eq!(response.status(), StatusCode::NOT_FOUND);
    assert_eq!(
        json_body(response).await["error"]["code"],
        "contract_not_found"
    );
}

/// Cancellation is blocked while a contract's payment ledger has a
/// non-zero net amount — the same "money actually held must be dealt with
/// first" rule the deposit ledger enforces (see
/// `db::rental_contracts::cancel`'s doc comment).
#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn cancelling_a_contract_with_recorded_payments_is_rejected() {
    let (app, state) = test_app().await;
    let (_workspace, token) = provision_workspace(&state, "payments-cancel-blocked").await;
    let future_start = (Utc::now().date_naive() + chrono::Duration::days(60)).to_string();
    let contract_id = create_contract_via_http_starting(&app, &token, &future_start).await;

    let create_response = create_payment(
        &app,
        &token,
        &contract_id,
        sample_payment_payload(145_000, &Utc::now().date_naive().to_string()),
    )
    .await;
    assert_eq!(create_response.status(), StatusCode::CREATED);

    let cancel_response = cancel_contract(&app, &token, &contract_id).await;
    assert_eq!(cancel_response.status(), StatusCode::CONFLICT);
    assert_eq!(
        json_body(cancel_response).await["error"]["code"],
        "contract_has_received_payments"
    );
}

/// A payment that was fully reversed nets back to zero, so it must not
/// block cancellation — only an *unaccounted-for* net amount does.
#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn cancelling_a_contract_with_a_fully_reversed_payment_succeeds() {
    let (app, state) = test_app().await;
    let (_workspace, token) = provision_workspace(&state, "payments-cancel-allowed").await;
    let future_start = (Utc::now().date_naive() + chrono::Duration::days(60)).to_string();
    let contract_id = create_contract_via_http_starting(&app, &token, &future_start).await;

    let created = json_body(
        create_payment(
            &app,
            &token,
            &contract_id,
            sample_payment_payload(145_000, &Utc::now().date_naive().to_string()),
        )
        .await,
    )
    .await;
    let payment_id = created["id"].as_str().unwrap();
    let reversal_response = reverse_payment(
        &app,
        &token,
        &contract_id,
        payment_id,
        "Recorded against the wrong contract",
    )
    .await;
    assert_eq!(reversal_response.status(), StatusCode::CREATED);

    let cancel_response = cancel_contract(&app, &token, &contract_id).await;
    assert_eq!(cancel_response.status(), StatusCode::OK);
}

#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn every_payment_endpoint_requires_authentication() {
    let (app, _state) = test_app().await;
    let contract_id = Uuid::new_v4();
    let payment_id = Uuid::new_v4();

    for (method, uri) in [
        ("GET", format!("/rental-contracts/{contract_id}/payments")),
        ("POST", format!("/rental-contracts/{contract_id}/payments")),
        (
            "POST",
            format!("/rental-contracts/{contract_id}/payments/{payment_id}/reverse"),
        ),
        (
            "POST",
            format!("/rental-contracts/{contract_id}/payments/{payment_id}/reallocate"),
        ),
        (
            "GET",
            format!("/rental-contracts/{contract_id}/payments/{payment_id}/reallocations"),
        ),
        (
            "GET",
            format!("/rental-contracts/{contract_id}/payment-allocation-periods"),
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

/// Phase 3, PR 3.4's headline behavior: moving an already-auto-allocated
/// payment's amount to a different period than the oldest-due-first
/// algorithm picked, end to end through the public API.
#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn reallocate_moves_a_payment_to_a_different_period() {
    let (app, state) = test_app().await;
    let (_workspace, token) = provision_workspace(&state, "payments-reallocate").await;
    let contract_id = create_contract_via_http_starting(&app, &token, &days_ago(365)).await;
    get_payment_schedule(&app, &token).await;

    let created = json_body(
        create_payment(
            &app,
            &token,
            &contract_id,
            sample_payment_payload(1_450_000, &days_ago(1)),
        )
        .await,
    )
    .await;
    let payment_id = created["id"].as_str().unwrap();
    assert_eq!(
        created["allocations"][0]["periodStart"],
        current_period_start().to_string()
    );

    let response = reallocate_payment(
        &app,
        &token,
        &contract_id,
        payment_id,
        "Tenant confirmed this was for next month",
        vec![(next_period_start(), 1_450_000)],
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let body = json_body(response).await;
    let allocations = body["allocations"].as_array().unwrap();
    assert_eq!(allocations.len(), 1);
    assert_eq!(
        allocations[0]["periodStart"],
        next_period_start().to_string()
    );
    assert_eq!(allocations[0]["amountMinor"], 1_450_000);

    let schedule = json_body(get_payment_schedule(&app, &token).await).await;
    let entries = schedule["entries"].as_array().unwrap();
    let current_entry = entries
        .iter()
        .find(|e| {
            e["contractId"] == contract_id && e["periodStart"] == current_period_start().to_string()
        })
        .unwrap();
    assert_eq!(current_entry["paidAmountMinor"], 0);
    let next_entry = entries
        .iter()
        .find(|e| {
            e["contractId"] == contract_id && e["periodStart"] == next_period_start().to_string()
        })
        .unwrap();
    assert_eq!(next_entry["status"], "paid");
}

/// The reallocation's own before/after audit trail is retrievable through
/// its dedicated history endpoint.
#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn reallocate_records_a_retrievable_audit_history() {
    let (app, state) = test_app().await;
    let (_workspace, token) = provision_workspace(&state, "payments-reallocate-history").await;
    let contract_id = create_contract_via_http_starting(&app, &token, &days_ago(365)).await;
    get_payment_schedule(&app, &token).await;

    let created = json_body(
        create_payment(
            &app,
            &token,
            &contract_id,
            sample_payment_payload(1_450_000, &days_ago(1)),
        )
        .await,
    )
    .await;
    let payment_id = created["id"].as_str().unwrap();

    let response = reallocate_payment(
        &app,
        &token,
        &contract_id,
        payment_id,
        "Moved to next month",
        vec![(next_period_start(), 1_450_000)],
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);

    let history =
        json_body(list_payment_reallocations(&app, &token, &contract_id, payment_id).await).await;
    let events = history["reallocations"].as_array().unwrap();
    assert_eq!(events.len(), 1);
    assert_eq!(events[0]["reason"], "Moved to next month");
    let before = events[0]["before"].as_array().unwrap();
    assert_eq!(before.len(), 1);
    assert_eq!(before[0]["periodStart"], current_period_start().to_string());
    assert_eq!(before[0]["amountMinor"], 1_450_000);
    let after = events[0]["after"].as_array().unwrap();
    assert_eq!(after.len(), 1);
    assert_eq!(after[0]["periodStart"], next_period_start().to_string());
    assert_eq!(after[0]["amountMinor"], 1_450_000);
}

/// The candidate-periods endpoint the reallocation dialog reads from
/// reflects the contract's own generated obligations and what's currently
/// allocated to each, across every payment.
#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn allocation_periods_reflects_expected_and_allocated_totals() {
    let (app, state) = test_app().await;
    let (_workspace, token) = provision_workspace(&state, "payments-allocation-periods").await;
    let contract_id = create_contract_via_http_starting(&app, &token, &days_ago(365)).await;
    get_payment_schedule(&app, &token).await;

    let created = json_body(
        create_payment(
            &app,
            &token,
            &contract_id,
            sample_payment_payload(1_450_000, &days_ago(1)),
        )
        .await,
    )
    .await;
    let payment_id = created["id"].as_str().unwrap();

    // The current period is now fully covered by this one payment; passing
    // its own id is what keeps a fully-covered period in the result at all
    // (see the module-level note on `get_allocation_periods` and CLAUDE.md's
    // "Payment allocation review and correction" section) — without it,
    // only genuinely outstanding periods (here, just "next") come back.
    let response = get_allocation_periods(&app, &token, &contract_id, Some(payment_id)).await;
    assert_eq!(response.status(), StatusCode::OK);
    let body = json_body(response).await;
    let periods = body["periods"].as_array().unwrap();
    let current = periods
        .iter()
        .find(|p| p["periodStart"] == current_period_start().to_string())
        .unwrap();
    assert_eq!(current["expectedAmountMinor"], 1_450_000);
    assert_eq!(current["allocatedAmountMinor"], 1_450_000);
    let next = periods
        .iter()
        .find(|p| p["periodStart"] == next_period_start().to_string())
        .unwrap();
    assert_eq!(next["allocatedAmountMinor"], 0);
}

/// Without a `paymentId`, a period that's already fully covered by
/// *someone* drops out of the list entirely — the whole reason this
/// endpoint doesn't just return `outstanding_periods_for_contract`
/// unfiltered (a long-lived contract would otherwise accumulate one
/// settled period per month forever).
#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn allocation_periods_without_a_payment_id_excludes_fully_covered_periods() {
    let (app, state) = test_app().await;
    let (_workspace, token) = provision_workspace(&state, "payments-allocation-periods-bare").await;
    let contract_id = create_contract_via_http_starting(&app, &token, &days_ago(365)).await;
    get_payment_schedule(&app, &token).await;

    create_payment(
        &app,
        &token,
        &contract_id,
        sample_payment_payload(1_450_000, &days_ago(1)),
    )
    .await;

    let response = get_allocation_periods(&app, &token, &contract_id, None).await;
    assert_eq!(response.status(), StatusCode::OK);
    let body = json_body(response).await;
    let periods = body["periods"].as_array().unwrap();
    assert!(!periods
        .iter()
        .any(|p| p["periodStart"] == current_period_start().to_string()));
    assert!(periods
        .iter()
        .any(|p| p["periodStart"] == next_period_start().to_string()));
}

/// A contract with no generated obligations at all returns an empty list,
/// not an error.
#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn allocation_periods_is_empty_for_a_contract_with_no_generated_obligations() {
    let (app, state) = test_app().await;
    let (_workspace, token) =
        provision_workspace(&state, "payments-allocation-periods-empty").await;
    let contract_id = create_contract_via_http_starting(&app, &token, &days_ago(365)).await;

    let response = get_allocation_periods(&app, &token, &contract_id, None).await;
    assert_eq!(response.status(), StatusCode::OK);
    let body = json_body(response).await;
    assert_eq!(body["periods"].as_array().unwrap().len(), 0);
}

/// A payment id from a *different* contract in the same workspace must
/// not unlock periods that don't belong to the contract in the URL.
#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn allocation_periods_ignores_a_payment_id_from_a_different_contract() {
    let (app, state) = test_app().await;
    let (_workspace, token) =
        provision_workspace(&state, "payments-allocation-periods-cross").await;
    let contract_a = create_contract_via_http_starting(&app, &token, &days_ago(365)).await;
    let contract_b = create_contract_via_http_starting(&app, &token, &days_ago(365)).await;
    get_payment_schedule(&app, &token).await;

    let created_on_b = json_body(
        create_payment(
            &app,
            &token,
            &contract_b,
            sample_payment_payload(1_450_000, &days_ago(1)),
        )
        .await,
    )
    .await;
    let payment_on_b = created_on_b["id"].as_str().unwrap();

    // contract_a's own current period is untouched (nothing paid it), so
    // asking for contract_a's periods with contract_b's payment id must
    // not make it appear as if that payment's money is sitting there.
    let response = get_allocation_periods(&app, &token, &contract_a, Some(payment_on_b)).await;
    assert_eq!(response.status(), StatusCode::OK);
    let body = json_body(response).await;
    let periods = body["periods"].as_array().unwrap();
    let current = periods
        .iter()
        .find(|p| p["periodStart"] == current_period_start().to_string())
        .unwrap();
    assert_eq!(current["allocatedAmountMinor"], 0);
}

/// A contract from another workspace must 404, matching every other
/// payment-related read's isolation guarantee.
#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn workspace_a_cannot_read_workspace_bs_allocation_periods() {
    let (app, state) = test_app().await;
    let (_workspace_a, token_a) =
        provision_workspace(&state, "allocation-periods-isolation-a").await;
    let (_workspace_b, token_b) =
        provision_workspace(&state, "allocation-periods-isolation-b").await;
    let contract_id = create_contract_via_http_starting(&app, &token_b, &days_ago(365)).await;

    let response = get_allocation_periods(&app, &token_a, &contract_id, None).await;
    assert_eq!(response.status(), StatusCode::NOT_FOUND);
    assert_eq!(
        json_body(response).await["error"]["code"],
        "contract_not_found"
    );
}

/// A contract from another workspace must 404 for the reallocation
/// history read too.
#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn workspace_a_cannot_read_workspace_bs_reallocation_history() {
    let (app, state) = test_app().await;
    let (_workspace_a, token_a) = provision_workspace(&state, "reallocations-isolation-a").await;
    let (_workspace_b, token_b) = provision_workspace(&state, "reallocations-isolation-b").await;
    let contract_id = create_contract_via_http_starting(&app, &token_b, &days_ago(365)).await;
    get_payment_schedule(&app, &token_b).await;

    let created = json_body(
        create_payment(
            &app,
            &token_b,
            &contract_id,
            sample_payment_payload(1_450_000, &days_ago(1)),
        )
        .await,
    )
    .await;
    let payment_id = created["id"].as_str().unwrap();

    let response = list_payment_reallocations(&app, &token_a, &contract_id, payment_id).await;
    assert_eq!(response.status(), StatusCode::NOT_FOUND);
    assert_eq!(
        json_body(response).await["error"]["code"],
        "contract_not_found"
    );
}

/// A payment id genuinely from a different contract in the *same*
/// workspace must also 404 for the reallocation history read — the exact
/// gap an early review caught (the db-layer lookup previously matched on
/// `payment_id`/`workspace_id` only, never `contract_id`).
#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn reallocation_history_404s_for_a_payment_from_a_different_contract_in_the_same_workspace() {
    let (app, state) = test_app().await;
    let (_workspace, token) = provision_workspace(&state, "reallocations-cross-contract").await;
    let contract_a = create_contract_via_http_starting(&app, &token, &days_ago(365)).await;
    let contract_b = create_contract_via_http_starting(&app, &token, &days_ago(365)).await;
    get_payment_schedule(&app, &token).await;

    let created_on_b = json_body(
        create_payment(
            &app,
            &token,
            &contract_b,
            sample_payment_payload(1_450_000, &days_ago(1)),
        )
        .await,
    )
    .await;
    let payment_on_b = created_on_b["id"].as_str().unwrap();

    let response = list_payment_reallocations(&app, &token, &contract_a, payment_on_b).await;
    assert_eq!(response.status(), StatusCode::NOT_FOUND);
    assert_eq!(
        json_body(response).await["error"]["code"],
        "payment_not_found"
    );
}

/// A payment that's never been reallocated returns an empty history, not
/// an error.
#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn reallocation_history_is_empty_for_an_untouched_payment() {
    let (app, state) = test_app().await;
    let (_workspace, token) = provision_workspace(&state, "reallocations-empty").await;
    let contract_id = create_contract_via_http_starting(&app, &token, &days_ago(365)).await;
    get_payment_schedule(&app, &token).await;

    let created = json_body(
        create_payment(
            &app,
            &token,
            &contract_id,
            sample_payment_payload(1_450_000, &days_ago(1)),
        )
        .await,
    )
    .await;
    let payment_id = created["id"].as_str().unwrap();

    let response = list_payment_reallocations(&app, &token, &contract_id, payment_id).await;
    assert_eq!(response.status(), StatusCode::OK);
    let body = json_body(response).await;
    assert_eq!(body["reallocations"].as_array().unwrap().len(), 0);
}

/// A reallocation targeting a period the contract has no generated
/// obligations for is rejected with field-level detail.
#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn reallocate_rejects_an_unknown_period_with_field_details() {
    let (app, state) = test_app().await;
    let (_workspace, token) = provision_workspace(&state, "payments-reallocate-unknown").await;
    let contract_id = create_contract_via_http_starting(&app, &token, &days_ago(365)).await;
    get_payment_schedule(&app, &token).await;

    let created = json_body(
        create_payment(
            &app,
            &token,
            &contract_id,
            sample_payment_payload(1_450_000, &days_ago(1)),
        )
        .await,
    )
    .await;
    let payment_id = created["id"].as_str().unwrap();
    let never_generated = NaiveDate::from_ymd_opt(2031, 1, 1).unwrap();

    let response = reallocate_payment(
        &app,
        &token,
        &contract_id,
        payment_id,
        "Bad guess",
        vec![(never_generated, 1_450_000)],
    )
    .await;
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    let body = json_body(response).await;
    assert_eq!(body["error"]["code"], "validation_failed");
    let fields = body["error"]["details"]["fields"].as_array().unwrap();
    assert!(fields
        .iter()
        .any(|f| f["field"] == "allocations[0].periodStart" && f["code"] == "unknown_period"));
}

/// A no-op reallocation (identical to the payment's current allocation) is
/// rejected rather than silently logged.
#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn reallocate_rejects_a_no_op_proposal() {
    let (app, state) = test_app().await;
    let (_workspace, token) = provision_workspace(&state, "payments-reallocate-noop").await;
    let contract_id = create_contract_via_http_starting(&app, &token, &days_ago(365)).await;
    get_payment_schedule(&app, &token).await;

    let created = json_body(
        create_payment(
            &app,
            &token,
            &contract_id,
            sample_payment_payload(1_450_000, &days_ago(1)),
        )
        .await,
    )
    .await;
    let payment_id = created["id"].as_str().unwrap();

    let response = reallocate_payment(
        &app,
        &token,
        &contract_id,
        payment_id,
        "No actual change",
        vec![(current_period_start(), 1_450_000)],
    )
    .await;
    assert_eq!(response.status(), StatusCode::CONFLICT);
    assert_eq!(
        json_body(response).await["error"]["code"],
        "payment_reallocation_unchanged"
    );
}

/// Only an unreversed receipt can be reallocated — reallocating an
/// already-reversed one, or the reversal row itself, is rejected.
#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn reallocate_rejects_a_reversed_or_reversal_payment() {
    let (app, state) = test_app().await;
    let (_workspace, token) = provision_workspace(&state, "payments-reallocate-reversed").await;
    let contract_id = create_contract_via_http_starting(&app, &token, &days_ago(365)).await;
    get_payment_schedule(&app, &token).await;

    let created = json_body(
        create_payment(
            &app,
            &token,
            &contract_id,
            sample_payment_payload(1_450_000, &days_ago(1)),
        )
        .await,
    )
    .await;
    let payment_id = created["id"].as_str().unwrap();

    let reversal = json_body(
        reverse_payment(
            &app,
            &token,
            &contract_id,
            payment_id,
            "Entered twice by mistake",
        )
        .await,
    )
    .await;
    let reversal_id = reversal["id"].as_str().unwrap();

    let response_on_reversed_receipt = reallocate_payment(
        &app,
        &token,
        &contract_id,
        payment_id,
        "Trying anyway",
        vec![(next_period_start(), 1_450_000)],
    )
    .await;
    assert_eq!(response_on_reversed_receipt.status(), StatusCode::CONFLICT);
    assert_eq!(
        json_body(response_on_reversed_receipt).await["error"]["code"],
        "invalid_payment_reallocation"
    );

    let response_on_reversal_itself = reallocate_payment(
        &app,
        &token,
        &contract_id,
        reversal_id,
        "Trying anyway",
        vec![(next_period_start(), 1_450_000)],
    )
    .await;
    assert_eq!(response_on_reversal_itself.status(), StatusCode::CONFLICT);
    assert_eq!(
        json_body(response_on_reversal_itself).await["error"]["code"],
        "invalid_payment_reallocation"
    );
}

/// A contract from another workspace must 404, matching every other
/// payment action's isolation guarantee.
#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn workspace_a_cannot_reallocate_a_payment_on_workspace_bs_contract() {
    let (app, state) = test_app().await;
    let (_workspace_a, token_a) =
        provision_workspace(&state, "payments-reallocate-isolation-a").await;
    let (_workspace_b, token_b) =
        provision_workspace(&state, "payments-reallocate-isolation-b").await;
    let contract_id = create_contract_via_http_starting(&app, &token_b, &days_ago(365)).await;
    get_payment_schedule(&app, &token_b).await;

    let created = json_body(
        create_payment(
            &app,
            &token_b,
            &contract_id,
            sample_payment_payload(1_450_000, &days_ago(1)),
        )
        .await,
    )
    .await;
    let payment_id = created["id"].as_str().unwrap();

    let response = reallocate_payment(
        &app,
        &token_a,
        &contract_id,
        payment_id,
        "Cross-workspace attempt",
        vec![(next_period_start(), 1_450_000)],
    )
    .await;
    assert_eq!(response.status(), StatusCode::NOT_FOUND);
    assert_eq!(
        json_body(response).await["error"]["code"],
        "contract_not_found"
    );
}
