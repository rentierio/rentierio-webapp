//! Per-IP rate limiting for `/auth/*`, to blunt automated credential-
//! stuffing/token-guessing traffic. Not a defense against a targeted,
//! distributed attacker — see [`ClientIpKeyExtractor`]'s doc comment for
//! the accepted limitation of this stage of the project.

use std::net::{IpAddr, SocketAddr};

use axum::extract::ConnectInfo;
use axum::http::Request;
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
#[derive(Debug, Clone, Copy)]
pub struct ClientIpKeyExtractor;

impl KeyExtractor for ClientIpKeyExtractor {
    type Key = Option<IpAddr>;

    fn extract<T>(&self, req: &Request<T>) -> Result<Self::Key, GovernorError> {
        Ok(req
            .extensions()
            .get::<ConnectInfo<SocketAddr>>()
            .map(|connect_info| connect_info.0.ip()))
    }
}
