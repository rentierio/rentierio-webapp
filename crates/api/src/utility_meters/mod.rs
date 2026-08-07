//! Utility meter registry (Phase 5, PR 5.1): the backend for a physical
//! meter registered against a property (a "main meter") or one of that
//! property's units (a "sub-meter") — never a tenant.
//!
//! Every handler in [`routes`] takes [`crate::auth::context::AuthContext`]
//! and threads its `workspace_id` into every `db::utility_meters` call —
//! see `.agents/architecture.md`'s workspace-isolation rule. A meter, unit,
//! or property belonging to a different workspace is always reported as
//! [`crate::error::ApiError::UtilityMeterNotFound`]/
//! [`crate::error::ApiError::PropertyNotFound`]/
//! [`crate::error::ApiError::UnitNotFound`], never a distinguishable
//! "forbidden" response.

pub mod routes;
