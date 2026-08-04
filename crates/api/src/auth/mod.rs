//! Passwordless magic-link authentication.
//!
//! See CLAUDE.md for the full security model. Submodules are added
//! incrementally as the vertical slice is built out.

pub mod context;
pub mod cookies;
pub mod jwt;
pub mod mailer;
pub mod routes;
pub mod tokens;
