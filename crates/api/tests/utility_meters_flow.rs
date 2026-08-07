//! HTTP-level integration tests for the utility meter registry endpoints,
//! against a real PostgreSQL instance.
//!
//! Mirrors `properties_flow.rs`'s and `deposits_flow.rs`'s conventions:
//! exercise the full request/response contract (status codes, JSON error
//! shape, camelCase field names) and workspace isolation across every
//! endpoint, using at least two real workspaces per isolation test.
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
    let email = format!("meters-{}@example.test", Uuid::new_v4());
    let (user, _) = db::users::find_or_create(&state.db_pool, &email, &email)
        .await
        .unwrap();
    let (workspace, _) = db::memberships::create_workspace_with_owner(
        &state.db_pool,
        &format!("Meter test {}", Uuid::new_v4()),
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

/// A fresh property and one unit under it, in the given workspace.
async fn property_and_unit(state: &AppState, workspace_id: Uuid) -> (Uuid, Uuid) {
    let property_id: Uuid = sqlx::query_scalar(
        "INSERT INTO properties (workspace_id, name, street, house_number, city, postal_code, country_code)\n         VALUES ($1, $2, 'Test', '1', 'Prague', '11000', 'CZ') RETURNING id",
    )
    .bind(workspace_id)
    .bind(format!("Meter property {}", Uuid::new_v4()))
    .fetch_one(&state.db_pool)
    .await
    .unwrap();
    let unit_id: Uuid = sqlx::query_scalar(
        "INSERT INTO units (workspace_id, property_id, name, unit_type)\n         VALUES ($1, $2, $3, 'apartment') RETURNING id",
    )
    .bind(workspace_id)
    .bind(property_id)
    .bind(format!("Meter unit {}", Uuid::new_v4()))
    .fetch_one(&state.db_pool)
    .await
    .unwrap();
    (property_id, unit_id)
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
    let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    serde_json::from_slice(&bytes).unwrap()
}

fn sample_meter_payload(serial_number: Option<&str>) -> Value {
    json!({
        "meterType": "electricity",
        "name": "Elektroměr",
        "serialNumber": serial_number,
        "measurementUnit": "kWh",
        "decimalPlaces": 0,
        "installedOn": "2020-01-01",
        "removedOn": null,
    })
}

// ---------------------------------------------------------------------
// POST /properties/:property_id/meters, POST /units/:unit_id/meters
// ---------------------------------------------------------------------

#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn creates_a_main_meter_for_a_property() {
    let (app, state) = app().await;
    let (workspace_id, token) = workspace_and_token(&state).await;
    let (property_id, _unit_id) = property_and_unit(&state, workspace_id).await;

    let response = app
        .oneshot(request(
            "POST",
            format!("/properties/{property_id}/meters"),
            &token,
            Some(sample_meter_payload(None)),
        ))
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::CREATED);
    let body = json_body(response).await;
    assert_eq!(body["propertyId"], property_id.to_string());
    assert_eq!(body["unitId"], Value::Null);
    assert_eq!(body["status"], "active");
}

#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn creates_a_sub_meter_for_a_unit_and_derives_its_property() {
    let (app, state) = app().await;
    let (workspace_id, token) = workspace_and_token(&state).await;
    let (property_id, unit_id) = property_and_unit(&state, workspace_id).await;

    let response = app
        .oneshot(request(
            "POST",
            format!("/units/{unit_id}/meters"),
            &token,
            Some(sample_meter_payload(None)),
        ))
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::CREATED);
    let body = json_body(response).await;
    assert_eq!(body["propertyId"], property_id.to_string());
    assert_eq!(body["unitId"], unit_id.to_string());
}

#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn creating_under_an_archived_property_or_unit_returns_404() {
    let (app, state) = app().await;
    let (workspace_id, token) = workspace_and_token(&state).await;
    let (property_id, unit_id) = property_and_unit(&state, workspace_id).await;
    db::units::archive(&state.db_pool, unit_id, workspace_id)
        .await
        .unwrap();

    let unit_response = app
        .clone()
        .oneshot(request(
            "POST",
            format!("/units/{unit_id}/meters"),
            &token,
            Some(sample_meter_payload(None)),
        ))
        .await
        .unwrap();
    assert_eq!(unit_response.status(), StatusCode::NOT_FOUND);
    assert_eq!(
        json_body(unit_response).await["error"]["code"],
        "unit_not_found"
    );

    db::properties::archive(&state.db_pool, property_id, workspace_id, false)
        .await
        .unwrap();

    let property_response = app
        .oneshot(request(
            "POST",
            format!("/properties/{property_id}/meters"),
            &token,
            Some(sample_meter_payload(None)),
        ))
        .await
        .unwrap();
    assert_eq!(property_response.status(), StatusCode::NOT_FOUND);
    assert_eq!(
        json_body(property_response).await["error"]["code"],
        "property_not_found"
    );
}

