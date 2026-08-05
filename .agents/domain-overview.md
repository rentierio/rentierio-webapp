# Domain Overview

This describes the business domain as currently understood. `Property`
and `Unit` (Phase 1a, see `.agents/roadmap.md`) are implemented in
`crates/domain/src/property.rs` and `unit.rs`; everything else below is
still just the shared vocabulary to design toward and the first thing to
translate into `domain` crate types when its phase starts. Treat the
unimplemented parts as a starting point to refine, not a locked spec.

## Core entities

- **Property** — a building or plot the landlord owns. Has an address
  and may contain one or more rentable units. *Implemented.*
- **Rentable Unit** (implemented as `Unit`; earlier drafts of this doc
  called it "Apartment") — a rentable unit within a property: one of
  apartment/house/room/garage/commercial/other, with an optional floor
  and size, and (eventually) its own utility meters. Not every property
  necessarily has multiple units (a single-unit property is still a
  property with one unit). *Implemented — but never with a tenant
  reference; see the rule below.*
- **Tenant** — a person (or household) renting a unit. Has contact
  details. A tenant may have a history of multiple contracts over time
  (e.g. renewals), and in principle could rent more than one unit. *Not
  implemented (Phase 1b).*
- **Rental Contract** — the agreement linking a tenant to a unit for a
  period: start date, optional end date, rent amount, payment due day,
  deposit, and any special terms. Contracts have a lifecycle
  (draft/active/ended) and a contract should be the anchor point for
  payments and documents that relate to that tenancy. *Not implemented
  (Phase 1b).*
- **Payment** — a record of rent (and possibly other charges) paid by a
  tenant against a contract: amount, date, and what it covers (e.g. which
  billing period). Needed to answer "who is current, who is behind." *Not
  implemented.*
- **Utility Meter** — a physical meter (water, electricity, gas, heat,
  ...) attached to a unit or property. Has a type and unit of measure.
  *Not implemented.*
- **Meter Reading** — a value recorded for a meter at a point in time.
  Used to track consumption between readings. *Not implemented.*
- **Annual Settlement** — a yearly reconciliation per tenant/contract:
  compares advance utility payments collected against actual costs
  (derived from meter readings and/or invoices), producing a balance
  (refund owed to tenant, or additional amount owed by tenant). *Not
  implemented.*
- **Document** — a file (contract PDF, handover protocol, invoice,
  amendment, photo, ...) attached to a property, unit, tenant, contract,
  or settlement. Needs at minimum: what it's attached to, an uploader, a
  timestamp, and storage location/reference. *Not implemented.*

A rentable unit must never directly reference a current tenant. A person
connects to a unit through Person → Rental Contract → Unit — never a
foreign key on the unit itself — so a unit's "current tenant" is always
derived by querying active contracts, not stored on the unit. This stays
true once `Tenant`/`RentalContract` are implemented in Phase 1b; see
`CLAUDE.md`'s "Properties and units" section.

## Relationships (indicative, not final)

```
Property 1───* Unit
Unit 1───* UtilityMeter
UtilityMeter 1───* MeterReading
Unit 1───* RentalContract *───1 Tenant
RentalContract 1───* Payment
RentalContract 1───* AnnualSettlement
(Property | Unit | Tenant | RentalContract | AnnualSettlement) 1───* Document
```

Cardinalities above are a starting hypothesis (e.g. whether a contract
can cover multiple units, or a tenant have concurrent contracts) and
should be validated against how the landlord actually operates before
being locked into a schema.

## Domain rules to capture (examples, not exhaustive)

- A contract's end date, if set, must not precede its start date.
- Two active contracts should not overlap for the same unit.
- A payment should be attributable to a specific contract and period, so
  arrears can be computed (expected rent so far vs. paid so far).
- A meter reading's value should not be lower than the previous reading
  for the same meter (absent a meter replacement, which needs its own
  handling).
- An annual settlement is scoped to a contract and a calendar year (or
  the portion of the year the contract was active).

## Deliberately open questions

These need answers (from the landlord/user, not invented) before they're
worth encoding in the schema:

- Can a single rental contract cover multiple units, or is it always one
  contract per unit per tenant?
- How are utility costs actually billed to the landlord (per-property
  invoices to allocate, or direct per-unit metering)?
- Do former tenants and ended contracts need to remain queryable
  indefinitely (likely yes, for settlements/history) — implying soft
  deletion or an explicit "ended" state rather than deletion.

Resolve these with the user before building the schema; don't guess and
bake in an assumption that's expensive to unwind later.
