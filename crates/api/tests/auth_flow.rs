//! HTTP-level integration tests for the authentication endpoints, against
//! a real PostgreSQL instance.
//!
//! These deliberately do not go through actual email delivery — that's
//! the Playwright suite's job, using the real Mailpit HTTP API (see
//! `frontend/e2e/auth.spec.ts`). Instead, wherever a test
//! needs a magic-link token to exist, it creates one directly via the
//! `db` crate (the same functions the real endpoint uses internally) and
//! then drives the actual HTTP handler with it — this still exercises the
//! full request/response contract (status codes, JSON shape, cookie
//! attributes) without needing a mail client in Rust.
//!
//! Every test requires PostgreSQL reachable at `DATABASE_URL` (`task
//! dev:up` + `task db:migrate`) and is `#[ignore]`-gated — run via `task
//! test:integration` or `task auth:test`.

use std::sync::Arc;
use std::time::Duration as StdDuration;

use api::auth::jwt::{issue_access_token, AccessTokenClaims, AccessTokenRequest};
use api::auth::tokens;
use api::config::{AppEnv, Config, SmtpTlsMode};
use api::secret::SecretString;
use api::state::AppState;
use axum::body::{to_bytes, Body};
use axum::http::{header, Request, StatusCode};
use chrono::{Duration, Utc};
use serde_json::{json, Value};
use tower::ServiceExt;
use uuid::Uuid;

fn test_database_url() -> String {
    std::env::var("DATABASE_URL").unwrap_or_else(|_| {
        "postgresql://tenant_dev:tenant_dev_password@127.0.0.1:5432/tenant_dev".to_string()
    })
}

fn test_config() -> Config {
    Config {
        app_env: AppEnv::Development,
        public_app_url: url::Url::parse("http://127.0.0.1:3000").unwrap(),
        http_host: "127.0.0.1".parse().unwrap(),
        http_port: 8080,
        database_url: test_database_url(),
        rust_log: "info".to_string(),
        smtp_host: "127.0.0.1".to_string(),
        smtp_port: 1025,
        smtp_from: "tenant-app@localhost".to_string(),
        smtp_username: None,
        smtp_password: None,
        smtp_tls_mode: SmtpTlsMode::None,
        auth_jwt_signing_key: SecretString::new(
            "integration-test-signing-key-at-least-32-bytes".to_string(),
        ),
        auth_jwt_issuer: "rentierio-test".to_string(),
        auth_jwt_audience: "rentierio-test".to_string(),
        auth_access_token_ttl_seconds: 900,
        auth_magic_link_ttl_seconds: 900,
        auth_magic_link_cooldown_seconds: 60,
        auth_refresh_session_ttl_days: 60,
        auth_refresh_cookie_name: "rentierio_refresh".to_string(),
        auth_cookie_secure: false,
        auth_cookie_domain: None,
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

async fn provision_active_user(state: &AppState, prefix: &str) -> (db::users::User, Uuid) {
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
    (user, workspace.id)
}

async fn disable_user(state: &AppState, user_id: Uuid) {
    sqlx::query("UPDATE users SET status = 'disabled' WHERE id = $1")
        .bind(user_id)
        .execute(&state.db_pool)
        .await
        .unwrap();
}

/// Creates a real, valid magic-link token for `user_id` without going
/// through the HTTP request endpoint (which spawns its work and would
/// otherwise send a real email) — returns the plaintext token to submit
/// to `/auth/magic-link/verify`.
async fn create_magic_link_token(state: &AppState, user_id: Uuid, ttl: Duration) -> String {
    let generated = tokens::generate_magic_link_token();
    let now = Utc::now();
    db::magic_links::create_if_not_in_cooldown(
        &state.db_pool,
        user_id,
        &generated.hash,
        now + ttl,
        now - Duration::days(1),
    )
    .await
    .unwrap()
    .expect("a fresh unique user has no prior tokens, so cooldown must not block this");
    generated.value
}

async fn json_body(response: axum::response::Response) -> Value {
    let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    serde_json::from_slice(&bytes).unwrap()
}

fn post_json(uri: &str, body: Value) -> Request<Body> {
    Request::builder()
        .method("POST")
        .uri(uri)
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(body.to_string()))
        .unwrap()
}

fn set_cookie_value(response: &axum::response::Response) -> Option<String> {
    response
        .headers()
        .get(header::SET_COOKIE)
        .and_then(|v| v.to_str().ok())
        .and_then(|raw| raw.split(';').next())
        .map(|pair| pair.trim_start_matches("rentierio_refresh=").to_string())
}

// ---------------------------------------------------------------------
// POST /auth/magic-link/request
// ---------------------------------------------------------------------

#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn magic_link_request_returns_identical_response_for_known_and_unknown_email() {
    let (app, state) = test_app().await;
    let (user, _workspace_id) = provision_active_user(&state, "known").await;

    let known = app
        .clone()
        .oneshot(post_json(
            "/auth/magic-link/request",
            json!({"email": user.email}),
        ))
        .await
        .unwrap();
    let known_status = known.status();
    let known_body = json_body(known).await;

    let unknown = app
        .oneshot(post_json(
            "/auth/magic-link/request",
            json!({"email": unique_email("unknown")}),
        ))
        .await
        .unwrap();
    let unknown_status = unknown.status();
    let unknown_body = json_body(unknown).await;

    assert_eq!(known_status, StatusCode::ACCEPTED);
    assert_eq!(known_status, unknown_status);
    assert_eq!(known_body, unknown_body);
}

