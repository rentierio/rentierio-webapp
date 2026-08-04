//! Core domain crate for the tenant management application.
//!
//! This crate will hold framework-free domain types and business rules for
//! properties, apartments, tenants, rental contracts, payments, utility
//! meter readings, annual settlements, and documents. See
//! `.agents/domain-overview.md` for the planned shape of that part of the
//! crate — none of it exists yet.
//!
//! The modules below are the first real content: the authentication and
//! workspace-boundary vocabulary shared between `db` and `api` (email
//! normalization, workspace roles, user status). No I/O, no `sqlx`, no
//! `axum` — that's what keeps this crate framework-free.

pub mod crypto;
pub mod email;
pub mod user;
pub mod workspace;
