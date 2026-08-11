//! Process entrypoint: configuration, tracing, the PostgreSQL pool, the
//! router, and graceful shutdown.
//!
//! Business routes for properties, apartments, tenants, contracts,
//! payments, meter readings, and settlements will be added as the domain
//! model is built out.

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use api::config::Config;
use api::state::AppState;
use api::{build_router, rate_limit, scheduler, telemetry};

/// Upper bound on how long graceful shutdown waits for in-flight requests
/// to finish after a shutdown signal, before forcing the process to exit
/// anyway. Without this, one wedged request would hang shutdown forever.
const SHUTDOWN_GRACE_PERIOD: Duration = Duration::from_secs(30);

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let config = match Config::load() {
        Ok(config) => config,
        Err(err) => {
            // Tracing isn't initialized yet at this point, and never will
            // be if configuration is invalid — this is the only place the
            // API talks to stderr directly. `err`'s `Display` never
            // includes a variable's value, only its name.
            eprintln!("configuration error: {err}");
            std::process::exit(1);
        }
    };

    telemetry::init(&config.rust_log);
    tracing::info!(app_env = %config.app_env, "starting up");

    let db_pool = match db::connect_lazy(&config.database_url) {
        Ok(pool) => pool,
        Err(err) => {
            tracing::error!(error = %err, "invalid database configuration");
            std::process::exit(1);
        }
    };

    let bind_addr = config.bind_addr();
    let state = AppState {
        config: Arc::new(config),
        db_pool,
    };

    // Keeps every current contract's payment schedule generated for this
    // month and next month without anyone needing to open a page first —
    // see `scheduler`'s module doc comment.
    scheduler::spawn_daily_sweep(state.clone());

    let auth_governor_config = rate_limit::auth_governor_config();

    // Without this, every distinct client IP that has ever hit /auth/*
    // stays in the rate limiter's state for the life of the process. This
    // must share the exact same config instance passed to `build_router`
    // below — a separately-built config would clean up state nothing
    // actually uses.
    let cleanup_limiter = auth_governor_config.limiter().clone();
    tokio::spawn(async move {
        let mut interval = tokio::time::interval(rate_limit::CLEANUP_INTERVAL);
        loop {
            interval.tick().await;
            cleanup_limiter.retain_recent();
        }
    });

    // `with_connect_info` makes the real peer address available as
    // `ConnectInfo<SocketAddr>` on every request, which `/auth/*`'s
    // per-IP rate limiting (see `rate_limit.rs`) relies on to key by
    // client rather than lumping all traffic into one shared bucket.
    let app = build_router(state.clone(), auth_governor_config)
        .into_make_service_with_connect_info::<SocketAddr>();

    let listener = tokio::net::TcpListener::bind(bind_addr).await?;
    tracing::info!(address = %bind_addr, "listening");

    let (shutdown_tx, shutdown_rx) = tokio::sync::oneshot::channel::<()>();
    let server = tokio::spawn(async move {
        axum::serve(listener, app)
            .with_graceful_shutdown(async {
                let _ = shutdown_rx.await;
            })
            .await
    });

    shutdown_signal().await;
    tracing::info!("shutdown signal received, draining in-flight requests");
    let _ = shutdown_tx.send(());

    match tokio::time::timeout(SHUTDOWN_GRACE_PERIOD, server).await {
        Ok(join_result) => join_result??,
        Err(_) => {
            tracing::warn!(
                grace_period_secs = SHUTDOWN_GRACE_PERIOD.as_secs(),
                "graceful shutdown deadline exceeded, forcing exit"
            );
            std::process::exit(1);
        }
    }

    tracing::info!("server drained, closing database pool");
    state.db_pool.close().await;
    tracing::info!("shutdown complete");

    Ok(())
}

/// Resolves once either SIGINT or (on Unix) SIGTERM is received, letting
/// `axum::serve` finish in-flight requests before the process exits.
async fn shutdown_signal() {
    let ctrl_c = async {
        tokio::signal::ctrl_c()
            .await
            .expect("failed to install SIGINT handler");
    };

    #[cfg(unix)]
    let terminate = async {
        tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
            .expect("failed to install SIGTERM handler")
            .recv()
            .await;
    };

    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        _ = ctrl_c => tracing::info!("received SIGINT"),
        _ = terminate => tracing::info!("received SIGTERM"),
    }
}