#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn magic_link_request_returns_identical_response_for_a_disabled_user() {
    let (app, state) = test_app().await;
    let (user, _workspace_id) = provision_active_user(&state, "disabled").await;
    disable_user(&state, user.id).await;

    let disabled = app
        .clone()
        .oneshot(post_json(
            "/auth/magic-link/request",
            json!({"email": user.email}),
        ))
        .await
        .unwrap();
    let disabled_status = disabled.status();
    let disabled_body = json_body(disabled).await;

    let unknown = app
        .oneshot(post_json(
            "/auth/magic-link/request",
            json!({"email": unique_email("unknown")}),
        ))
        .await
        .unwrap();
    let unknown_status = unknown.status();
    let unknown_body = json_body(unknown).await;

    assert_eq!(disabled_status, unknown_status);
    assert_eq!(disabled_body, unknown_body);
}

#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn magic_link_request_rejects_structurally_invalid_email_with_400() {
    let (app, _state) = test_app().await;

    let response = app
        .oneshot(post_json("/auth/magic-link/request", json!({"email": ""})))
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    let body = json_body(response).await;
    assert_eq!(body["error"]["code"], "invalid_request");
}

#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn magic_link_request_enforces_the_cooldown_at_the_database_level() {
    let (app, state) = test_app().await;
    let (user, _workspace_id) = provision_active_user(&state, "cooldown").await;

    // Seed the first token synchronously (bypassing the handler's spawn),
    // so only a single spawned attempt (from the HTTP request below) is
    // ever racing the cooldown check — polling for ">= 1 then assert == 1"
    // would otherwise be unable to distinguish "the second insert hasn't
    // landed yet" from "the second insert was correctly suppressed".
    create_magic_link_token(&state, user.id, Duration::minutes(15)).await;

    let response = app
        .oneshot(post_json(
            "/auth/magic-link/request",
            json!({"email": user.email}),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::ACCEPTED);

    // The handler spawns its work rather than awaiting it (so response
    // timing can't reveal whether the email was known — see routes.rs);
    // give the single spawned attempt time to run and observe the
    // cooldown before checking that it did not create a second token.
    tokio::time::sleep(StdDuration::from_millis(300)).await;
    let (count,): (i64,) =
        sqlx::query_as("SELECT COUNT(*) FROM magic_link_tokens WHERE user_id = $1")
            .bind(user.id)
            .fetch_one(&state.db_pool)
            .await
            .unwrap();

    assert_eq!(
        count, 1,
        "the cooldown must have suppressed the second request's token"
    );
}

// ---------------------------------------------------------------------
// POST /auth/magic-link/verify
// ---------------------------------------------------------------------

