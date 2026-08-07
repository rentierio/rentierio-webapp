//! HTTP integration coverage for the security-deposit ledger.
//!
//! Requires migrated PostgreSQL and is run by `task test:integration`.

use std::sync::Arc;

use api::auth::jwt::{issue_access_token, AccessTokenClaims, AccessTokenRequest};
use api::config::Config;
use api::state::AppState;
use axum::body::{to_bytes, Body};
use axum::http::{header, Request, StatusCode};
use chrono::Utc;
use domain::rental_contract::MAX_AMOUNT_MINOR;
use serde_json::{json, Value};
use tower::ServiceExt;
use uuid::Uuid;

fn test_config() -> Config {
    Config {
        database_url: std::env::var("DATABASE_URL").unwrap_or_else(|_| {
            "postgres://tenant_dev:tenant_dev_password@127.0.0.1:5432/tenant_dev".to_string()
        }),
        ..Config::test_default()
    }
}

async fn app() -> (axum::Router, AppState) {
    let config = test_config();
    let state = AppState {
        db_pool: db::connect_lazy(&config.database_url).unwrap(),
        config: Arc::new(config),
    };
    (
        api::build_router(state.clone(), api::rate_limit::auth_governor_config()),
        state,
    )
}

async fn workspace_and_token(state: &AppState) -> (Uuid, String) {
    let email = format!("deposits-{}@example.test", Uuid::new_v4());
    let (user, _) = db::users::find_or_create(&state.db_pool, &email, &email)
        .await
        .unwrap();
    let (workspace, _) = db::memberships::create_workspace_with_owner(
        &state.db_pool,
        &format!("Deposit test {}", Uuid::new_v4()),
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

async fn contract(state: &AppState, workspace_id: Uuid) -> Uuid {
    let property_id: Uuid = sqlx::query_scalar(
        "INSERT INTO properties (workspace_id, name, street, house_number, city, postal_code, country_code)\n         VALUES ($1, $2, 'Test', '1', 'Prague', '11000', 'CZ') RETURNING id",
    )
    .bind(workspace_id)
    .bind(format!("Deposit property {}", Uuid::new_v4()))
    .fetch_one(&state.db_pool)
    .await
    .unwrap();
    let unit_id: Uuid = sqlx::query_scalar(
        "INSERT INTO units (workspace_id, property_id, name, unit_type)\n         VALUES ($1, $2, $3, 'apartment') RETURNING id",
    )
    .bind(workspace_id)
    .bind(property_id)
    .bind(format!("Deposit unit {}", Uuid::new_v4()))
    .fetch_one(&state.db_pool)
    .await
    .unwrap();
    sqlx::query_scalar(
        "INSERT INTO rental_contracts\n         (workspace_id, unit_id, starts_on, monthly_rent_amount_minor, currency_code, payment_due_day, required_deposit_amount_minor)\n         VALUES ($1, $2, '2026-01-01', 100000, 'CZK', 15, 2900000) RETURNING id",
    )
    .bind(workspace_id)
    .bind(unit_id)
    .fetch_one(&state.db_pool)
    .await
    .unwrap()
}

fn request(method: &str, uri: String, token: &str, body: Option<Value>) -> Request<Body> {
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
    serde_json::from_slice(&to_bytes(response.into_body(), usize::MAX).await.unwrap()).unwrap()
}

#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn ledger_is_immutable_and_keeps_contractual_and_held_amounts_separate() {
    let (app, state) = app().await;
    let (workspace_id, token) = workspace_and_token(&state).await;
    let contract_id = contract(&state, workspace_id).await;
    let uri = format!("/rental-contracts/{contract_id}/deposit-transactions");

    let initial = app
        .clone()
        .oneshot(request("GET", uri.clone(), &token, None))
        .await
        .unwrap();
    assert_eq!(initial.status(), StatusCode::OK);
    let initial = json_body(initial).await;
    assert_eq!(initial["requiredAmountMinor"], 2_900_000);
    assert_eq!(initial["heldAmountMinor"], 0);

    let receipt = app
        .clone()
        .oneshot(request(
            "POST",
            uri.clone(),
            &token,
            Some(json!({
                "kind": "receipt", "amountMinor": 2_900_000, "occurredOn": "2026-01-02",
                "reason": null, "reversesTransactionId": null,
            })),
        ))
        .await
        .unwrap();
    assert_eq!(receipt.status(), StatusCode::CREATED);
    let receipt = json_body(receipt).await;
    assert_eq!(receipt["balanceEffectMinor"], 2_900_000);

    let return_response = app
        .clone()
        .oneshot(request(
            "POST",
            uri.clone(),
            &token,
            Some(json!({
                "kind": "partial_return", "amountMinor": 300_000, "occurredOn": "2026-01-03",
                "reason": null, "reversesTransactionId": null,
            })),
        ))
        .await
        .unwrap();
    assert_eq!(return_response.status(), StatusCode::CREATED);
    let return_response = json_body(return_response).await;

    let reversal = app
        .clone()
        .oneshot(request(
            "POST",
            uri.clone(),
            &token,
            Some(json!({
                "kind": "reversal", "amountMinor": null, "occurredOn": "2026-01-04",
                "reason": "Duplicate return", "reversesTransactionId": return_response["id"],
            })),
        ))
        .await
        .unwrap();
    assert_eq!(reversal.status(), StatusCode::CREATED);
    assert_eq!(json_body(reversal).await["balanceEffectMinor"], 300_000);

    let ledger = app
        .clone()
        .oneshot(request("GET", uri, &token, None))
        .await
        .unwrap();
    let ledger = json_body(ledger).await;
    assert_eq!(ledger["requiredAmountMinor"], 2_900_000);
    assert_eq!(ledger["heldAmountMinor"], 2_900_000);
    assert_eq!(ledger["transactions"].as_array().unwrap().len(), 3);
}

#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn deposit_endpoints_hide_foreign_contracts_and_reject_cancelled_ones() {
    let (app, state) = app().await;
    let (workspace_id, token) = workspace_and_token(&state).await;
    let contract_id = contract(&state, workspace_id).await;
    let (_other_workspace, other_token) = workspace_and_token(&state).await;
    let uri = format!("/rental-contracts/{contract_id}/deposit-transactions");

    let foreign = app
        .clone()
        .oneshot(request("GET", uri.clone(), &other_token, None))
        .await
        .unwrap();
    assert_eq!(foreign.status(), StatusCode::NOT_FOUND);
    assert_eq!(
        json_body(foreign).await["error"]["code"],
        "contract_not_found"
    );

    sqlx::query("UPDATE rental_contracts SET status = 'cancelled' WHERE id = $1")
        .bind(contract_id)
        .execute(&state.db_pool)
        .await
        .unwrap();
    let cancelled = app
        .clone()
        .oneshot(request(
            "POST",
            uri,
            &token,
            Some(json!({
                "kind": "receipt", "amountMinor": 1, "occurredOn": "2026-01-02",
                "reason": null, "reversesTransactionId": null,
            })),
        ))
        .await
        .unwrap();
    assert_eq!(cancelled.status(), StatusCode::CONFLICT);
    assert_eq!(
        json_body(cancelled).await["error"]["code"],
        "contract_cancelled"
    );
}

