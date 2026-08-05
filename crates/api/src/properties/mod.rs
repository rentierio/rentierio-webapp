//! Properties and rentable units: the first tenant-management business
//! feature.
//!
//! Every handler in [`routes`] takes the authenticated [`crate::auth::context::AuthContext`]
//! and threads its `workspace_id` into every `db::properties`/`db::units`
//! call — see `.agents/architecture.md`'s workspace-isolation rule. A
//! property or unit belonging to a different workspace is always reported
//! as [`crate::error::ApiError::PropertyNotFound`]/[`crate::error::ApiError::UnitNotFound`],
//! never a distinguishable "forbidden" response.

pub mod routes;
