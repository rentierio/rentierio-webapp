//! Passwordless magic-link authentication.
//!
//! See the root README's "Authentication" section and
//! `.agents/architecture.md` for the full security model.

pub mod context;
pub mod cookies;
pub mod jwt;
pub mod mailer;
pub mod routes;
pub mod tokens;
