//! One-off contract adjustments API (Phase 2, PR 2.5) — a manual debit or
//! credit against a contract's expected totals, outside the
//! recurring-charge/obligation machinery (see `domain::adjustment`'s module
//! doc comment). Append-only history once *effective*; a not-yet-effective
//! adjustment can still be edited or removed via `PATCH`/`DELETE` — see
//! `routes`'s own doc comment.
//!
//! Every handler in [`routes`] takes the authenticated
//! [`crate::auth::context::AuthContext`] and threads its `workspace_id`
//! into every `db::adjustments` call, and first resolves the parent
//! contract through a workspace-scoped lookup — see
//! `.agents/architecture.md`'s workspace-isolation rule. A contract
//! belonging to a different workspace is always reported as
//! [`crate::error::ApiError::ContractNotFound`], never a distinguishable
//! "forbidden" response.

pub mod routes;