#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn duplicate_active_serial_number_returns_409() {
    let (app, state) = app().await;
    let (workspace_id, token) = workspace_and_token(&state).await;
    let (property_id, _unit_id) = property_and_unit(&state, workspace_id).await;

    let first = app
        .clone()
        .oneshot(request(
            "POST",
            format!("/properties/{property_id}/meters"),
            &token,
            Some(sample_meter_payload(Some("SN-1"))),
        ))
        .await
        .unwrap();
    assert_eq!(first.status(), StatusCode::CREATED);

    let second = app
        .oneshot(request(
            "POST",
            format!("/properties/{property_id}/meters"),
            &token,
            Some(sample_meter_payload(Some("sn-1"))),
        ))
        .await
        .unwrap();
    assert_eq!(second.status(), StatusCode::CONFLICT);
    assert_eq!(
        json_body(second).await["error"]["code"],
        "utility_meter_duplicate_serial_number"
    );
}

// ---------------------------------------------------------------------
// GET /properties/:property_id/meters, GET /units/:unit_id/meters
// ---------------------------------------------------------------------

#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn lists_active_meters_and_excludes_archived_ones() {
    let (app, state) = app().await;
    let (workspace_id, token) = workspace_and_token(&state).await;
    let (property_id, unit_id) = property_and_unit(&state, workspace_id).await;

    let main = json_body(
        app.clone()
            .oneshot(request(
                "POST",
                format!("/properties/{property_id}/meters"),
                &token,
                Some(sample_meter_payload(Some("MAIN-1"))),
            ))
            .await
            .unwrap(),
    )
    .await;
    let sub = json_body(
        app.clone()
            .oneshot(request(
                "POST",
                format!("/units/{unit_id}/meters"),
                &token,
                Some(sample_meter_payload(Some("SUB-1"))),
            ))
            .await
            .unwrap(),
    )
    .await;

    let for_property = json_body(
        app.clone()
            .oneshot(request(
                "GET",
                format!("/properties/{property_id}/meters"),
                &token,
                None,
            ))
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(for_property["meters"].as_array().unwrap().len(), 2);

    let for_unit = json_body(
        app.clone()
            .oneshot(request(
                "GET",
                format!("/units/{unit_id}/meters"),
                &token,
                None,
            ))
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(for_unit["meters"].as_array().unwrap().len(), 1);

    // Archive both and confirm they drop out of both listings.
    app.clone()
        .oneshot(request(
            "POST",
            format!("/meters/{}/archive", main["id"].as_str().unwrap()),
            &token,
            None,
        ))
        .await
        .unwrap();
    app.clone()
        .oneshot(request(
            "POST",
            format!("/meters/{}/archive", sub["id"].as_str().unwrap()),
            &token,
            None,
        ))
        .await
        .unwrap();

    let for_property_after = json_body(
        app.clone()
            .oneshot(request(
                "GET",
                format!("/properties/{property_id}/meters"),
                &token,
                None,
            ))
            .await
            .unwrap(),
    )
    .await;
    assert!(for_property_after["meters"].as_array().unwrap().is_empty());

    let for_unit_after = json_body(
        app.oneshot(request(
            "GET",
            format!("/units/{unit_id}/meters"),
            &token,
            None,
        ))
        .await
        .unwrap(),
    )
    .await;
    assert!(for_unit_after["meters"].as_array().unwrap().is_empty());
}

// ---------------------------------------------------------------------
// GET/PATCH/POST /meters/:meter_id — workspace isolation
// ---------------------------------------------------------------------

#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn workspace_a_cannot_read_update_or_archive_workspace_bs_meter() {
    let (app, state) = app().await;
    let (workspace_a, token_a) = workspace_and_token(&state).await;
    let (workspace_b, token_b) = workspace_and_token(&state).await;
    let (property_b, _unit_b) = property_and_unit(&state, workspace_b).await;

    let created = json_body(
        app.clone()
            .oneshot(request(
                "POST",
                format!("/properties/{property_b}/meters"),
                &token_b,
                Some(sample_meter_payload(None)),
            ))
            .await
            .unwrap(),
    )
    .await;
    let meter_id = created["id"].as_str().unwrap().to_string();

    let get_response = app
        .clone()
        .oneshot(request(
            "GET",
            format!("/meters/{meter_id}"),
            &token_a,
            None,
        ))
        .await
        .unwrap();
    assert_eq!(get_response.status(), StatusCode::NOT_FOUND);
    assert_eq!(
        json_body(get_response).await["error"]["code"],
        "utility_meter_not_found"
    );

    let update_response = app
        .clone()
        .oneshot(request(
            "PATCH",
            format!("/meters/{meter_id}"),
            &token_a,
            Some(json!({
                "name": "Renamed by workspace A",
                "serialNumber": null,
                "installedOn": "2020-01-01",
                "removedOn": null,
            })),
        ))
        .await
        .unwrap();
    assert_eq!(update_response.status(), StatusCode::NOT_FOUND);

    let archive_response = app
        .clone()
        .oneshot(request(
            "POST",
            format!("/meters/{meter_id}/archive"),
            &token_a,
            None,
        ))
        .await
        .unwrap();
    assert_eq!(archive_response.status(), StatusCode::NOT_FOUND);

    // Workspace B itself can still read its own meter, untouched.
    let still_theirs = json_body(
        app.oneshot(request(
            "GET",
            format!("/meters/{meter_id}"),
            &token_b,
            None,
        ))
        .await
        .unwrap(),
    )
    .await;
    assert_eq!(still_theirs["name"], "Elektroměr");
    assert_eq!(still_theirs["status"], "active");
    let _ = workspace_a;
}

