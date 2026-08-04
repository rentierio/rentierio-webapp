# Project Overview

## What this is

Rentierio is a tenant management web application for a small independent
landlord managing a handful of residential properties (around a dozen
tenants today). It replaces spreadsheets and paper records with a single
place to track properties, apartments, tenants, rental contracts,
payments, utility meter readings, annual utility settlements, and the
documents tied to all of the above.

## Who it's for

- **Primary user**: the landlord (or a small property manager acting on
  their behalf). Single-organization, single-owner scale — this is not a
  multi-tenant SaaS product, and it should not be over-engineered as one.
- **Secondary user (future)**: tenants themselves, who may eventually get
  limited self-service access (viewing their contract, payment history,
  submitting meter readings).

## Scale and constraints

- Roughly 12 tenants / apartments today, with room to grow modestly (a
  few dozen units, not thousands). This is deliberately a small-scale
  system — do not introduce complexity (sharding, microservices,
  multi-region, etc.) that scale doesn't justify.
- Single deployment, single database. Simplicity and correctness matter
  more than horizontal scalability.
- Data sensitivity: tenant personal data, contracts, and payment records
  are involved. Treat this as data that must be handled carefully (access
  control, backups, no accidental public exposure) even though the user
  base is small.

## What "done" looks like, eventually

A landlord can, through the application:

- Register properties and the apartments/units within them.
- Register tenants and link them to apartments via rental contracts with
  a defined term, rent amount, and payment schedule.
- Record rent payments and see at a glance who is current and who is
  behind.
- Record utility meter readings (water, electricity, heat, etc.) over
  time.
- Produce annual utility settlements reconciling advance payments against
  actual consumption/costs, per tenant.
- Attach and retrieve documents (contracts, amendments, handover
  protocols, invoices) associated with a property, tenant, or contract.

## What this repository is right now

The application runtime and local development foundation, a React
frontend foundation, and passwordless magic-link authentication:
repository structure, a Rust Cargo workspace that compiles and runs, a
Taskfile-driven workflow for development/staging/production
configuration, `/health` and `/ready` endpoints backed by a real
PostgreSQL connection pool, structured logging, CI, a public landing
page, a working login flow (magic-link email → verify → session), and an
authenticated application shell under `/app` (connected to the real
`/health` endpoint). Users are created only via the `provision_user`
administrative binary — there is no public self-registration. Still no
tenant-management domain logic or business database tables (no
properties, tenants, contracts, payments). See `roadmap.md` for the
intended build-out order and the root `README.md`/`CLAUDE.md` for the
environment model, frontend stack, authentication flow, and workflows.

## Non-goals (for now)

- Multi-landlord / multi-organization support.
- Payment processing integrations (online rent payment, card processing).
- Mobile apps — a responsive web UI is sufficient.
- Localization/i18n infrastructure beyond what's trivial to add later.

These may become goals later, but nothing in the current foundation
should be built in a way that makes adding them harder than necessary —
it just shouldn't be built *for* them yet.