#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn verify_with_a_valid_token_creates_a_session_and_sets_a_correct_cookie() {
    let (app, state) = test_app().await;
    let (user, workspace_id) = provision_active_user(&state, "verify-ok").await;
    let token = create_magic_link_token(&state, user.id, Duration::minutes(15)).await;

    let response = app
        .oneshot(post_json(
            "/auth/magic-link/verify",
            json!({"token": token}),
        ))
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::OK);
    let set_cookie = response
        .headers()
        .get(header::SET_COOKIE)
        .unwrap()
        .to_str()
        .unwrap()
        .to_string();
    assert!(set_cookie.contains("HttpOnly"));
    assert!(set_cookie.contains("SameSite=Lax"));
    assert!(set_cookie.contains("Path=/api/auth"));

    let body = json_body(response).await;
    assert!(body["accessToken"].as_str().unwrap().len() > 20);
    assert_eq!(body["user"]["email"], user.email);
    assert_eq!(body["workspace"]["id"], workspace_id.to_string());
    assert_eq!(body["workspace"]["role"], "owner");
}

#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn verify_rejects_an_unknown_token() {
    let (app, _state) = test_app().await;

    let response = app
        .oneshot(post_json(
            "/auth/magic-link/verify",
            json!({"token": "never-issued-token-value"}),
        ))
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    let body = json_body(response).await;
    assert_eq!(body["error"]["code"], "invalid_credentials");
}