#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn closing_an_ended_contract_records_reasoned_deductions_and_returns_exactly_the_remainder() {
    let (app, state) = app().await;
    let (workspace_id, token) = workspace_and_token(&state).await;
    let contract_id = contract(&state, workspace_id).await;
    sqlx::query("UPDATE rental_contracts SET ends_on = '2026-01-31' WHERE id = $1")
        .bind(contract_id)
        .execute(&state.db_pool)
        .await
        .unwrap();
    let transactions_uri = format!("/rental-contracts/{contract_id}/deposit-transactions");
    let close_uri = format!("/rental-contracts/{contract_id}/deposit-close");

    let receipt = app
        .clone()
        .oneshot(request(
            "POST",
            transactions_uri.clone(),
            &token,
            Some(json!({
                "kind": "receipt", "amountMinor": 2_900_000, "occurredOn": "2026-01-02",
                "reason": null, "reversesTransactionId": null,
            })),
        ))
        .await
        .unwrap();
    assert_eq!(receipt.status(), StatusCode::CREATED);

    let excessive_return = app
        .clone()
        .oneshot(request(
            "POST",
            transactions_uri.clone(),
            &token,
            Some(json!({
                "kind": "final_return", "amountMinor": 2_900_001, "occurredOn": "2026-02-01",
                "reason": null, "reversesTransactionId": null,
            })),
        ))
        .await
        .unwrap();
    assert_eq!(excessive_return.status(), StatusCode::CONFLICT);
    assert_eq!(
        json_body(excessive_return).await["error"]["code"],
        "deposit_return_exceeds_held"
    );

    let excessive_deduction = app
        .clone()
        .oneshot(request(
            "POST",
            transactions_uri.clone(),
            &token,
            Some(json!({
                "kind": "deduction", "amountMinor": 2_900_001, "occurredOn": "2026-02-01",
                "reason": "Too large", "reversesTransactionId": null,
            })),
        ))
        .await
        .unwrap();
    assert_eq!(excessive_deduction.status(), StatusCode::CONFLICT);
    assert_eq!(
        json_body(excessive_deduction).await["error"]["code"],
        "deposit_would_become_negative"
    );

    let closing = app
        .clone()
        .oneshot(request(
            "POST",
            close_uri.clone(),
            &token,
            Some(json!({
                "occurredOn": "2026-02-01",
                "deductions": [
                    { "amountMinor": 500_000, "reason": "Repair to kitchen door" },
                    { "amountMinor": 200_000, "reason": "Outstanding keys" }
                ],
            })),
        ))
        .await
        .unwrap();
    assert_eq!(closing.status(), StatusCode::CREATED);
    let closing = json_body(closing).await;
    assert_eq!(closing["heldAmountBeforeMinor"], 2_900_000);
    assert_eq!(closing["deductedAmountMinor"], 700_000);
    assert_eq!(closing["returnedAmountMinor"], 2_200_000);
    assert_eq!(closing["transactions"].as_array().unwrap().len(), 3);
    assert!(closing["transactions"]
        .as_array()
        .unwrap()
        .iter()
        .all(|row| row["closingId"] == closing["id"]));

    let closing_reversal = app
        .clone()
        .oneshot(request(
            "POST",
            transactions_uri.clone(),
            &token,
            Some(json!({
                "kind": "reversal", "amountMinor": null, "occurredOn": "2026-02-02",
                "reason": "Must use a future adjustment workflow",
                "reversesTransactionId": closing["transactions"][0]["id"],
            })),
        ))
        .await
        .unwrap();
    assert_eq!(closing_reversal.status(), StatusCode::CONFLICT);
    assert_eq!(
        json_body(closing_reversal).await["error"]["code"],
        "deposit_closing_transaction_immutable"
    );

    let post_closing_receipt = app
        .clone()
        .oneshot(request(
            "POST",
            transactions_uri.clone(),
            &token,
            Some(json!({
                "kind": "receipt", "amountMinor": 1, "occurredOn": "2026-02-02",
                "reason": null, "reversesTransactionId": null,
            })),
        ))
        .await
        .unwrap();
    assert_eq!(post_closing_receipt.status(), StatusCode::CONFLICT);
    assert_eq!(
        json_body(post_closing_receipt).await["error"]["code"],
        "deposit_closed"
    );

    let ledger = app
        .clone()
        .oneshot(request("GET", transactions_uri, &token, None))
        .await
        .unwrap();
    assert_eq!(json_body(ledger).await["heldAmountMinor"], 0);

    let repeated_close = app
        .oneshot(request(
            "POST",
            close_uri,
            &token,
            Some(json!({ "occurredOn": "2026-02-01", "deductions": [] })),
        ))
        .await
        .unwrap();
    assert_eq!(repeated_close.status(), StatusCode::CONFLICT);
    assert_eq!(
        json_body(repeated_close).await["error"]["code"],
        "deposit_closing_not_available"
    );
}

