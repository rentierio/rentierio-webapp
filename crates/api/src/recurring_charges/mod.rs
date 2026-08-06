//! Recurring charges: versioned, effective-dated terms linked to a rental
//! contract (see `.agents/roadmap.md`'s PR 2.2, and
//! `domain::recurring_charge`'s module doc comment for the "never
//! overwrite, always version" rule this API enforces).
//!
//! Every handler in [`routes`] takes the authenticated
//! [`crate::auth::context::AuthContext`] and threads its `workspace_id`
//! into every `db::recurring_charges` call, and first resolves the parent
//! contract through a workspace-scoped lookup — see
//! `.agents/architecture.md`'s workspace-isolation rule. A contract or
//! charge belonging to a different workspace (or, for a charge, a
//! different contract) is always reported as
//! [`crate::error::ApiError::ContractNotFound`]/
//! [`crate::error::ApiError::RecurringChargeNotFound`], never a
//! distinguishable "forbidden" response.

pub mod routes;
