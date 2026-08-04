//! Process entrypoint: configuration, tracing, the PostgreSQL pool, the
//! router, and graceful shutdown.
//!
//! Business routes for properties, apartments, tenants, contracts,
//! payments, meter readings, and settlements will be added as the domain
//! model is built out.

use std::sync::Arc;

use api::config::Config;
use api::state::AppState;
use api::{build_router, telemetry};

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

    let db_pool = db::connect_lazy(&config.database_url).inspect_err(|err| {
        tracing::error!(error = %err, "invalid database configuration");
    })?;

    let bind_addr = config.bind_addr();
    let state = AppState {
        config: Arc::new(config),
        db_pool,
    };

    let app = build_router(state.clone());

    let listener = tokio::net::TcpListener::bind(&bind_addr).await?;
    tracing::info!(address = %bind_addr, "listening");

    axum::serve(listener, app)
        .with_graceful_shutdown(shutdown_signal())
        .await?;

    tracing::info!("shutdown signal received, closing database pool");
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