#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn closing_splits_a_return_larger_than_the_per_movement_limit() {
    let (app, state) = app().await;
    let (workspace_id, token) = workspace_and_token(&state).await;
    let contract_id = contract(&state, workspace_id).await;
    sqlx::query("UPDATE rental_contracts SET ends_on = '2026-01-31' WHERE id = $1")
        .bind(contract_id)
        .execute(&state.db_pool)
        .await
        .unwrap();
    let transactions_uri = format!("/rental-contracts/{contract_id}/deposit-transactions");
    let close_uri = format!("/rental-contracts/{contract_id}/deposit-close");

    for amount_minor in [MAX_AMOUNT_MINOR, 1] {
        let receipt = app
            .clone()
            .oneshot(request(
                "POST",
                transactions_uri.clone(),
                &token,
                Some(json!({
                    "kind": "receipt", "amountMinor": amount_minor, "occurredOn": "2026-01-02",
                    "reason": null, "reversesTransactionId": null,
                })),
            ))
            .await
            .unwrap();
        assert_eq!(receipt.status(), StatusCode::CREATED);
    }

    let closing = app
        .clone()
        .oneshot(request(
            "POST",
            close_uri,
            &token,
            Some(json!({ "occurredOn": "2026-02-01", "deductions": [] })),
        ))
        .await
        .unwrap();
    assert_eq!(closing.status(), StatusCode::CREATED);
    let closing = json_body(closing).await;
    assert_eq!(closing["returnedAmountMinor"], MAX_AMOUNT_MINOR + 1);
    let transactions = closing["transactions"].as_array().unwrap();
    assert_eq!(transactions.len(), 2);
    assert_eq!(transactions[0]["kind"], "final_return");
    assert_eq!(transactions[0]["balanceEffectMinor"], -MAX_AMOUNT_MINOR);
    assert_eq!(transactions[1]["kind"], "final_return");
    assert_eq!(transactions[1]["balanceEffectMinor"], -1);
    assert!(transactions
        .iter()
        .all(|transaction| transaction["closingId"] == closing["id"]));

    let ledger = app
        .oneshot(request("GET", transactions_uri, &token, None))
        .await
        .unwrap();
    assert_eq!(json_body(ledger).await["heldAmountMinor"], 0);
}

