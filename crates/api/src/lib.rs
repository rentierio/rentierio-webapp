//! HTTP entrypoint library for the tenant management application.
//!
//! Router construction lives here, separate from `main.rs`'s process
//! startup sequence, so it can be exercised directly in tests without
//! binding a real TCP listener.

pub mod account_summary;
pub mod adjustments;
pub mod auth;
pub mod bank_statement_imports;
pub mod config;
pub mod deposits;
pub mod error;
pub mod monthly_obligations;
pub mod payment_schedule;
pub mod payments;
pub mod people;
pub mod properties;
pub mod rate_limit;
pub mod recurring_charges;
pub mod rental_contracts;
pub mod routes;
pub mod scheduler;
pub mod secret;
pub mod state;
pub mod telemetry;
pub mod utility_meters;

use std::sync::Arc;

use axum::http::HeaderName;
use axum::routing::{get, patch, post};
use axum::Router;
use tower_governor::GovernorLayer;
use tower_http::request_id::{MakeRequestUuid, PropagateRequestIdLayer, SetRequestIdLayer};
use tower_http::trace::{DefaultOnFailure, DefaultOnResponse, TraceLayer};
use tracing::Level;

use account_summary::routes as account_summary_routes;
use adjustments::routes as adjustments_routes;
use auth::routes as auth_routes;
use bank_statement_imports::routes as bank_statement_imports_routes;
use deposits::routes as deposit_routes;
use monthly_obligations::routes as monthly_obligations_routes;
use payment_schedule::routes as payment_schedule_routes;
use payments::routes as payments_routes;
use people::routes as people_routes;
use properties::routes as properties_routes;
use rate_limit::AuthGovernorConfig;
use recurring_charges::routes as recurring_charges_routes;
use rental_contracts::routes as rental_contracts_routes;
use state::AppState;
use utility_meters::routes as utility_meters_routes;

const REQUEST_ID_HEADER: &str = "x-request-id";

