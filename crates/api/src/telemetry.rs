//! Structured logging setup.
//!
//! Filtering is controlled entirely through `RUST_LOG` (see
//! [`crate::config::Config::rust_log`]); this module never hardcodes
//! environment-specific log levels — that decision lives in configuration,
//! not here.

use tracing_subscriber::EnvFilter;

/// Initialize the global `tracing` subscriber.
///
/// Falls back to `info` if `rust_log` fails to parse as a filter directive,
/// rather than panicking on a typo in a log-level string.
pub fn init(rust_log: &str) {
    let filter = EnvFilter::try_new(rust_log).unwrap_or_else(|_| EnvFilter::new("info"));

    tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_target(true)
        .init();
}