#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn closing_rejects_a_future_contract_even_when_the_client_supplies_a_future_date() {
    let (app, state) = app().await;
    let (workspace_id, token) = workspace_and_token(&state).await;
    let contract_id = contract(&state, workspace_id).await;
    sqlx::query("UPDATE rental_contracts SET ends_on = '2099-01-31' WHERE id = $1")
        .bind(contract_id)
        .execute(&state.db_pool)
        .await
        .unwrap();
    let transactions_uri = format!("/rental-contracts/{contract_id}/deposit-transactions");
    let close_uri = format!("/rental-contracts/{contract_id}/deposit-close");

    let receipt = app
        .clone()
        .oneshot(request(
            "POST",
            transactions_uri,
            &token,
            Some(json!({
                "kind": "receipt", "amountMinor": 500_000, "occurredOn": "2026-01-02",
                "reason": null, "reversesTransactionId": null,
            })),
        ))
        .await
        .unwrap();
    assert_eq!(receipt.status(), StatusCode::CREATED);

    let response = app
        .oneshot(request(
            "POST",
            close_uri,
            &token,
            Some(json!({ "occurredOn": "2099-01-31", "deductions": [] })),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::CONFLICT);
    assert_eq!(
        json_body(response).await["error"]["code"],
        "deposit_closing_not_available"
    );
}

#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn closing_rejects_a_date_before_an_existing_later_deposit_movement() {
    let (app, state) = app().await;
    let (workspace_id, token) = workspace_and_token(&state).await;
    let contract_id = contract(&state, workspace_id).await;
    sqlx::query("UPDATE rental_contracts SET ends_on = '2026-01-31' WHERE id = $1")
        .bind(contract_id)
        .execute(&state.db_pool)
        .await
        .unwrap();
    let transactions_uri = format!("/rental-contracts/{contract_id}/deposit-transactions");
    let close_uri = format!("/rental-contracts/{contract_id}/deposit-close");

    let receipt = app
        .clone()
        .oneshot(request(
            "POST",
            transactions_uri,
            &token,
            Some(json!({
                "kind": "receipt", "amountMinor": 500_000, "occurredOn": "2026-02-02",
                "reason": null, "reversesTransactionId": null,
            })),
        ))
        .await
        .unwrap();
    assert_eq!(receipt.status(), StatusCode::CREATED);

    let closing = app
        .oneshot(request(
            "POST",
            close_uri,
            &token,
            Some(json!({ "occurredOn": "2026-02-01", "deductions": [] })),
        ))
        .await
        .unwrap();
    assert_eq!(closing.status(), StatusCode::CONFLICT);
    assert_eq!(
        json_body(closing).await["error"]["code"],
        "deposit_closing_date_before_transaction"
    );
}
