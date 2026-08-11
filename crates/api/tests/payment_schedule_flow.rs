//! HTTP-level integration tests for the automatically-generated payment
//! schedule ("Platby" sidebar page) and its confirm action, against a
//! real PostgreSQL instance.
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

/// Creates a property, a unit, and a confirmed rental contract whose
/// `startsOn` is well in the past relative to the real clock (so "this
/// month"/"next month" generation always falls inside its occupied
/// window) — every payment-schedule test needs this.
async fn create_contract_via_http(app: &axum::Router, token: &str, first_name: &str) -> String {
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
                "parties": [new_tenant_party(first_name, true)],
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

async fn confirm_payment_schedule(
    app: &axum::Router,
    token: &str,
    contract_id: &str,
    period_start: NaiveDate,
    received_on: &str,
) -> axum::response::Response {
    app.clone()
        .oneshot(request(
            "POST",
            &format!("/rental-contracts/{contract_id}/payment-schedule/{period_start}/confirm"),
            token,
            Some(json!({ "receivedOn": received_on })),
        ))
        .await
        .unwrap()
}

// ---------------------------------------------------------------------

#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn lists_the_current_months_schedule_entry_for_a_new_contract() {
    let (app, state) = test_app().await;
    let (_workspace, token) = provision_workspace(&state, "schedule-basic").await;
    let contract_id = create_contract_via_http(&app, &token, "Jan").await;

    let response = get_payment_schedule(&app, &token).await;
    assert_eq!(response.status(), StatusCode::OK);
    let body = json_body(response).await;
    let entries = body["entries"].as_array().unwrap();
    let entry = entries
        .iter()
        .find(|e| {
            e["contractId"] == contract_id && e["periodStart"] == current_period_start().to_string()
        })
        .expect("the current month's schedule entry");
    assert_eq!(entry["expectedAmountMinor"], 1_450_000);
    assert_eq!(entry["paidAmountMinor"], 0);
    assert_eq!(entry["currencyCode"], "CZK");
    assert_eq!(entry["propertyName"], "Dům Křižíkova");
    assert_eq!(entry["unitName"], "Byt 1");
    assert_eq!(entry["tenantName"], "Jan Novák");
    assert!(entry["status"] == "upcoming" || entry["status"] == "overdue");

    let next_period = if current_period_start().month() == 12 {
        NaiveDate::from_ymd_opt(current_period_start().year() + 1, 1, 1).unwrap()
    } else {
        NaiveDate::from_ymd_opt(
            current_period_start().year(),
            current_period_start().month() + 1,
            1,
        )
        .unwrap()
    };
    assert!(
        entries
            .iter()
            .any(|e| e["contractId"] == contract_id && e["periodStart"] == next_period.to_string()),
        "next month's schedule entry should already be generated ahead of time"
    );
}

#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn confirming_a_period_marks_it_paid_and_reversal_marks_it_unpaid_again() {
    let (app, state) = test_app().await;
    let (_workspace, token) = provision_workspace(&state, "schedule-confirm").await;
    let contract_id = create_contract_via_http(&app, &token, "Petr").await;
    let period = current_period_start();
    let today = Utc::now().date_naive().to_string();
    // Viewing the schedule is what generates it (see the module doc
    // comment) — confirming never generates on its own.
    get_payment_schedule(&app, &token).await;

    let confirm_response =
        confirm_payment_schedule(&app, &token, &contract_id, period, &today).await;
    assert_eq!(confirm_response.status(), StatusCode::CREATED);
    let confirmed = json_body(confirm_response).await;
    assert_eq!(confirmed["kind"], "receipt");
    assert_eq!(confirmed["amountMinor"], 1_450_000);
    assert_eq!(confirmed["method"], "bank_transfer");

    let schedule = json_body(get_payment_schedule(&app, &token).await).await;
    let entry = schedule["entries"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["contractId"] == contract_id && e["periodStart"] == period.to_string())
        .unwrap();
    assert_eq!(entry["paidAmountMinor"], 1_450_000);
    assert_eq!(entry["status"], "paid");

    let payment_id = confirmed["id"].as_str().unwrap();
    let reverse_response = app
        .clone()
        .oneshot(request(
            "POST",
            &format!("/rental-contracts/{contract_id}/payments/{payment_id}/reverse"),
            &token,
            Some(json!({ "reason": "Recorded against the wrong month" })),
        ))
        .await
        .unwrap();
    assert_eq!(reverse_response.status(), StatusCode::CREATED);

    let schedule_after = json_body(get_payment_schedule(&app, &token).await).await;
    let entry_after = schedule_after["entries"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["contractId"] == contract_id && e["periodStart"] == period.to_string())
        .unwrap();
    assert_eq!(entry_after["paidAmountMinor"], 0);
    assert_ne!(entry_after["status"], "paid");
}

