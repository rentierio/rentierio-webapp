//! Core domain crate for the tenant management application.
//!
//! This crate holds framework-free domain types and business rules. It will
//! grow to cover tenants, rental contracts, payments, utility meter
//! readings, annual settlements, and documents. See
//! `.agents/domain-overview.md` for the planned shape of that part of the
//! crate — none of it exists yet.
//!
//! [`property`] and [`unit`] are the first business-domain content:
//! properties and the rentable units located at them. A unit never
//! references a tenant directly — see [`unit`]'s module docs. The
//! [`crypto`], [`email`], [`user`], and [`workspace`] modules hold the
//! authentication and workspace-boundary vocabulary shared between `db` and
//! `api`. No I/O, no `sqlx`, no `axum` anywhere in this crate — that's what
//! keeps it framework-free.

pub mod crypto;
pub mod email;
pub mod property;
pub mod unit;
pub mod user;
pub mod validation;
pub mod workspace;