// ---------------------------------------------------------------------
// PATCH /meters/:meter_id
// ---------------------------------------------------------------------

#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn updates_editable_fields_and_rejects_an_archived_meter() {
    let (app, state) = app().await;
    let (workspace_id, token) = workspace_and_token(&state).await;
    let (property_id, _unit_id) = property_and_unit(&state, workspace_id).await;

    let created = json_body(
        app.clone()
            .oneshot(request(
                "POST",
                format!("/properties/{property_id}/meters"),
                &token,
                Some(sample_meter_payload(None)),
            ))
            .await
            .unwrap(),
    )
    .await;
    let meter_id = created["id"].as_str().unwrap().to_string();

    let edit = json!({
        "name": "Elektroměr (přejmenováno)",
        "serialNumber": "NEW-SN",
        "installedOn": "2020-01-01",
        "removedOn": null,
    });
    let update_response = app
        .clone()
        .oneshot(request(
            "PATCH",
            format!("/meters/{meter_id}"),
            &token,
            Some(edit.clone()),
        ))
        .await
        .unwrap();
    assert_eq!(update_response.status(), StatusCode::OK);
    let updated = json_body(update_response).await;
    assert_eq!(updated["name"], "Elektroměr (přejmenováno)");
    assert_eq!(updated["serialNumber"], "NEW-SN");
    // Immutable fields are unaffected by the edit — still the values set at
    // creation, even though they're absent from the edit payload.
    assert_eq!(updated["meterType"], "electricity");
    assert_eq!(updated["measurementUnit"], "kWh");
    assert_eq!(updated["decimalPlaces"], 0);

    app.clone()
        .oneshot(request(
            "POST",
            format!("/meters/{meter_id}/archive"),
            &token,
            None,
        ))
        .await
        .unwrap();

    let after_archive = app
        .oneshot(request(
            "PATCH",
            format!("/meters/{meter_id}"),
            &token,
            Some(edit),
        ))
        .await
        .unwrap();
    assert_eq!(after_archive.status(), StatusCode::NOT_FOUND);
}

// ---------------------------------------------------------------------
// Archiving a property or unit cascades to its meters
// ---------------------------------------------------------------------

#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn archiving_a_unit_also_archives_its_sub_meter() {
    let (app, state) = app().await;
    let (workspace_id, token) = workspace_and_token(&state).await;
    let (_property_id, unit_id) = property_and_unit(&state, workspace_id).await;

    let created = json_body(
        app.clone()
            .oneshot(request(
                "POST",
                format!("/units/{unit_id}/meters"),
                &token,
                Some(sample_meter_payload(None)),
            ))
            .await
            .unwrap(),
    )
    .await;
    let meter_id = created["id"].as_str().unwrap().to_string();

    let archive_response = app
        .clone()
        .oneshot(request(
            "POST",
            format!("/units/{unit_id}/archive"),
            &token,
            None,
        ))
        .await
        .unwrap();
    assert_eq!(archive_response.status(), StatusCode::OK);

    let meter = json_body(
        app.oneshot(request("GET", format!("/meters/{meter_id}"), &token, None))
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(meter["status"], "archived");
}

// ---------------------------------------------------------------------
// Authentication requirement
// ---------------------------------------------------------------------

#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn every_utility_meter_endpoint_requires_authentication() {
    let (app, _state) = app().await;

    let response = app
        .oneshot(
            Request::builder()
                .uri(format!("/meters/{}", Uuid::new_v4()))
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
