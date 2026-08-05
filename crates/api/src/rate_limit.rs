//! Per-IP rate limiting for `/auth/*`, to blunt automated credential-
//! stuffing/token-guessing traffic. Not a defense against a targeted,
//! distributed attacker — see [`ClientIpKeyExtractor`]'s doc comment for
//! the accepted limitation of this stage of the project.

use std::net::{IpAddr, SocketAddr};
use std::sync::{Arc, Once};

use axum::extract::ConnectInfo;
use axum::http::Request;
use governor::middleware::NoOpMiddleware;
use tower_governor::governor::{GovernorConfig, GovernorConfigBuilder};
use tower_governor::key_extractor::KeyExtractor;
use tower_governor::GovernorError;

/// Allows a burst of this many requests before throttling kicks in, then
/// replenishes one at a time — generous enough that a legitimate user
/// retrying a typo'd magic-link token or refreshing a few tabs at once
/// never notices it, but low enough to meaningfully slow down a script
/// hammering `/auth/*`.
pub const BURST_SIZE: u32 = 30;

/// How often one element of the burst quota above is replenished.
pub const REPLENISH_PERIOD: std::time::Duration = std::time::Duration::from_millis(200);

/// How often `main.rs`'s background task purges stale per-IP entries from
/// the rate limiter's state. Without this, every distinct client IP that
/// has ever made a request occupies memory for the life of the process —
/// tower_governor's own documentation recommends exactly this pattern.
pub const CLEANUP_INTERVAL: std::time::Duration = std::time::Duration::from_secs(60);

/// The concrete rate-limit configuration type used for every `/auth/*`
/// route. Named so `main.rs` can hold onto the same instance passed to
/// [`build_router`](crate::build_router) in order to run its periodic
/// cleanup task against it — see [`auth_governor_config`].
pub type AuthGovernorConfig = GovernorConfig<ClientIpKeyExtractor, NoOpMiddleware>;

/// Builds the shared rate-limit configuration applied to every `/auth/*`
/// route. Callers that also want the periodic cleanup task to reclaim
/// this config's per-IP state (`main.rs`) must build exactly one instance
/// and share it with both `build_router` and that task — a second,
/// separately-constructed instance would have its own, never-cleaned
/// state.
pub fn auth_governor_config() -> Arc<AuthGovernorConfig> {
    Arc::new(
        GovernorConfigBuilder::default()
            .period(REPLENISH_PERIOD)
            .burst_size(BURST_SIZE)
            .key_extractor(ClientIpKeyExtractor)
            .finish()
            .expect("rate limit config: period and burst size are both non-zero constants"),
    )
}

/// Keys the rate limiter by the request's peer IP address (the actual TCP
/// connection, from [`ConnectInfo`]) — never by a client-supplied header
/// like `X-Forwarded-For`, which a direct client could set to an arbitrary
/// value to split its own traffic across many buckets and evade the limit
/// entirely.
///
/// This repository has no reverse-proxy/deployment configuration yet (see
/// `CLAUDE.md`'s project boundaries) — once one exists in front of this
/// service, every request's peer IP will be the proxy's, collapsing all of
/// its traffic into one shared bucket. At that point this extractor needs
/// to be revisited to trust that proxy's forwarded-IP header specifically
/// (and only that proxy's), which isn't a decision this repository alone
/// can make safely today.
///
/// [`ConnectInfo`] is only present when the app is actually served over a
/// real TCP connection (`main.rs` wires this up via
/// `into_make_service_with_connect_info`); it's absent for in-process
/// tests built with `tower::ServiceExt::oneshot`. Rather than erroring in
/// that case (which would make every existing test exercise rate-limiting
/// infrastructure it isn't testing), extraction always succeeds and simply
/// buckets those requests together under one shared `None` key.
///
/// If `ConnectInfo` were ever missing in a *real* deployment (e.g. a
/// future regression back to plain `into_make_service()`), every
/// production request would silently collapse into that same shared
/// bucket — meaning one abusive client could exhaust the whole
/// application's `/auth/*` quota for every other user at once. That
/// failure mode logs a single warning (see `extract` below) rather than
/// failing loudly, since this key extractor has no way to distinguish
/// "briefly still starting up" from "misconfigured forever" — but a
/// warning that never fires is itself a signal this is working correctly.
#[derive(Debug, Clone, Copy)]
pub struct ClientIpKeyExtractor;

static WARNED_MISSING_CONNECT_INFO: Once = Once::new();

impl KeyExtractor for ClientIpKeyExtractor {
    type Key = Option<IpAddr>;

    fn extract<T>(&self, req: &Request<T>) -> Result<Self::Key, GovernorError> {
        let peer_ip = req
            .extensions()
            .get::<ConnectInfo<SocketAddr>>()
            .map(|connect_info| connect_info.0.ip());

        if peer_ip.is_none() {
            WARNED_MISSING_CONNECT_INFO.call_once(|| {
                tracing::warn!(
                    "rate limiter: request has no ConnectInfo<SocketAddr> extension, falling \
                     back to one shared bucket for all such requests — expected in tests, but \
                     if seen in a real deployment it means every client's /auth/* traffic is \
                     being rate-limited together instead of per-client"
                );
            });
        }

        Ok(peer_ip)
    }
}