#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn confirming_an_already_paid_period_is_rejected() {
    let (app, state) = test_app().await;
    let (_workspace, token) = provision_workspace(&state, "schedule-already-paid").await;
    let contract_id = create_contract_via_http(&app, &token, "Eva").await;
    let period = current_period_start();
    let today = Utc::now().date_naive().to_string();
    get_payment_schedule(&app, &token).await;

    let first = confirm_payment_schedule(&app, &token, &contract_id, period, &today).await;
    assert_eq!(first.status(), StatusCode::CREATED);

    let second = confirm_payment_schedule(&app, &token, &contract_id, period, &today).await;
    assert_eq!(second.status(), StatusCode::CONFLICT);
    assert_eq!(
        json_body(second).await["error"]["code"],
        "payment_schedule_period_already_paid"
    );
}

#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn confirming_a_period_with_nothing_scheduled_is_rejected() {
    let (app, state) = test_app().await;
    let (_workspace, token) = provision_workspace(&state, "schedule-not-scheduled").await;
    let contract_id = create_contract_via_http(&app, &token, "Karel").await;
    // A period far in the past never gets auto-generated by the schedule
    // listing (which only ensures "this month"/"next month"), so nothing
    // has been scheduled for it.
    let ungenerated_period = NaiveDate::from_ymd_opt(2020, 1, 1).unwrap();
    let today = Utc::now().date_naive().to_string();

    let response =
        confirm_payment_schedule(&app, &token, &contract_id, ungenerated_period, &today).await;
    assert_eq!(response.status(), StatusCode::NOT_FOUND);
    assert_eq!(
        json_body(response).await["error"]["code"],
        "payment_schedule_period_not_found"
    );
}

#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn workspace_a_cannot_see_workspace_bs_schedule_or_confirm_against_it() {
    let (app, state) = test_app().await;
    let (_workspace_a, token_a) = provision_workspace(&state, "schedule-isolation-a").await;
    let (_workspace_b, token_b) = provision_workspace(&state, "schedule-isolation-b").await;
    let contract_id = create_contract_via_http(&app, &token_b, "Tomáš").await;

    let schedule_a = json_body(get_payment_schedule(&app, &token_a).await).await;
    assert!(schedule_a["entries"]
        .as_array()
        .unwrap()
        .iter()
        .all(|e| e["contractId"] != contract_id));

    let today = Utc::now().date_naive().to_string();
    let response =
        confirm_payment_schedule(&app, &token_a, &contract_id, current_period_start(), &today)
            .await;
    assert_eq!(response.status(), StatusCode::NOT_FOUND);
    assert_eq!(
        json_body(response).await["error"]["code"],
        "contract_not_found"
    );
}

#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn the_daily_sweep_generates_schedules_without_anyone_viewing_the_page() {
    let (app, state) = test_app().await;
    let (workspace_id, token) = provision_workspace(&state, "schedule-sweep").await;
    let contract_id = create_contract_via_http(&app, &token, "Lucie").await;

    let summary = api::scheduler::run_scheduled_generation_once(&state.db_pool)
        .await
        .unwrap();
    assert!(summary.contracts_processed >= 1);

    let contract_uuid: Uuid = contract_id.parse().unwrap();
    let schedule =
        db::payment_schedule::list_for_contract(&state.db_pool, contract_uuid, workspace_id)
            .await
            .unwrap();
    assert!(schedule
        .iter()
        .any(|entry| entry.period_start == current_period_start()));
}

#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn the_schedule_list_excludes_periods_outside_this_month_and_next_month() {
    let (app, state) = test_app().await;
    let (workspace_id, token) = provision_workspace(&state, "schedule-window").await;
    let contract_id = create_contract_via_http(&app, &token, "Barbora").await;
    let contract_uuid: Uuid = contract_id.parse().unwrap();

    // Directly generate a long-past period the same way an old sweep run
    // once would have — the schedule listing must never surface it, even
    // though `db::payment_schedule::list_for_contract` itself still would.
    let stale_period = NaiveDate::from_ymd_opt(2020, 1, 1).unwrap();
    db::monthly_obligations::generate_for_period(
        &state.db_pool,
        contract_uuid,
        workspace_id,
        stale_period,
    )
    .await
    .unwrap();

    let schedule = json_body(get_payment_schedule(&app, &token).await).await;
    let entries = schedule["entries"].as_array().unwrap();
    assert!(
        entries
            .iter()
            .all(|e| e["contractId"] != contract_id || e["periodStart"] != stale_period.to_string()),
        "a period outside this month/next month must not appear in the schedule list"
    );
    assert!(entries.iter().any(|e| e["contractId"] == contract_id
        && e["periodStart"] == current_period_start().to_string()));
}

#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn every_payment_schedule_endpoint_requires_authentication() {
    let (app, _state) = test_app().await;
    let contract_id = Uuid::new_v4();

    for (method, uri) in [
        ("GET", "/payment-schedule".to_string()),
        (
            "POST",
            format!(
                "/rental-contracts/{contract_id}/payment-schedule/{}/confirm",
                current_period_start()
            ),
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
