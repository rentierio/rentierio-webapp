# `.agents/` — Notes for AI Coding Agents

This directory is written for AI agents (and humans) picking up work on
this repository. Read these files before making non-trivial changes.

| File | Purpose |
|---|---|
| [`project-overview.md`](./project-overview.md) | What this project is, who it's for, and what "done" looks like. |
| [`architecture.md`](./architecture.md) | The intended system shape: crates, layers, data flow, tech choices. |
| [`domain-overview.md`](./domain-overview.md) | The business domain: entities, relationships, and lifecycle. |
| [`coding-guidelines.md`](./coding-guidelines.md) | Conventions to follow when writing Rust in this repo. |
| [`roadmap.md`](./roadmap.md) | Planned phases of work, in order. |
| [`design/`](./design/) | Design handoffs for upcoming UI work — reference prototypes, not production code. |

## Current state

As of this commit, the repository has an **application runtime and local
development foundation**, a **React frontend foundation**,
**passwordless magic-link authentication**, **property and rentable-unit
management** (Phase 1a), **people and rental contracts** (Phase 1b), and
**recurring charges, monthly obligations, and one-off adjustments**
(Phase 2, PRs 2.1-2.5 — domain/schema, the repository/API, the
contract-level charge management UI, the monthly obligation engine, and
the obligation timeline/adjustments UI): a Rust Cargo
workspace that builds, lints, and runs a
real HTTP server with `/health` and `/ready`, structured logging, typed
configuration for three environments, a PostgreSQL connection pool, and a
schema covering `users`/`workspaces`/`workspace_memberships`/
`magic_link_tokens`/`sessions` (auth), `properties`/`units` (Phase 1a),
`persons`/`rental_contracts`/`rental_contract_parties` (Phase 1b), and
`recurring_charges`/`monthly_obligations`/`adjustments` (Phase 2) —
every business table scoped to a workspace via composite foreign keys,
never a bare `WHERE id = $1`. The frontend (under `frontend/`) has a
public landing page, a real login flow (email → magic-link → verify →
session), and an `/app` application shell requiring an authenticated
session, with property/unit management (a creation wizard, list/detail/
edit, archive) and people/rental-contract management (a person CRUD, a
unit-occupancy detail page, a 5-step rental-contract wizard, cancel/
terminate), recurring-charge management (a contract-level charge list,
create/edit/end-date flows, and a currently-effective fixed/settleable
total), and an obligation timeline plus one-off adjustments (a month
picker/generate/breakdown, an adjustments list with an add-adjustment
dialog, and client-side expected totals by month and as of a selected
date) all wired in. See the root [`README.md`](../README.md) for the
environment model, frontend stack, authentication flow, and local
development workflow, and [`CLAUDE.md`](../CLAUDE.md) for
repository-wide rules — this document set doesn't repeat either.
Recurring charges have a repository, HTTP API (create/list/supersede/
end, nested under `/rental-contracts/:contract_id` — see `CLAUDE.md`'s
"Recurring charges" section), and a React UI. Monthly obligations have a
repository, HTTP API (generate/list, same nesting — see `CLAUDE.md`'s
"Monthly obligations" section), and a React UI. Adjustments have a
repository, HTTP API (create/list, same nesting — see `CLAUDE.md`'s
"Recurring charges"/architecture.md's "Adjustments" section), and a
React UI. `Payment`, utility meter, settlement, and document business
logic/tables, and public self-registration, are still to come; users are
only ever created via the `provision_user` administrative binary. There
is deliberately no `Tenant` entity — a person becomes a tenant only
through a `ContractParty` linking it to a `RentalContract`, never a
direct reference on a unit. Do not assume anything beyond what's listed
here has been started — check the crates and `frontend/` directly rather
than inferring from this document set.

## How to use these docs

- Treat `domain-overview.md` as the source of truth for business concepts
  when naming types, tables, and modules — keep new code's vocabulary
  consistent with it.
- Treat `architecture.md` as the default layout for new code. Deviating
  from it (new crate, new dependency, new layer) is fine when justified,
  but update that file in the same change so it stays accurate.
- Update `roadmap.md` as phases complete or the plan changes. Stale
  roadmaps are worse than no roadmap.
- These documents describe intent, not a spec to implement literally.
  When a task's instructions conflict with something written here, the
  task instructions win — but flag the conflict so the docs can be fixed.
