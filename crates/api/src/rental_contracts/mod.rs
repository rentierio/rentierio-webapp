//! Rental contracts: linking a [`crate::people`] to a unit through a
//! contract, never directly.
//!
//! Every handler in [`routes`] takes the authenticated
//! [`crate::auth::context::AuthContext`] and threads its `workspace_id`
//! into every `db::rental_contracts` call — see
//! `.agents/architecture.md`'s workspace-isolation rule. A contract
//! belonging to a different workspace is always reported as
//! [`crate::error::ApiError::ContractNotFound`], never a distinguishable
//! "forbidden" response.

pub mod routes;