/// Build the application router: routes, state, and cross-cutting HTTP
/// middleware (request ID generation/propagation, request tracing).
///
/// `auth_governor_config` is accepted rather than built internally so a
/// caller that also wants to run the rate limiter's periodic cleanup task
/// (see `rate_limit::auth_governor_config`'s doc comment) can share the
/// exact same instance with it — `main.rs` does; tests that don't care
/// about cleanup just build a fresh one per call.
pub fn build_router(state: AppState, auth_governor_config: Arc<AuthGovernorConfig>) -> Router {
    let request_id_header = HeaderName::from_static(REQUEST_ID_HEADER);

    // Rate limiting is scoped to /auth/* specifically (not /health or
    // /ready, which orchestrators poll frequently and aren't
    // credential-stuffing/token-guessing targets).
    let auth_router = Router::new()
        .route(
            "/auth/magic-link/request",
            post(auth_routes::request_magic_link),
        )
        .route(
            "/auth/magic-link/verify",
            post(auth_routes::verify_magic_link),
        )
        .route("/auth/refresh", post(auth_routes::refresh))
        .route("/auth/logout", post(auth_routes::logout))
        .route("/auth/me", get(auth_routes::me))
        .layer(GovernorLayer {
            config: auth_governor_config,
        });

    // Workspace-scoped business routes. Every handler takes `AuthContext`
    // and constrains its `db` calls to `ctx.workspace_id` — see
    // `properties`'s module doc comment. Not behind the auth rate limiter:
    // that's scoped to credential/token-guessing surfaces specifically.
    let properties_router = Router::new()
        .route(
            "/properties",
            get(properties_routes::list_properties).post(properties_routes::create_property),
        )
        .route(
            "/properties/:property_id",
            get(properties_routes::get_property).patch(properties_routes::update_property),
        )
        .route(
            "/properties/:property_id/archive",
            post(properties_routes::archive_property),
        )
        .route(
            "/properties/:property_id/units",
            get(properties_routes::list_units).post(properties_routes::create_unit),
        )
        .route(
            "/units/:unit_id",
            get(properties_routes::get_unit).patch(properties_routes::update_unit),
        )
        .route(
            "/units/:unit_id/archive",
            post(properties_routes::archive_unit),
        )
        .route(
            "/units/:unit_id/rental-contracts",
            get(rental_contracts_routes::list_contracts_for_unit),
        );

    // People and rental contracts (Phase 1b) — see `people`'s and
    // `rental_contracts`'s module doc comments for the same
    // workspace-isolation guarantee as `properties_router` above.
    let people_router = Router::new()
        .route(
            "/people",
            get(people_routes::list_people).post(people_routes::create_person),
        )
        .route(
            "/people/:person_id",
            get(people_routes::get_person).patch(people_routes::update_person),
        )
        .route(
            "/people/:person_id/archive",
            post(people_routes::archive_person),
        );

    let rental_contracts_router = Router::new()
        .route(
            "/rental-contracts",
            get(rental_contracts_routes::list_contracts)
                .post(rental_contracts_routes::create_contract),
        )
        .route(
            "/rental-contracts/:contract_id",
            get(rental_contracts_routes::get_contract),
        )
        .route(
            "/rental-contracts/:contract_id/cancel",
            post(rental_contracts_routes::cancel_contract),
        )
        .route(
            "/rental-contracts/:contract_id/terminate",
            post(rental_contracts_routes::terminate_contract),
        )
        .route(
            "/rental-contracts/:contract_id/pending-ends-on-change",
            post(rental_contracts_routes::propose_ends_on_change)
                .delete(rental_contracts_routes::cancel_pending_ends_on_change),
        )
        .route(
            "/rental-contracts/:contract_id/pending-payment-due-day-change",
            post(rental_contracts_routes::propose_payment_due_day_change)
                .delete(rental_contracts_routes::cancel_pending_payment_due_day_change),
        )
        .route(
            "/rental-contracts/:contract_id/pending-monthly-rent-amount-change",
            post(rental_contracts_routes::propose_monthly_rent_amount_change)
                .delete(rental_contracts_routes::cancel_pending_monthly_rent_amount_change),
        )
        .route(
            "/rental-contracts/:contract_id/deposit-transactions",
            get(deposit_routes::get_ledger).post(deposit_routes::create_transaction),
        )
        .route(
            "/rental-contracts/:contract_id/deposit-close",
            post(deposit_routes::close_deposit),
        );

    // Recurring charges (Phase 2, PR 2.2) — always nested under their
    // parent contract; see `recurring_charges`'s module doc comment.
    let recurring_charges_router = Router::new()
        .route(
            "/rental-contracts/:contract_id/recurring-charges",
            get(recurring_charges_routes::list_recurring_charges)
                .post(recurring_charges_routes::create_recurring_charge),
        )
        .route(
            "/rental-contracts/:contract_id/recurring-charges/:charge_id/supersede",
            post(recurring_charges_routes::supersede_recurring_charge),
        )
        .route(
            "/rental-contracts/:contract_id/recurring-charges/:charge_id/end",
            post(recurring_charges_routes::end_recurring_charge),
        )
        .route(
            "/rental-contracts/:contract_id/recurring-charges/:charge_id",
            patch(recurring_charges_routes::edit_planned_recurring_charge)
                .delete(recurring_charges_routes::delete_planned_recurring_charge),
        );

    // Monthly obligations (Phase 2, PR 2.4) — calculation-only, on-demand
    // generation; see `monthly_obligations`'s module doc comment.
    let monthly_obligations_router = Router::new()
        .route(
            "/rental-contracts/:contract_id/obligations",
            get(monthly_obligations_routes::list_monthly_obligations),
        )
        .route(
            "/rental-contracts/:contract_id/obligations/generate",
            post(monthly_obligations_routes::generate_monthly_obligations),
        );

    // One-off contract adjustments (Phase 2, PR 2.5) — always nested under
    // their parent contract; see `adjustments`'s module doc comment.
    let adjustments_router = Router::new()
        .route(
            "/rental-contracts/:contract_id/adjustments",
            get(adjustments_routes::list_adjustments).post(adjustments_routes::create_adjustment),
        )
        .route(
            "/rental-contracts/:contract_id/adjustments/:adjustment_id",
            patch(adjustments_routes::edit_planned_adjustment)
                .delete(adjustments_routes::delete_planned_adjustment),
        );

    // Manual payment records (Phase 3, PR 3.1) — always nested under
    // their parent contract; see `payments`'s module doc comment. The
    // reallocate/reallocations/allocation-periods routes are Phase 3,
    // PR 3.4's manual-correction layer on top of PR 3.3's automatic
    // allocation.
    let payments_router = Router::new()
        .route(
            "/rental-contracts/:contract_id/payments",
            get(payments_routes::list_payments).post(payments_routes::create_payment),
        )
        .route(
            "/rental-contracts/:contract_id/payments/:payment_id/reverse",
            post(payments_routes::reverse_payment),
        )
        .route(
            "/rental-contracts/:contract_id/payments/:payment_id/reallocate",
            post(payments_routes::reallocate_payment),
        )
        .route(
            "/rental-contracts/:contract_id/payments/:payment_id/reallocations",
            get(payments_routes::list_payment_reallocations),
        )
        .route(
            "/rental-contracts/:contract_id/payment-allocation-periods",
            get(payments_routes::list_allocation_periods),
        );

    // Payment schedule (Phase 3, PR 3.3/3.5 pulled forward) — the
    // workspace-wide listing is top-level (backs the "Platby" sidebar
    // page), the confirm action is nested under its contract; see
    // `payment_schedule`'s module doc comment.
    let payment_schedule_router = Router::new()
        .route(
            "/payment-schedule",
            get(payment_schedule_routes::list_payment_schedule),
        )
        .route(
            "/rental-contracts/:contract_id/payment-schedule/:period_start/confirm",
            post(payment_schedule_routes::confirm_scheduled_payment),
        );

    // Contract-level arrears/account summary (Phase 3, PR 3.5) — a
    // read-only report over data every prior Phase 3 slice already
    // writes; see `account_summary`'s module doc comment.
    let account_summary_router = Router::new().route(
        "/rental-contracts/:contract_id/account-summary",
        get(account_summary_routes::get_account_summary),
    );

    // Bank statement import staging (Phase 3, PR 3.6) — workspace-scoped,
    // not contract-nested; see `bank_statement_imports`'s module doc
    // comment. Never mutates `payments`/`payment_allocations` — matching a
    // staged candidate to a contract is PR 3.7's job.
    let bank_statement_imports_router = Router::new()
        .route(
            "/bank-statement-imports",
            get(bank_statement_imports_routes::list_bank_statement_imports)
                .post(bank_statement_imports_routes::create_bank_statement_import),
        )
        .route(
            "/bank-statement-imports/:import_id/candidates",
            get(bank_statement_imports_routes::list_staged_payment_candidates),
        );

    // Utility meter registry (Phase 5, PR 5.1) — a meter belongs to a
    // property (main meter) or one of its units (sub-meter); see
    // `utility_meters`'s module doc comment.
    let utility_meters_router = Router::new()
        .route(
            "/properties/:property_id/meters",
            get(utility_meters_routes::list_meters_for_property)
                .post(utility_meters_routes::create_meter_for_property),
        )
        .route(
            "/units/:unit_id/meters",
            get(utility_meters_routes::list_meters_for_unit)
                .post(utility_meters_routes::create_meter_for_unit),
        )
        .route(
            "/meters/:meter_id",
            get(utility_meters_routes::get_meter).patch(utility_meters_routes::update_meter),
        )
        .route(
            "/meters/:meter_id/archive",
            post(utility_meters_routes::archive_meter),
        );

    Router::new()
        .route("/health", get(routes::health))
        .route("/ready", get(routes::ready))
        .merge(auth_router)
        .merge(properties_router)
        .merge(people_router)
        .merge(rental_contracts_router)
        .merge(recurring_charges_router)
        .merge(monthly_obligations_router)
        .merge(adjustments_router)
        .merge(payments_router)
        .merge(payment_schedule_router)
        .merge(account_summary_router)
        .merge(bank_statement_imports_router)
        .merge(utility_meters_router)
        .fallback(routes::not_found)
        .with_state(state)
        // Layers are applied outermost-last: `SetRequestIdLayer` must see
        // the request first (so the ID exists before the trace span is
        // created), and `PropagateRequestIdLayer` copies that ID onto the
        // outgoing response.
        .layer(PropagateRequestIdLayer::new(request_id_header.clone()))
        .layer(
            TraceLayer::new_for_http()
                .make_span_with(move |request: &axum::http::Request<_>| {
                    let request_id = request
                        .headers()
                        .get(REQUEST_ID_HEADER)
                        .and_then(|value| value.to_str().ok())
                        .unwrap_or("unknown")
                        .to_string();
                    tracing::info_span!(
                        "http_request",
                        method = %request.method(),
                        path = %request.uri().path(),
                        request_id = %request_id,
                    )
                })
                .on_response(DefaultOnResponse::new().level(Level::INFO))
                // `WARN`, not the default `ERROR`: a 503 from `/ready` is an
                // expected, recoverable condition that orchestrators poll
                // for repeatedly, not an unexpected failure worth paging on.
                .on_failure(DefaultOnFailure::new().level(Level::WARN)),
        )
        .layer(SetRequestIdLayer::new(request_id_header, MakeRequestUuid))
}
