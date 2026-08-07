//! Security-deposit ledger API.
//!
//! Every handler scopes contract and transaction access to the authenticated
//! workspace. A cross-workspace contract is indistinguishable from a missing one.

pub mod routes;
