//! HTTP-level integration tests for bank statement import staging (Phase
//! 3, PR 3.6), against a real PostgreSQL instance.
//!
//! See `properties_flow.rs`'s module doc comment for the shared
//! conventions this file follows (workspace isolation with at least two
//! real workspaces per isolation test, stable JSON error shapes).
//! Workspace-scoped, not contract-nested — no contract needs to exist at
//! all for these tests, unlike most other `*_flow.rs` files.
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

const FIO_HEADER: &str =
    "ID pohybu;Datum;Objem;Měna;Protiúčet;Kód banky;VS;KS;SS;Zpráva pro příjemce";

fn fio_csv_content(id: &str, amount: &str) -> String {
    format!("{FIO_HEADER}\n{id};15.03.2027;{amount};CZK;9876543210;0800;2027001;;;Najem byt 5")
}

async fn create_import(
    app: &axum::Router,
    token: &str,
    format: &str,
    file_name: &str,
    content: &str,
) -> axum::response::Response {
    app.clone()
        .oneshot(request(
            "POST",
            "/bank-statement-imports",
            token,
            Some(json!({
                "format": format,
                "fileName": file_name,
                "content": content,
            })),
        ))
        .await
        .unwrap()
}

async fn list_imports(app: &axum::Router, token: &str) -> axum::response::Response {
    app.clone()
        .oneshot(request("GET", "/bank-statement-imports", token, None))
        .await
        .unwrap()
}

async fn list_candidates(
    app: &axum::Router,
    token: &str,
    import_id: &str,
) -> axum::response::Response {
    app.clone()
        .oneshot(request(
            "GET",
            &format!("/bank-statement-imports/{import_id}/candidates"),
            token,
            None,
        ))
        .await
        .unwrap()
}

// ---------------------------------------------------------------------

#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn creates_a_fio_csv_import_and_lists_it_with_its_candidates() {
    let (app, state) = test_app().await;
    let (_workspace, token) = provision_workspace(&state, "bsi-basic").await;

    let response = create_import(
        &app,
        &token,
        "fio_csv",
        "statement.csv",
        &fio_csv_content("1", "1450,00"),
    )
    .await;
    assert_eq!(response.status(), StatusCode::CREATED);
    let created = json_body(response).await;
    assert_eq!(created["format"], "fio_csv");
    assert_eq!(created["fileName"], "statement.csv");
    assert_eq!(created["parsedLineCount"], 1);
    assert_eq!(created["stagedCount"], 1);
    assert_eq!(created["duplicateCount"], 0);
    assert_eq!(created["skippedCount"], 0);
    let import_id = created["id"].as_str().unwrap().to_string();

    let listed = json_body(list_imports(&app, &token).await).await;
    let imports = listed["imports"].as_array().unwrap();
    assert!(imports.iter().any(|i| i["id"] == import_id));

    let candidates_response = list_candidates(&app, &token, &import_id).await;
    assert_eq!(candidates_response.status(), StatusCode::OK);
    let candidates_body = json_body(candidates_response).await;
    let candidates = candidates_body["candidates"].as_array().unwrap();
    assert_eq!(candidates.len(), 1);
    assert_eq!(candidates[0]["amountMinor"], 145_000);
    assert_eq!(candidates[0]["currencyCode"], "CZK");
    assert_eq!(candidates[0]["sourceIdentifier"], "fio:1");
    assert_eq!(candidates[0]["importId"], import_id);
}

#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn creates_an_abo_import() {
    let (app, state) = test_app().await;
    let (_workspace, token) = provision_workspace(&state, "bsi-abo").await;

    // A minimal, syntactically valid `075` line: record type, own account
    // (16), external account (16), item id (13), amount (12, minor
    // units), value code (1, "2" = credit), then padding out to the
    // currency/date fields this parser reads at fixed character offsets
    // (see `domain::bank_statement_import::parse_abo`'s doc comment).
    let line = format!(
        "075{own:16}{ext:16}{item:13}{amount:0>12}2{pad:56}{currency:5}{date:6}",
        own = "1234567890123456",
        ext = "9876543210123456",
        item = "0000000000001",
        amount = "145000000",
        pad = "",
        currency = "",
        date = "150327",
    );

    let response = create_import(&app, &token, "abo", "statement.gpc", &line).await;
    assert_eq!(response.status(), StatusCode::CREATED);
    let created = json_body(response).await;
    assert_eq!(created["format"], "abo");
    assert_eq!(created["stagedCount"], 1);
}

