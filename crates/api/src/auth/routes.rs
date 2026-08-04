//! Authentication HTTP handlers:
//!
//! ```text
//! POST /auth/magic-link/request
//! POST /auth/magic-link/verify
//! POST /auth/refresh
//! POST /auth/logout
//! GET  /auth/me
//! ```
//!
//! See the root README's "Authentication" section for the full flow.
//! The short version: the magic-link request endpoint always returns
//! the same generic response regardless of whether the email is known,
//! active, or in cooldown (no account enumeration); verification,
//! refresh, and `/auth/me` each return one generic failure response
//! covering every distinct internal reason (malformed/unknown/expired/
//! used token, replay, missing membership, etc.) — the specific reason
//! is only ever logged internally.

use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::Json;
use axum_extra::extract::cookie::CookieJar;
use chrono::{DateTime, Duration, Utc};
use domain::email::normalize_email;
use domain::user::UserStatus;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::auth::context::AuthContext;
use crate::auth::jwt::{issue_access_token, AccessTokenClaims, AccessTokenRequest};
use crate::auth::{cookies, mailer, tokens};
use crate::error::{ApiError, AppJson};
use crate::state::AppState;

/// Bounded so an unbounded client-supplied header never grows a database
/// row without limit (the column itself is also `VARCHAR(256)`).
const MAX_USER_AGENT_LEN: usize = 256;

fn bounded_user_agent(headers: &HeaderMap) -> Option<String> {
    let value = headers.get(axum::http::header::USER_AGENT)?.to_str().ok()?;
    Some(value.chars().take(MAX_USER_AGENT_LEN).collect())
}

fn is_active(status: &str) -> bool {
    status
        .parse::<UserStatus>()
        .map(UserStatus::is_active)
        .unwrap_or(false)
}

/// Revokes a session whose owning user/membership failed a freshness
/// check during refresh. Best-effort: a failure here only means the
/// session lingers until it naturally expires — it does not change the
/// fact that this refresh attempt is already being rejected.
async fn revoke_session_best_effort(pool: &db::PgPool, session_id: Uuid, now: DateTime<Utc>) {
    if let Err(err) = db::sessions::revoke(pool, session_id, now).await {
        tracing::error!(error = %err, session_id = %session_id, "failed to revoke session after a failed refresh freshness check");
    }
}

#[derive(Debug, Serialize)]
pub struct UserPayload {
    pub id: Uuid,
    pub email: String,
}

#[derive(Debug, Serialize)]
pub struct WorkspacePayload {
    pub id: Uuid,
    pub name: String,
    pub role: String,
}

// ---------------------------------------------------------------------
// POST /auth/magic-link/request
// ---------------------------------------------------------------------

#[derive(Debug, Deserialize)]
pub struct MagicLinkRequestBody {
    email: String,
}

#[derive(Debug, Serialize)]
pub struct MagicLinkRequestResponse {
    message: &'static str,
}

const MAGIC_LINK_REQUEST_MESSAGE: &str =
    "Pokud je tato e-mailová adresa schválená, poslali jsme na ni přihlašovací odkaz.";

/// Always returns `202 Accepted` with the same body, whether the email is
/// unknown, disabled, in cooldown, or an active user who really does get a
/// link — see the module doc comment.
///
/// The actual lookup/token-creation/email-sending work is spawned rather
/// than awaited: a real send involves a database round trip and a
/// synchronous SMTP conversation, while every other outcome (unknown
/// email, disabled user, cooldown) returns almost immediately. Awaiting it
/// inline would make the response latency itself an account-enumeration
/// side channel; spawning it means every request returns in roughly
/// constant time regardless of which internal branch is taken.
pub async fn request_magic_link(
    State(state): State<AppState>,
    AppJson(body): AppJson<MagicLinkRequestBody>,
) -> Result<(StatusCode, Json<MagicLinkRequestResponse>), ApiError> {
    let normalized_email = normalize_email(&body.email).map_err(|_| ApiError::InvalidRequest)?;

    tokio::spawn(async move {
        if let Err(err) = try_send_magic_link(&state, &normalized_email).await {
            // Internal-only: never surfaced to the client, and never includes
            // the token, the link, or the email body (see `crate::auth::mailer`).
            tracing::error!(error = %err, "magic-link request processing failed");
        }
    });

    Ok((
        StatusCode::ACCEPTED,
        Json(MagicLinkRequestResponse {
            message: MAGIC_LINK_REQUEST_MESSAGE,
        }),
    ))
}

