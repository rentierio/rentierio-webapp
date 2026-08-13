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
//! [`recurring_charge`] is the third (Phase 2, PR 2.1): versioned,
//! effective-dated charge terms (rent and utility/service categories)
//! linked to a rental contract — see that module's doc comment for how it
//! relates to a contract's own stored rent field.
//! [`utility_meter`] (Phase 5, PR 5.1) is a physical meter attached to a
//! property or one of its units — never to a tenant, same as [`unit`](mod@unit).
//! [`payment`] (Phase 3, PR 3.1) is a manual record of money received
//! against a rental contract, outside the recurring-charge/monthly-
//! obligation/adjustment machinery entirely. [`payment_schedule`] derives
//! whether a calendar month's aggregate expected total (computed by
//! [`monthly_obligation`]) has been confirmed paid, mirroring
//! [`rental_contract::derive_temporal_state`]'s "derive on every read,
//! never store" shape.
//! The [`crypto`], [`email`], [`user`], and [`workspace`] modules hold the
//! authentication and workspace-boundary vocabulary shared between `db` and
//! `api`. No I/O, no `sqlx`, no `axum` anywhere in this crate — that's what
//! keeps it framework-free.

pub mod account_summary;
pub mod adjustment;
pub mod bank_statement_import;
pub mod crypto;
pub mod deposit;
pub mod email;
pub mod monthly_obligation;
pub mod payment;
pub mod payment_allocation;
pub mod payment_schedule;
pub mod person;
pub mod property;
pub mod recurring_charge;
pub mod rental_contract;
pub mod unit;
pub mod user;
pub mod utility_meter;
pub mod validation;
pub mod workspace;