#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn reuploading_the_same_statement_marks_it_as_a_duplicate_not_a_new_candidate() {
    let (app, state) = test_app().await;
    let (_workspace, token) = provision_workspace(&state, "bsi-dup").await;
    let content = fio_csv_content("42", "1450,00");

    let first = create_import(&app, &token, "fio_csv", "statement-1.csv", &content).await;
    assert_eq!(first.status(), StatusCode::CREATED);

    let second = create_import(&app, &token, "fio_csv", "statement-2.csv", &content).await;
    assert_eq!(second.status(), StatusCode::CREATED);
    let second_body = json_body(second).await;
    assert_eq!(second_body["stagedCount"], 0);
    assert_eq!(second_body["duplicateCount"], 1);
}

#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn rejects_an_unknown_format() {
    let (app, state) = test_app().await;
    let (_workspace, token) = provision_workspace(&state, "bsi-format").await;

    let response = create_import(&app, &token, "mt940", "statement.txt", "irrelevant").await;
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    let body = json_body(response).await;
    assert_eq!(body["error"]["code"], "validation_failed");
    assert_eq!(body["error"]["details"]["fields"][0]["field"], "format");
}

#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn rejects_content_with_no_recognizable_transactions() {
    let (app, state) = test_app().await;
    let (_workspace, token) = provision_workspace(&state, "bsi-empty").await;

    let response = create_import(&app, &token, "fio_csv", "statement.csv", FIO_HEADER).await;
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    let body = json_body(response).await;
    assert_eq!(body["error"]["code"], "validation_failed");
    assert_eq!(body["error"]["details"]["fields"][0]["field"], "content");
    assert_eq!(
        body["error"]["details"]["fields"][0]["code"],
        "no_transactions"
    );
}

#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn rejects_a_blank_file_name() {
    let (app, state) = test_app().await;
    let (_workspace, token) = provision_workspace(&state, "bsi-filename").await;

    let response = create_import(
        &app,
        &token,
        "fio_csv",
        "   ",
        &fio_csv_content("1", "1450,00"),
    )
    .await;
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    let body = json_body(response).await;
    assert_eq!(body["error"]["code"], "validation_failed");
    assert_eq!(body["error"]["details"]["fields"][0]["field"], "fileName");
}

#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn candidates_for_an_unknown_import_return_404() {
    let (app, state) = test_app().await;
    let (_workspace, token) = provision_workspace(&state, "bsi-notfound").await;

    let response = list_candidates(&app, &token, &Uuid::new_v4().to_string()).await;
    assert_eq!(response.status(), StatusCode::NOT_FOUND);
    let body = json_body(response).await;
    assert_eq!(body["error"]["code"], "bank_statement_import_not_found");
}

#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn workspace_a_cannot_see_workspace_bs_imports_or_candidates() {
    let (app, state) = test_app().await;
    let (_workspace_a, token_a) = provision_workspace(&state, "bsi-isolation-a").await;
    let (_workspace_b, token_b) = provision_workspace(&state, "bsi-isolation-b").await;

    let created = json_body(
        create_import(
            &app,
            &token_b,
            "fio_csv",
            "statement.csv",
            &fio_csv_content("99", "1450,00"),
        )
        .await,
    )
    .await;
    let import_id = created["id"].as_str().unwrap().to_string();

    let listed_a = json_body(list_imports(&app, &token_a).await).await;
    assert!(listed_a["imports"]
        .as_array()
        .unwrap()
        .iter()
        .all(|i| i["id"] != import_id));

    let candidates_response = list_candidates(&app, &token_a, &import_id).await;
    assert_eq!(candidates_response.status(), StatusCode::NOT_FOUND);
    assert_eq!(
        json_body(candidates_response).await["error"]["code"],
        "bank_statement_import_not_found"
    );
}

#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn every_bank_statement_import_endpoint_requires_authentication() {
    let (app, _state) = test_app().await;
    let import_id = Uuid::new_v4();

    for (method, uri, body) in [
        (
            "POST",
            "/bank-statement-imports".to_string(),
            Some(json!({})),
        ),
        ("GET", "/bank-statement-imports".to_string(), None),
        (
            "GET",
            format!("/bank-statement-imports/{import_id}/candidates"),
            None,
        ),
    ] {
        let mut builder = Request::builder().method(method).uri(&uri);
        let request_body = match body {
            Some(value) => {
                builder = builder.header(header::CONTENT_TYPE, "application/json");
                Body::from(value.to_string())
            }
            None => Body::empty(),
        };
        let response = app
            .clone()
            .oneshot(builder.body(request_body).unwrap())
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
        assert_eq!(
            json_body(response).await["error"]["code"],
            "authentication_required"
        );
    }
}