#[derive(Debug, thiserror::Error)]
enum MagicLinkRequestError {
    #[error("database error: {0}")]
    Database(#[from] db::Error),
    #[error("failed to send email")]
    Mailer(#[from] mailer::MailerError),
}

/// Does the actual work behind a magic-link request — split out so
/// `request_magic_link` can treat every outcome (unknown email, disabled
/// user, cooldown, a real database error) identically from the client's
/// point of view, while this function's `Result` still lets internal
/// failures be logged with their real cause.
async fn try_send_magic_link(
    state: &AppState,
    normalized_email: &str,
) -> Result<(), MagicLinkRequestError> {
    let Some(user) = db::users::find_by_normalized_email(&state.db_pool, normalized_email).await?
    else {
        return Ok(());
    };

    if !is_active(&user.status) {
        return Ok(());
    }

    let now = Utc::now();
    let generated = tokens::generate_magic_link_token();
    let expires_at = now + Duration::seconds(state.config.auth_magic_link_ttl_seconds as i64);
    let cooldown_cutoff =
        now - Duration::seconds(state.config.auth_magic_link_cooldown_seconds as i64);

    let Some(token_id) = db::magic_links::create_if_not_in_cooldown(
        &state.db_pool,
        user.id,
        &generated.hash,
        expires_at,
        cooldown_cutoff,
    )
    .await?
    else {
        // Cooldown active: silently do not send another email.
        return Ok(());
    };

    let verify_url = format!(
        "{}/auth/verify#token={}",
        state.config.public_app_url.as_str().trim_end_matches('/'),
        generated.value
    );

    if let Err(err) = mailer::send_magic_link_email(&state.config, &user.email, &verify_url).await {
        // A token whose email never arrived must not remain redeemable —
        // invalidate it so a later, successfully-delivered link is the
        // only valid one for this request.
        if let Err(invalidate_err) =
            db::magic_links::invalidate(&state.db_pool, token_id, now).await
        {
            tracing::error!(error = %invalidate_err, "failed to invalidate undeliverable magic-link token");
        }
        return Err(err.into());
    }

    Ok(())
}

// ---------------------------------------------------------------------
// POST /auth/magic-link/verify
// ---------------------------------------------------------------------

#[derive(Debug, Deserialize)]
pub struct MagicLinkVerifyBody {
    token: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VerifyResponse {
    access_token: String,
    user: UserPayload,
    workspace: WorkspacePayload,
}

pub async fn verify_magic_link(
    State(state): State<AppState>,
    headers: HeaderMap,
    AppJson(body): AppJson<MagicLinkVerifyBody>,
) -> Result<(CookieJar, Json<VerifyResponse>), ApiError> {
    let now = Utc::now();
    let token_hash = tokens::hash_token(&body.token);

    let user_id = db::magic_links::mark_used_if_valid(&state.db_pool, &token_hash, now)
        .await
        .map_err(|err| {
            tracing::error!(error = %err, "database error verifying magic-link token");
            ApiError::ServiceUnavailable
        })?
        .ok_or(ApiError::InvalidCredentials)?;

    let user = db::users::find_by_id(&state.db_pool, user_id)
        .await
        .map_err(|err| {
            tracing::error!(error = %err, user_id = %user_id, "database error loading user after magic-link verification");
            ApiError::ServiceUnavailable
        })?
        .ok_or(ApiError::InvalidCredentials)?;

    if !is_active(&user.status) {
        return Err(ApiError::InvalidCredentials);
    }

    let memberships = db::memberships::list_with_workspace_for_user(&state.db_pool, user.id)
        .await
        .map_err(|err| {
            tracing::error!(error = %err, user_id = %user.id, "database error loading memberships");
            ApiError::ServiceUnavailable
        })?;

    let membership = match <[_; 1]>::try_from(memberships) {
        Ok([membership]) => membership,
        Err(memberships) => {
            // Zero or multiple memberships must fail safely and log a
            // configuration-level problem — workspace switching is
            // deferred, so there is no safe way to pick one.
            tracing::error!(
                user_id = %user.id,
                membership_count = memberships.len(),
                "user does not have exactly one workspace membership"
            );
            return Err(ApiError::InvalidCredentials);
        }
    };

    let session_id = Uuid::new_v4();
    let refresh_token = tokens::generate_refresh_token(session_id);
    let session_expires_at =
        now + Duration::days(state.config.auth_refresh_session_ttl_days as i64);

    db::sessions::create(
        &state.db_pool,
        db::sessions::NewSession {
            id: session_id,
            user_id: user.id,
            workspace_id: membership.workspace_id,
            refresh_token_hash: &refresh_token.secret_hash,
            user_agent: bounded_user_agent(&headers).as_deref(),
            now,
            expires_at: session_expires_at,
        },
    )
    .await
    .map_err(|err| {
        tracing::error!(error = %err, user_id = %user.id, "database error creating session");
        ApiError::ServiceUnavailable
    })?;

    let access_token = issue_access_token(AccessTokenRequest {
        signing_key: &state.config.auth_jwt_signing_key,
        issuer: &state.config.auth_jwt_issuer,
        audience: &state.config.auth_jwt_audience,
        ttl_seconds: state.config.auth_access_token_ttl_seconds,
        claims: AccessTokenClaims {
            user_id: user.id,
            session_id,
            workspace_id: membership.workspace_id,
        },
        now,
    })
    .map_err(|_| ApiError::ServiceUnavailable)?;

    let jar = CookieJar::new().add(cookies::set_refresh_cookie(
        &state.config,
        refresh_token.value,
    ));

    Ok((
        jar,
        Json(VerifyResponse {
            access_token,
            user: UserPayload {
                id: user.id,
                email: user.email,
            },
            workspace: WorkspacePayload {
                id: membership.workspace_id,
                name: membership.workspace_name,
                role: membership.role,
            },
        }),
    ))
}

// ---------------------------------------------------------------------
// POST /auth/refresh
// ---------------------------------------------------------------------

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RefreshResponse {
    access_token: String,
}

/// Note on an intentional asymmetry with `logout`: `logout` requires the
/// full token (session id *and* matching secret) before it will revoke a
/// session, specifically so a bare session id — not itself secret, only
/// embedded in the opaque refresh token — can never be enough to force
/// someone else's session closed. This endpoint's replay handling below
/// does not have that same protection: presenting a secret that isn't
/// the current one (or, within a short grace period, the one it just
/// superseded — see `db::sessions::rotate_or_detect_replay`'s doc
/// comment for why that grace period exists) for a real session id
/// revokes it. That's deliberate — treated as suspected replay — and the
/// accepted consequence is that anyone who merely learns a session id
/// (e.g. from a referrer leak) can force that session to log out — a
/// denial-of-service on one session, not an account compromise, and a
/// change to the same invariant `logout` protects would require
/// redesigning what a replay response is supposed to mean.
pub async fn refresh(
    State(state): State<AppState>,
    jar: CookieJar,
) -> (CookieJar, Result<Json<RefreshResponse>, ApiError>) {
    let now = Utc::now();
    let cleared_cookie = || CookieJar::new().add(cookies::clear_refresh_cookie(&state.config));

    let Some(raw_value) = jar
        .get(&state.config.auth_refresh_cookie_name)
        .map(|cookie| cookie.value().to_string())
    else {
        return (cleared_cookie(), Err(ApiError::SessionExpired));
    };

    let Ok(parsed) = tokens::parse_refresh_token(&raw_value) else {
        return (cleared_cookie(), Err(ApiError::SessionExpired));
    };

    let new_refresh_token = tokens::generate_refresh_token(parsed.session_id);

    let outcome = match db::sessions::rotate_or_detect_replay(
        &state.db_pool,
        parsed.session_id,
        &parsed.secret_hash,
        &new_refresh_token.secret_hash,
        now,
    )
    .await
    {
        Ok(outcome) => outcome,
        Err(err) => {
            tracing::error!(error = %err, session_id = %parsed.session_id, "database error rotating refresh session");
            return (cleared_cookie(), Err(ApiError::ServiceUnavailable));
        }
    };

    let session = match outcome {
        db::sessions::RefreshOutcome::Rotated(session) => session,
        db::sessions::RefreshOutcome::ReplayDetected => {
            tracing::warn!(
                session_id = %parsed.session_id,
                "refresh token replay detected; session revoked"
            );
            return (cleared_cookie(), Err(ApiError::SessionExpired));
        }
        db::sessions::RefreshOutcome::NotFound
        | db::sessions::RefreshOutcome::Expired
        | db::sessions::RefreshOutcome::Revoked => {
            return (cleared_cookie(), Err(ApiError::SessionExpired));
        }
    };

    // Re-verify freshness against the database, same as `/auth/me`: the
    // session row alone doesn't reflect a user disabled (or a membership
    // removed) after the session was issued — without this, a disabled
    // user's already-issued refresh cookie could keep minting valid
    // access tokens for the rest of its (long) lifetime.
    let user = match db::users::find_by_id(&state.db_pool, session.user_id).await {
        Ok(Some(user)) => user,
        Ok(None) => {
            return (cleared_cookie(), Err(ApiError::SessionExpired));
        }
        Err(err) => {
            tracing::error!(error = %err, user_id = %session.user_id, "database error loading user during refresh");
            return (cleared_cookie(), Err(ApiError::ServiceUnavailable));
        }
    };

    if !is_active(&user.status) {
        revoke_session_best_effort(&state.db_pool, session.id, now).await;
        return (cleared_cookie(), Err(ApiError::SessionExpired));
    }

    match db::memberships::find_for_user_and_workspace(
        &state.db_pool,
        session.user_id,
        session.workspace_id,
    )
    .await
    {
        Ok(Some(_)) => {}
        Ok(None) => {
            revoke_session_best_effort(&state.db_pool, session.id, now).await;
            return (cleared_cookie(), Err(ApiError::SessionExpired));
        }
        Err(err) => {
            tracing::error!(error = %err, user_id = %session.user_id, "database error loading membership during refresh");
            return (cleared_cookie(), Err(ApiError::ServiceUnavailable));
        }
    }

    let access_token = match issue_access_token(AccessTokenRequest {
        signing_key: &state.config.auth_jwt_signing_key,
        issuer: &state.config.auth_jwt_issuer,
        audience: &state.config.auth_jwt_audience,
        ttl_seconds: state.config.auth_access_token_ttl_seconds,
        claims: AccessTokenClaims {
            user_id: session.user_id,
            session_id: session.id,
            workspace_id: session.workspace_id,
        },
        now,
    }) {
        Ok(token) => token,
        Err(_) => return (cleared_cookie(), Err(ApiError::ServiceUnavailable)),
    };

    let jar = CookieJar::new().add(cookies::set_refresh_cookie(
        &state.config,
        new_refresh_token.value,
    ));
    (jar, Ok(Json(RefreshResponse { access_token })))
}

// ---------------------------------------------------------------------
// POST /auth/logout
// ---------------------------------------------------------------------

/// Always succeeds and always clears the cookie — idempotent whether or
/// not a session was present, already revoked, or malformed.
pub async fn logout(State(state): State<AppState>, jar: CookieJar) -> (CookieJar, StatusCode) {
    let now = Utc::now();

    if let Some(raw_value) = jar.get(&state.config.auth_refresh_cookie_name) {
        if let Ok(parsed) = tokens::parse_refresh_token(raw_value.value()) {
            if let Err(err) = db::sessions::revoke_if_secret_matches(
                &state.db_pool,
                parsed.session_id,
                &parsed.secret_hash,
                now,
            )
            .await
            {
                tracing::error!(error = %err, session_id = %parsed.session_id, "database error revoking session during logout");
            }
        }
    }

    (
        CookieJar::new().add(cookies::clear_refresh_cookie(&state.config)),
        StatusCode::OK,
    )
}

// ---------------------------------------------------------------------
// GET /auth/me
// ---------------------------------------------------------------------

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MeResponse {
    user: UserPayload,
    workspace: WorkspacePayload,
}

/// Unlike the `AuthContext` extractor itself (JWT-only, no database
/// access), this handler re-verifies freshness against the database: the
/// user must still be active, and the membership backing the token's
/// `(user_id, workspace_id)` pair must still exist.
pub async fn me(
    State(state): State<AppState>,
    ctx: AuthContext,
) -> Result<Json<MeResponse>, ApiError> {
    let user = db::users::find_by_id(&state.db_pool, ctx.user_id)
        .await
        .map_err(|err| {
            tracing::error!(error = %err, user_id = %ctx.user_id, "database error loading user for /auth/me");
            ApiError::ServiceUnavailable
        })?
        .ok_or(ApiError::AuthenticationRequired)?;

    if !is_active(&user.status) {
        return Err(ApiError::AuthenticationRequired);
    }

    let membership =
        db::memberships::find_for_user_and_workspace(&state.db_pool, ctx.user_id, ctx.workspace_id)
            .await
            .map_err(|err| {
                tracing::error!(error = %err, user_id = %ctx.user_id, "database error loading membership for /auth/me");
                ApiError::ServiceUnavailable
            })?
            .ok_or(ApiError::AuthenticationRequired)?;

    Ok(Json(MeResponse {
        user: UserPayload {
            id: user.id,
            email: user.email,
        },
        workspace: WorkspacePayload {
            id: membership.workspace_id,
            name: membership.workspace_name,
            role: membership.role,
        },
    }))
}