#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn verify_rejects_an_already_used_token() {
    let (app, state) = test_app().await;
    let (user, _workspace_id) = provision_active_user(&state, "verify-reuse").await;
    let token = create_magic_link_token(&state, user.id, Duration::minutes(15)).await;

    let first = app
        .clone()
        .oneshot(post_json(
            "/auth/magic-link/verify",
            json!({"token": token.clone()}),
        ))
        .await
        .unwrap();
    assert_eq!(first.status(), StatusCode::OK);

    let second = app
        .oneshot(post_json(
            "/auth/magic-link/verify",
            json!({"token": token}),
        ))
        .await
        .unwrap();
    assert_eq!(second.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn verify_rejects_an_expired_token() {
    let (app, state) = test_app().await;
    let (user, _workspace_id) = provision_active_user(&state, "verify-expired").await;
    let token = create_magic_link_token(&state, user.id, Duration::seconds(-1)).await;

    let response = app
        .oneshot(post_json(
            "/auth/magic-link/verify",
            json!({"token": token}),
        ))
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn verify_rejects_a_disabled_user() {
    let (app, state) = test_app().await;
    let (user, _workspace_id) = provision_active_user(&state, "verify-disabled").await;
    let token = create_magic_link_token(&state, user.id, Duration::minutes(15)).await;
    disable_user(&state, user.id).await;

    let response = app
        .oneshot(post_json(
            "/auth/magic-link/verify",
            json!({"token": token}),
        ))
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn verify_rejects_a_user_with_zero_workspace_memberships() {
    let (app, state) = test_app().await;
    // Deliberately not provisioned via `provision_active_user` — a real
    // user with no workspace at all (should not be reachable via normal
    // provisioning, but the handler must still fail safely).
    let email = unique_email("no-membership");
    let (user, _) = db::users::find_or_create(&state.db_pool, &email, &email)
        .await
        .unwrap();
    let token = create_magic_link_token(&state, user.id, Duration::minutes(15)).await;

    let response = app
        .oneshot(post_json(
            "/auth/magic-link/verify",
            json!({"token": token}),
        ))
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
}

// ---------------------------------------------------------------------
// GET /auth/me
// ---------------------------------------------------------------------

#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn me_returns_user_and_workspace_for_a_valid_token() {
    let (app, state) = test_app().await;
    let (user, workspace_id) = provision_active_user(&state, "me-ok").await;
    let access_token = issue_access_token(AccessTokenRequest {
        signing_key: &state.config.auth_jwt_signing_key,
        issuer: &state.config.auth_jwt_issuer,
        audience: &state.config.auth_jwt_audience,
        ttl_seconds: state.config.auth_access_token_ttl_seconds,
        claims: AccessTokenClaims {
            user_id: user.id,
            session_id: Uuid::new_v4(),
            workspace_id,
        },
        now: Utc::now(),
    })
    .unwrap();

    let response = app
        .oneshot(
            Request::builder()
                .uri("/auth/me")
                .header(header::AUTHORIZATION, format!("Bearer {access_token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::OK);
    let body = json_body(response).await;
    assert_eq!(body["user"]["email"], user.email);
    assert_eq!(body["workspace"]["id"], workspace_id.to_string());
}

#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn me_rejects_a_request_with_no_token() {
    let (app, _state) = test_app().await;

    let response = app
        .oneshot(
            Request::builder()
                .uri("/auth/me")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
}

/// A cryptographically valid access token whose `wid` claim names a
/// workspace the user has no membership in must still be rejected, since
/// the JWT alone (checked by the stateless `AuthContext` extractor) can't
/// catch it; only `/auth/me`'s own database check can.
#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn me_rejects_a_token_whose_workspace_does_not_match_any_membership() {
    let (app, state) = test_app().await;
    let (user, _real_workspace_id) = provision_active_user(&state, "me-mismatch").await;
    let unrelated_workspace_id = Uuid::new_v4();

    let access_token = issue_access_token(AccessTokenRequest {
        signing_key: &state.config.auth_jwt_signing_key,
        issuer: &state.config.auth_jwt_issuer,
        audience: &state.config.auth_jwt_audience,
        ttl_seconds: state.config.auth_access_token_ttl_seconds,
        claims: AccessTokenClaims {
            user_id: user.id,
            session_id: Uuid::new_v4(),
            workspace_id: unrelated_workspace_id,
        },
        now: Utc::now(),
    })
    .unwrap();

    let response = app
        .oneshot(
            Request::builder()
                .uri("/auth/me")
                .header(header::AUTHORIZATION, format!("Bearer {access_token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn me_rejects_a_disabled_user_even_with_a_valid_token() {
    let (app, state) = test_app().await;
    let (user, workspace_id) = provision_active_user(&state, "me-disabled").await;
    disable_user(&state, user.id).await;

    let access_token = issue_access_token(AccessTokenRequest {
        signing_key: &state.config.auth_jwt_signing_key,
        issuer: &state.config.auth_jwt_issuer,
        audience: &state.config.auth_jwt_audience,
        ttl_seconds: state.config.auth_access_token_ttl_seconds,
        claims: AccessTokenClaims {
            user_id: user.id,
            session_id: Uuid::new_v4(),
            workspace_id,
        },
        now: Utc::now(),
    })
    .unwrap();

    let response = app
        .oneshot(
            Request::builder()
                .uri("/auth/me")
                .header(header::AUTHORIZATION, format!("Bearer {access_token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
}

// ---------------------------------------------------------------------
// POST /auth/refresh and POST /auth/logout
// ---------------------------------------------------------------------

async fn verify_and_get_cookie(app: &axum::Router, state: &AppState, user_id: Uuid) -> String {
    let token = create_magic_link_token(state, user_id, Duration::minutes(15)).await;
    let response = app
        .clone()
        .oneshot(post_json(
            "/auth/magic-link/verify",
            json!({"token": token}),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    set_cookie_value(&response).expect("verify must set the refresh cookie")
}

#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn refresh_rotates_the_cookie_and_returns_a_new_access_token() {
    let (app, state) = test_app().await;
    let (user, _workspace_id) = provision_active_user(&state, "refresh-ok").await;
    let cookie = verify_and_get_cookie(&app, &state, user.id).await;

    let response = app
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/auth/refresh")
                .header(header::COOKIE, format!("rentierio_refresh={cookie}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::OK);
    let new_cookie = set_cookie_value(&response).expect("refresh must set a new cookie");
    assert_ne!(new_cookie, cookie, "the refresh token must be rotated");
}

/// A refresh cookie issued before the user was disabled must stop
/// working immediately, not remain valid for the rest of its (long)
/// lifetime — the session row alone doesn't reflect a user disabled
/// after the session was created.
#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn refresh_rejects_a_disabled_user_and_revokes_the_session() {
    let (app, state) = test_app().await;
    let (user, _workspace_id) = provision_active_user(&state, "refresh-disabled").await;
    let cookie = verify_and_get_cookie(&app, &state, user.id).await;
    disable_user(&state, user.id).await;

    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/auth/refresh")
                .header(header::COOKIE, format!("rentierio_refresh={cookie}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    let set_cookie = response
        .headers()
        .get(header::SET_COOKIE)
        .unwrap()
        .to_str()
        .unwrap();
    assert!(
        set_cookie.contains("Max-Age=0"),
        "the client must never receive a working rotated cookie for a rejected refresh"
    );

    // The session itself must actually be revoked, not merely rejected
    // this once — a retry with the very same (unrotated) cookie must
    // still fail even if the user were re-enabled in the meantime.
    let (revoked,): (bool,) =
        sqlx::query_as("SELECT revoked_at IS NOT NULL FROM sessions WHERE user_id = $1")
            .bind(user.id)
            .fetch_one(&state.db_pool)
            .await
            .unwrap();
    assert!(
        revoked,
        "a disabled user's session must be revoked on refresh"
    );
}

/// Mirrors the disabled-user case: a session surviving after its
/// workspace membership was removed must not keep minting access tokens
/// either.
#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn refresh_rejects_a_session_whose_membership_was_removed() {
    let (app, state) = test_app().await;
    let (user, workspace_id) = provision_active_user(&state, "refresh-no-membership").await;
    let cookie = verify_and_get_cookie(&app, &state, user.id).await;

    sqlx::query("DELETE FROM workspace_memberships WHERE user_id = $1 AND workspace_id = $2")
        .bind(user.id)
        .bind(workspace_id)
        .execute(&state.db_pool)
        .await
        .unwrap();

    let response = app
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/auth/refresh")
                .header(header::COOKIE, format!("rentierio_refresh={cookie}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);

    let (revoked,): (bool,) =
        sqlx::query_as("SELECT revoked_at IS NOT NULL FROM sessions WHERE user_id = $1")
            .bind(user.id)
            .fetch_one(&state.db_pool)
            .await
            .unwrap();
    assert!(
        revoked,
        "a session whose membership was removed must be revoked on refresh"
    );
}

#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn refresh_rejects_a_missing_cookie_and_clears_it() {
    let (app, _state) = test_app().await;

    let response = app
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/auth/refresh")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    let set_cookie = response
        .headers()
        .get(header::SET_COOKIE)
        .unwrap()
        .to_str()
        .unwrap();
    assert!(set_cookie.contains("Max-Age=0"));
}

async fn post_refresh(app: &axum::Router, cookie: &str) -> axum::response::Response {
    app.clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/auth/refresh")
                .header(header::COOKIE, format!("rentierio_refresh={cookie}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap()
}

/// The immediately-previous cookie is deliberately still accepted for a
/// short grace period (see `crates/db/src/sessions.rs`'s
/// `rotate_or_detect_replay` doc comment) — a browser's refresh cookie is
/// shared across tabs, so this is what makes two tabs racing a refresh at
/// nearly the same time both work instead of logging the user out. A
/// secret from two rotations back is unambiguous replay regardless of
/// timing, which is what this test actually exercises.
#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn refresh_replay_with_a_stale_cookie_is_rejected_and_revokes_the_session() {
    let (app, state) = test_app().await;
    let (user, _workspace_id) = provision_active_user(&state, "refresh-replay").await;
    let original_cookie = verify_and_get_cookie(&app, &state, user.id).await;

    let first = post_refresh(&app, &original_cookie).await;
    assert_eq!(first.status(), StatusCode::OK);
    let second_cookie = set_cookie_value(&first).unwrap();

    // Rotating a second time pushes the original cookie two generations
    // back — now unambiguous replay, not a benign racing-tab scenario.
    let second = post_refresh(&app, &second_cookie).await;
    assert_eq!(second.status(), StatusCode::OK);
    let third_cookie = set_cookie_value(&second).unwrap();

    let replay = post_refresh(&app, &original_cookie).await;
    assert_eq!(replay.status(), StatusCode::UNAUTHORIZED);

    // Proof of revocation: even the most recently, legitimately-rotated
    // cookie no longer works.
    let after_replay = post_refresh(&app, &third_cookie).await;
    assert_eq!(after_replay.status(), StatusCode::UNAUTHORIZED);
}

/// Two tabs sharing one browser session can both present the same
/// refresh cookie (e.g. both restoring on page load) — both requests
/// must succeed, and the session must survive, rather than one of them
/// being treated as suspected replay.
#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn refresh_lets_two_racing_requests_with_the_same_cookie_both_succeed() {
    let (app, state) = test_app().await;
    let (user, _workspace_id) = provision_active_user(&state, "refresh-race").await;
    let cookie = verify_and_get_cookie(&app, &state, user.id).await;

    let first = post_refresh(&app, &cookie).await;
    let second = post_refresh(&app, &cookie).await;

    assert_eq!(first.status(), StatusCode::OK);
    assert_eq!(second.status(), StatusCode::OK);

    let first_cookie = set_cookie_value(&first).unwrap();
    let second_cookie = set_cookie_value(&second).unwrap();
    assert_ne!(
        first_cookie, second_cookie,
        "each racing request must still get its own distinct rotated cookie"
    );

    // Whichever cookie rotated in last must still work; the session must
    // not have been revoked by the race.
    let follow_up = post_refresh(&app, &second_cookie).await;
    assert_eq!(follow_up.status(), StatusCode::OK);
}

#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn logout_revokes_the_session_and_is_idempotent() {
    let (app, state) = test_app().await;
    let (user, _workspace_id) = provision_active_user(&state, "logout-ok").await;
    let cookie = verify_and_get_cookie(&app, &state, user.id).await;

    let logout_request = |cookie: Option<String>| {
        let mut builder = Request::builder().method("POST").uri("/auth/logout");
        if let Some(cookie) = cookie {
            builder = builder.header(header::COOKIE, format!("rentierio_refresh={cookie}"));
        }
        builder.body(Body::empty()).unwrap()
    };

    let first = app
        .clone()
        .oneshot(logout_request(Some(cookie.clone())))
        .await
        .unwrap();
    assert_eq!(first.status(), StatusCode::OK);
    assert!(first
        .headers()
        .get(header::SET_COOKIE)
        .unwrap()
        .to_str()
        .unwrap()
        .contains("Max-Age=0"));

    // Session is now revoked: refresh must fail.
    let refresh_after_logout = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/auth/refresh")
                .header(header::COOKIE, format!("rentierio_refresh={cookie}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(refresh_after_logout.status(), StatusCode::UNAUTHORIZED);

    // Idempotent: logging out again (same cookie, or no cookie) still
    // succeeds.
    let second = app
        .clone()
        .oneshot(logout_request(Some(cookie)))
        .await
        .unwrap();
    assert_eq!(second.status(), StatusCode::OK);
    let third = app.oneshot(logout_request(None)).await.unwrap();
    assert_eq!(third.status(), StatusCode::OK);
}

/// `/auth/*` (unlike `/health`/`/ready`) is rate limited per client — see
/// `rate_limit.rs`. This test's requests carry no `ConnectInfo`, so they
/// all share the one fallback bucket that key extractor uses when it's
/// absent, which is exactly what lets a single test reliably trip the
/// limit without needing distinct source IPs.
#[tokio::test]
#[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
async fn auth_endpoints_are_rate_limited_per_client() {
    let (app, _state) = test_app().await;

    let request = || {
        Request::builder()
            .method("GET")
            .uri("/auth/me")
            .body(Body::empty())
            .unwrap()
    };

    // Every request here is unauthenticated, so absent rate limiting each
    // one would just be a 401 — never a full round trip through the
    // authenticated-user lookup.
    for _ in 0..api::rate_limit::BURST_SIZE {
        let response = app.clone().oneshot(request()).await.unwrap();
        assert_eq!(
            response.status(),
            StatusCode::UNAUTHORIZED,
            "requests within the burst allowance must reach the handler normally"
        );
    }

    let throttled = app.clone().oneshot(request()).await.unwrap();
    assert_eq!(
        throttled.status(),
        StatusCode::TOO_MANY_REQUESTS,
        "exceeding the burst allowance must be rejected before reaching the handler"
    );
}
