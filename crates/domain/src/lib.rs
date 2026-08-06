//! Core domain crate for the tenant management application.
//!
//! This crate holds framework-free domain types and business rules. It will
//! grow to cover tenants, rental contracts, payments, utility meter
//! readings, annual settlements, and documents. See
//! `.agents/domain-overview.md` for the planned shape of that part of the
//! crate — none of it exists yet.
//!
//! [`property`] and [`unit`](mod@unit) are the first business-domain content:
//! properties and the rentable units located at them. [`person`] and
//! [`rental_contract`] are the second (Phase 1b): standalone people and the
//! rental contracts that link them to units. A unit never references a
//! tenant directly — see [`unit`](mod@unit)'s and [`rental_contract`]'s module docs.
//! The [`crypto`], [`email`], [`user`], and [`workspace`] modules hold the
//! authentication and workspace-boundary vocabulary shared between `db` and
//! `api`. No I/O, no `sqlx`, no `axum` anywhere in this crate — that's what
//! keeps it framework-free.

pub mod crypto;
pub mod email;
pub mod person;
pub mod property;
pub mod rental_contract;
pub mod unit;
pub mod user;
pub mod validation;
pub mod workspace;
