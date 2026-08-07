//! Monthly obligations: materialized, billable rows derived from a
//! contract's recurring charges for one calendar month (see
//! `.agents/roadmap.md`'s PR 2.4, and `domain::monthly_obligation`'s module
//! doc comment for the calculation rules). The obligation timeline UI
//! (PR 2.5) is this API's only consumer so far; payment allocation and
//! settlements are still later, focused PRs.
//!
//! Every handler in [`routes`] takes the authenticated
//! [`crate::auth::context::AuthContext`] and threads its `workspace_id`
//! into every `db::monthly_obligations` call, and first resolves the
//! parent contract through a workspace-scoped lookup — see
//! `.agents/architecture.md`'s workspace-isolation rule. A contract
//! belonging to a different workspace is always reported as
//! [`crate::error::ApiError::ContractNotFound`], never a distinguishable
//! "forbidden" response.

pub mod routes;
