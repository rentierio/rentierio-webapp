//! People: standalone workspace contacts. A person becomes a tenant only
//! by appearing as a party on a rental contract (see
//! `crate::rental_contracts`) — never through a direct reference. See
//! CLAUDE.md's "Core domain principle".
//!
//! Every handler in [`routes`] takes the authenticated
//! [`crate::auth::context::AuthContext`] and threads its `workspace_id`
//! into every `db::people` call — see `.agents/architecture.md`'s
//! workspace-isolation rule. A person belonging to a different workspace
//! is always reported as [`crate::error::ApiError::PersonNotFound`], never
//! a distinguishable "forbidden" response.

pub mod routes;
