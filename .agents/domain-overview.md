# Domain Overview

This describes the business domain as currently understood. Nothing here
is implemented yet (see `.agents/roadmap.md`) — it's the shared
vocabulary to design toward, and the first thing to translate into
`domain` crate types when implementation starts. Treat it as a starting
point to refine, not a locked spec.

## Core entities

- **Property** — a building or plot the landlord owns. Has an address
  and may contain one or more apartments.
- **Apartment** (a.k.a. unit) — a rentable unit within a property. Has an
  identifier (e.g. floor/number), size, and its own utility meters. Not
  every property necessarily has multiple apartments (a single-unit
  property is still a property with one apartment).
- **Tenant** — a person (or household) renting an apartment. Has contact
  details. A tenant may have a history of multiple contracts over time
  (e.g. renewals), and in principle could rent more than one apartment.
- **Rental Contract** — the agreement linking a tenant to an apartment
  for a period: start date, optional end date, rent amount, payment due
  day, deposit, and any special terms. Contracts have a lifecycle
  (draft/active/ended) and a contract should be the anchor point for
  payments and documents that relate to that tenancy.
- **Payment** — a record of rent (and possibly other charges) paid by a
  tenant against a contract: amount, date, and what it covers (e.g. which
  billing period). Needed to answer "who is current, who is behind."
- **Utility Meter** — a physical meter (water, electricity, gas, heat,
  ...) attached to an apartment or property. Has a type and unit of
  measure.
- **Meter Reading** — a value recorded for a meter at a point in time.
  Used to track consumption between readings.
- **Annual Settlement** — a yearly reconciliation per tenant/contract:
  compares advance utility payments collected against actual costs
  (derived from meter readings and/or invoices), producing a balance
  (refund owed to tenant, or additional amount owed by tenant).
- **Document** — a file (contract PDF, handover protocol, invoice,
  amendment, photo, ...) attached to a property, apartment, tenant,
  contract, or settlement. Needs at minimum: what it's attached to, an
  uploader, a timestamp, and storage location/reference.

## Relationships (indicative, not final)

```
Property 1───* Apartment
Apartment 1───* UtilityMeter
UtilityMeter 1───* MeterReading
Apartment 1───* RentalContract *───1 Tenant
RentalContract 1───* Payment
RentalContract 1───* AnnualSettlement
(Property | Apartment | Tenant | RentalContract | AnnualSettlement) 1───* Document
```

Cardinalities above are a starting hypothesis (e.g. whether a contract
can cover multiple apartments, or a tenant have concurrent contracts)
and should be validated against how the landlord actually operates before
being locked into a schema.

## Domain rules to capture (examples, not exhaustive)

- A contract's end date, if set, must not precede its start date.
- Two active contracts should not overlap for the same apartment.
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

- Can a single rental contract cover multiple apartments, or is it always
  one contract per apartment per tenant?
- How are utility costs actually billed to the landlord (per-property
  invoices to allocate, or direct per-apartment metering)?
- Do former tenants and ended contracts need to remain queryable
  indefinitely (likely yes, for settlements/history) — implying soft
  deletion or an explicit "ended" state rather than deletion.

Resolve these with the user before building the schema; don't guess and
bake in an assumption that's expensive to unwind later.
