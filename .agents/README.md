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
management** (Phase 1a), **people and rental contracts** (Phase 1b),
**recurring charges, monthly obligations, and one-off adjustments**
(Phase 2, PRs 2.1-2.5), a **utility meter registry** (Phase 5, PR 5.1 —
backend only, no UI yet), **manual payment records** (Phase 3, PRs
3.1-3.2 — domain/schema, the repository/API, and the contract-level
payment list/entry UI), an **automatic payment schedule** (Phase 3,
PR 3.2.5 — a daily background sweep plus a workspace-wide "Platby" page
that derives each current contract's monthly paid/overdue/upcoming status
and lets a landlord confirm it with one click), a **payment
allocation engine** (Phase 3, PR 3.3 — an ad-hoc payment is automatically
spread across a contract's outstanding periods oldest-due-date-first),
a **manual allocation review/correction UI** (Phase 3, PR 3.4 — a
landlord-driven reallocation with its own append-only audit trail), a
**contract arrears/account-balance summary** (Phase 3, PR 3.5 — a
read-only, no-new-table report computed on demand from every earlier
Phase 3 slice's own rows), and **bank statement import staging** (Phase
3, PR 3.6 — parses an uploaded ABO/GPC or Fio banka CSV file into staged
payment candidates, workspace-scoped and never yet matched to a
contract): a Rust
Cargo workspace that builds, lints, and
runs a real HTTP server with `/health` and `/ready`, structured logging,
typed configuration for three environments, a PostgreSQL connection
pool, and a schema covering `users`/`workspaces`/`workspace_memberships`/
`magic_link_tokens`/`sessions` (auth), `properties`/`units` (Phase 1a),
`persons`/`rental_contracts`/`rental_contract_parties` (Phase 1b),
`recurring_charges`/`monthly_obligations`/`adjustments` (Phase 2),
`utility_meters` (Phase 5, PR 5.1), `payments` (Phase 3, PR 3.1), and
`payment_allocations` (Phase 3, PR 3.3 — replacing the `payments.
covers_period_start` column PR 3.2.5 had added), `payment_reallocations`/
`payment_reallocation_entries` (Phase 3, PR 3.4 — an audit trail separate
from `payment_allocations` itself), and `bank_statement_imports`/
`staged_payment_candidates` (Phase 3, PR 3.6 — workspace-scoped, never
contract-nested) — every business
table scoped to a workspace via composite foreign keys,
never a bare `WHERE id = $1`. The frontend (under `frontend/`) has a
public landing page, a real login flow (email → magic-link → verify →
session), and an `/app` application shell requiring an authenticated
session, with property/unit management (a creation wizard, list/detail/
edit, archive) and people/rental-contract management (a person CRUD, a
unit-occupancy detail page, a 5-step rental-contract wizard, cancel/
terminate), recurring-charge management (a contract-level charge list,
create/edit/end-date flows, and a currently-effective fixed/settleable
total), an obligation timeline plus one-off adjustments (folded into the
Poplatky tab's "Historie změn" log), and a contract-level manual payment
list/entry UI (the "Předpisy a platby" tab: list, net-received total,
manual entry dialog, and reversal with a required reason) all wired in.
See the root [`README.md`](../README.md) for the environment model,
frontend stack, authentication flow, and local development workflow, and
[`CLAUDE.md`](../CLAUDE.md) for repository-wide rules — this document
set doesn't repeat either. Recurring charges have a repository, HTTP API
(create/list/supersede/end, nested under `/rental-contracts/:contract_id`
— see `CLAUDE.md`'s "Recurring charges" section), and a React UI.
Monthly obligations have a repository, HTTP API (generate/list, same
nesting — see `CLAUDE.md`'s "Monthly obligations" section), and a React
UI. Adjustments have a repository, HTTP API (create/list, same nesting —
see `CLAUDE.md`'s "Recurring charges"/architecture.md's "Adjustments"
section), and a React UI. Payments have a repository, HTTP API
(create/list/reverse, same nesting — see `CLAUDE.md`'s "Payments"
section), and a React UI. The payment schedule is a derived view, not a
stored entity, backed by its own repository/HTTP API
(`GET /payment-schedule`, `POST .../payment-schedule/:period_start/
confirm` — see `CLAUDE.md`'s "Payment schedule" section) and the sidebar's
"Platby" page; confirming a period just inserts an ordinary payment, so
undoing one reuses the existing reversal action unchanged. A payment's
amount is automatically allocated across a contract's outstanding
periods via `payment_allocations` (see `CLAUDE.md`'s "Payment allocation"
section) — oldest-due-date-first, split across more than one period if
it overpays the oldest; a schedule confirmation always allocates to
exactly the one period it targets. A landlord can manually correct that
allocation (`POST .../payments/:payment_id/reallocate`, plus a
"Přealokovat" action and dialog on `PaymentsSection.tsx`), with every
correction recorded in a separate `payment_reallocations` audit trail —
see `CLAUDE.md`'s "Payment allocation review and correction" section. A
contract's "Předpisy a platby" tab also shows a "Stav účtu" summary
(`GET .../account-summary?asOf=`) — expected/paid/overdue/prepaid/
unallocated totals as of a selected date, plus the full period ledger
behind them — computed fresh on every request from the same
`monthly_obligations`/`payment_allocations`/`payments`/`adjustments` rows,
never a new stored table; see `CLAUDE.md`'s "Arrears and account balance"
section.
A landlord can also upload a bank statement file (ABO/GPC or Fio banka
CSV) on the workspace-wide "Bankovní výpisy" page
(`POST /bank-statement-imports`, listed/`GET /bank-statement-imports`,
candidates via `GET .../:id/candidates`) — the file is parsed into staged
payment candidates only, deduplicated exactly by a stable per-format
source identifier; nothing is matched to a contract or written into
`payments` yet, that lands in PR 3.7 — see `CLAUDE.md`'s "Bank statement
import staging" section.
Settlement and document
business logic/tables, and
public self-registration, are still to come; users are only ever created
via the `provision_user` administrative binary. There is deliberately no
`Tenant` entity — a person becomes a tenant only through a `ContractParty`
linking it to a `RentalContract`, never a direct reference on a unit. Do
not assume anything beyond what's listed here has been started — check
the crates and `frontend/` directly rather than inferring from this
document set.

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
