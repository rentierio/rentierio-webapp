# Architecture Vision

## Guiding principles

- **Small system, boring architecture.** ~12 tenants means a single
  binary talking to a single PostgreSQL database is more than enough.
  Resist the urge to introduce queues, caches, or service boundaries
  before there is a real reason for them.
- **Domain logic stays free of framework code.** Business rules should be
  testable without an HTTP server or a database connection.
- **Compile-time checks over runtime surprises, where the cost is worth
  it.** Prefer Rust's type system over stringly-typed or reflection-heavy
  patterns. `sqlx` queries are the one deliberate exception: they're
  runtime-checked (`sqlx::query`/`query_as`), not the compile-time
  `query!`/`query_as!` macros, specifically so `cargo build` never needs
  a live, migrated database — see the "Planned technology stack" and
  `coding-guidelines.md` for why.

## Workspace layout

A Cargo workspace with one crate per layer:

```
crates/
  domain/   framework-free business types and rules (no I/O)
  db/       PostgreSQL access: connection pool, readiness check, repositories
  api/      HTTP layer: config, routing, request/response types, wiring;
            also builds a small administrative CLI binary (provision_user)
migrations/ SQL migration files (applied via sqlx-cli/Taskfile, never
            automatically by the application)
```

This is intentionally similar to a classic "ports and adapters" /
hexagonal layout, kept as flat as it can be while still separating
concerns:

- **`domain`** defines entities and the business rules that operate on
  them, with no dependency beyond general-purpose crates (`serde`,
  `chrono`, `uuid`, `thiserror`) — no `axum`, no `sqlx`. `Property` and
  `Unit` (`property.rs`, `unit.rs`), `Person`/`RentalContract`/
  `ContractParty` (`person.rs`, `rental_contract.rs`),
  `RecurringCharge` (`recurring_charge.rs`), the monthly obligation
  engine (`monthly_obligation.rs`), and one-off contract adjustments
  (`adjustment.rs`) are implemented
  (status/type enums, address/floor/area validation, contract
  lifecycle-vs-temporal-state derivation, party-list validation,
  charge-category validation and effective-date derivation, obligation
  generation from a contract's charges, adjustment currency/effective-date
  validation against its contract);
  `Payment`, `MeterReading`, `Settlement`, and `Document` are still just
  the planned vocabulary in `.agents/domain-overview.md`.
- **`db`** implements persistence for `domain` types: the connection
  pool, a readiness check, and repository implementations as they're
  added (`properties.rs`, `units.rs`, `people.rs`, `rental_contracts.rs`,
  `recurring_charges.rs`, `monthly_obligations.rs`, `adjustments.rs`,
  alongside the auth-related repositories). Schema changes are SQL
  migration files applied via `sqlx-cli` (see `task db:migrate`/
  `db:revert`/`db:new`), not code in this crate. It depends on `domain`
  and `sqlx`, and is the only crate that knows SQL exists.
- **`api`** is the executable: HTTP routing (`axum`), request
  extraction/validation, response serialization, and wiring `db`
  repositories into handlers. It depends on `domain` and `db`. Its
  authentication code lives under `crates/api/src/auth/` (JWT
  issuing/validation, magic-link/refresh token generation and hashing,
  email delivery, the `AuthContext` extractor, cookie handling) — kept
  inside `api` rather than a separate crate since it's fundamentally an
  HTTP-layer concern (issuing tokens, setting cookies) even though it
  calls into `db` repositories. Property/unit routes live under
  `crates/api/src/properties/`; people and rental-contract routes live
  under `crates/api/src/people/` and `crates/api/src/rental_contracts/`.
  The crate also builds a second binary, `provision_user`
  (`crates/api/src/bin/provision_user.rs`), the only way to create an
  approved user — see "Authentication" below.

Dependencies flow one way: `api` → `db` → `domain`. `domain` never
depends on the layers above it.

With two binaries in `api` (`api` and `provision_user`), `cargo run -p
api` alone is ambiguous — always pass `cargo run -p api --bin api` (the
Taskfile and `frontend/playwright.config.ts` already do this).

As the domain grows, prefer splitting `domain` and `db` into internal
modules (`domain::contracts`, `domain::payments`, ...) over splitting
into more crates — extra crates should earn their keep (e.g. a
genuinely separable subsystem, or a real need to reuse `domain` from a
second binary).

## Planned technology stack

- **Language**: Rust (stable toolchain).
- **Async runtime**: `tokio`.
- **HTTP framework**: `axum`.
- **Database**: PostgreSQL, accessed via `sqlx` (async, no ORM abstraction
  layer to fight). Queries are runtime-checked (`sqlx::query`/
  `query_as::<_, T>`), not the compile-time `query!`/`query_as!` macros —
  see `coding-guidelines.md` for why.
- **Migrations**: `sqlx-cli` / `sqlx::migrate!`, SQL files in
  `migrations/`.
- **Serialization**: `serde` / `serde_json`.
- **Error handling**: `thiserror` for typed domain/library errors,
  `anyhow` at the edges (`main`, top-level handlers) where a typed error
  isn't worth the ceremony.
- **Logging/tracing**: `tracing` + `tracing-subscriber`.
- **Testing**: built-in `cargo test`, `sqlx`'s test fixtures for
  repository tests against a real (test) Postgres instance.
- **Authentication**: `jsonwebtoken` (short-lived HS256 access tokens,
  fixed algorithm allowlist), `lettre` (async SMTP for magic-link email —
  Mailpit in development), `rand`/`sha2`/`base64` (token generation and
  hashing — plaintext magic-link/refresh tokens are never stored, only
  their SHA-256 hash), `axum-extra` (typed cookie jar for the HttpOnly
  refresh cookie).

## Frontend

The frontend approach is now decided: a separate single-page application
under `frontend/` — React, TypeScript (strict), Vite, Tailwind CSS,
TanStack Router (code-based routing — simpler than file-based for the
small number of routes this foundation has), and TanStack Query for
server state. It is its own pnpm/Node toolchain, not a package inside a
JavaScript monorepo, and it depends on nothing in `crates/` — the two
sides only meet at the HTTP boundary.

- **Public site vs. application shell**: a pathless public layout route
  wraps the landing page and the login/check-email/verify pages; `/app`
  is a separate top-level layout route (sidebar, mobile nav, header) that
  wraps every current and future `/app/*` page with a single protection
  check — see "Authentication" below.
- **Auth state**: a React Context (`AuthContext`), not Redux/Zustand —
  deliberately, per `CLAUDE.md`'s rule against adding global client state
  before a concrete need justifies it, and one small piece of session
  state (status, current user/workspace, an access-token ref) doesn't
  justify a dependency. The access token itself is kept only in a
  `useRef`, never in React state, `localStorage`, or `sessionStorage` —
  it must not persist across a reload or trigger a state-diff render.
- **Talking to the API**: the frontend only ever calls same-origin
  `/api/*`. In development, Vite's dev server proxies that to the real
  Rust API (`http://127.0.0.1:8080`), stripping the `/api` prefix. In
  staging/production, the same-origin behavior is expected to come from a
  reverse proxy in the separate infrastructure repository — the Rust API
  is never changed just to suit the frontend (no CORS added for this, no
  frontend-specific routes).
- **Production serving is deferred.** `task frontend:build` produces a
  standard static build (`frontend/dist/`); this repository does not
  decide or implement how that gets served in staging/production (Caddy,
  a static container, bundled into another image) — that decision and its
  configuration belong to the infrastructure repository, consistent with
  how staging/production Compose and Caddy configuration are handled for
  the API.

See the root `README.md`'s "Frontend" section for local development
commands, and `CLAUDE.md` for the frontend-specific rules this project
follows.

## Configuration and deployment

- Configuration is environment variables only, read and validated in one
  place: `crates/api/src/config.rs`. See the root `README.md` for the
  `ENV`/`APP_ENV` model and the `.env.*.example` files for the full
  variable contract. Environment-specific decisions stay centralized in
  that module — no `if production` checks elsewhere in the codebase.
- The deployable `api` binary plus a PostgreSQL instance, built via the
  root `Dockerfile`. (The `provision_user` binary is an operator CLI tool,
  never part of the running service's own image entrypoint.)
  Staging/production Compose and reverse-proxy (Caddy) configuration —
  for both the API and, eventually, the frontend's static build — live in
  a separate infrastructure repository, not here; this repository only
  builds the API's image.

## Authentication

Passwordless magic-link login, manually-provisioned users only (no
public registration) — see the root `README.md`'s "Authentication"
section for the full request/verify/refresh/logout flow, local dev
workflow, and current limitations, and `crates/api/src/auth/` for the
implementation. Points worth knowing when touching this code:

- **Workspace isolation from day one**: every user belongs to at least
  one `workspace` (via `workspace_memberships`), even though no
  business/property data exists yet — so future business tables can be
  scoped to a workspace from the start instead of retrofitting isolation
  later. `provision_user` currently gives each new user exactly one
  workspace; multi-workspace membership is schema-ready but not yet a
  supported product flow.
- **Tokens are never stored in plaintext.** Magic-link and refresh tokens
  are generated with `OsRng`, and only their SHA-256 hash is persisted
  (`magic_link_tokens.token_hash`, `sessions.refresh_token_hash`); comparisons
  use a hand-rolled constant-time equality check, not `==`.
- **No account enumeration**: the magic-link request endpoint always
  returns the same generic response and takes a similar amount of time
  whether the email is unknown, known-but-inactive, or known-and-active
  — the actual token creation/send happens in a spawned task, and its
  errors are logged but never surfaced to the caller.
- **Short-lived access JWT, long-lived revocable refresh session.** The
  access token (HS256, fixed algorithm allowlist) lives only in the
  frontend's memory and is never persisted; the refresh token lives in an
  HttpOnly, SameSite=Lax cookie scoped to `/api/auth`, rotates on every
  use, and a reused (already-rotated) refresh token revokes the session
  it belongs to (replay detection).
- **Access tokens remain technically valid after logout** until they
  expire naturally (their short TTL is the mitigation, not revocation) —
  logout only revokes the refresh session, since the access token itself
  is stateless and was never designed to be revocable mid-flight. Don't
  assume logout invalidates an already-issued access token.

## Properties and units

The first tenant-management domain slice — see the root `README.md`'s
"Properties and units" section for the user-facing flow, and
`crates/domain/src/property.rs`/`unit.rs`, `crates/db/src/properties.rs`/
`units.rs`, and `crates/api/src/properties/` for the implementation.
Points worth knowing when touching this code:

- **Workspace isolation is enforced twice.** The `AuthContext` extractor
  carries `workspace_id` from the JWT (no extra DB round-trip), and every
  `db::properties`/`db::units` function takes it as an explicit
  parameter, folded into the `WHERE` clause — never `WHERE id = $1`
  alone. The database backs this up independently: `units` has a
  composite foreign key `(property_id, workspace_id) → properties(id,
  workspace_id)`, so a unit can never point at a property in a different
  workspace even if application-level scoping were ever missed. A
  cross-workspace lookup returns `404 Not Found`, never `403 Forbidden`
  — the API must not reveal that a resource exists in a workspace the
  caller can't see.
- **Property creation (with any initial units) is one transaction.**
  `db::properties::create_with_units` either persists the property and
  all its units or persists nothing — a partial batch is never visible.
  Duplicate active unit names within the same property are rejected both
  in that batch (case/whitespace-insensitive comparison) and by a
  partial unique index (`WHERE status = 'active'`) for later single-unit
  creates.
- **Archival, not deletion.** Both `properties` and `units` are
  soft-lifecycle (`active`/`archived`) with no generic soft-delete
  framework — archiving is its own explicit operation with its own
  route, not a status field silently set by a generic update. Archiving
  a property with active units requires an explicit cascade
  confirmation from the caller; archiving a unit or an already-archived
  record is idempotent.
- **Row locking prevents TOCTOU races.** Creating a unit under a property
  takes a `FOR SHARE` lock on the property row inside the same
  transaction that checks it's still active; archiving a property takes
  `FOR UPDATE`. This closes the window where a property could be
  archived concurrently with a unit being added to it.
- The crate-private insert helpers backing `create_with_units` and unit
  creation are generic over `PgExecutor` so the same code runs against
  either a pool or an open transaction without duplicating logic; the
  public repository functions all take `&PgPool` directly.

## People and rental contracts

The second tenant-management domain slice — see the root `README.md`'s
"People and rental contracts" section for the user-facing flow, and
`crates/domain/src/person.rs`/`rental_contract.rs`,
`crates/db/src/people.rs`/`rental_contracts.rs`, and
`crates/api/src/people/`/`rental_contracts/` for the implementation.
Points worth knowing when touching this code:

- **Never a `Tenant` entity.** A person only becomes a tenant through a
  `ContractParty` row linking them to a `RentalContract`, which in turn
  belongs to exactly one `Unit` — a unit or a person row never
  references the other directly. A unit's "current tenant" (and a
  person's "current unit") is always computed on read, never stored.
- **Stored lifecycle vs. derived temporal state.** `rental_contracts.status`
  (`confirmed`/`cancelled`/`terminated`) is the only status column and is
  only ever changed by an explicit cancel/terminate action. Whether a
  confirmed contract is upcoming/active/ended is computed fresh on every
  read from `status`/`starts_on`/`ends_on`/`terminated_on` and "today"
  (`domain::rental_contract::derive_temporal_state`) — there is no
  scheduled job keeping a stored status in sync with the calendar.
- **Non-overlapping occupancy is a database constraint, not just an
  application check.** `rental_contracts_no_overlapping_occupancy` is a
  PostgreSQL exclusion constraint (`btree_gist`) over
  `daterange(starts_on, ends_on, '[]')` per unit — an inclusive `ends_on`
  is canonicalized to an exclusive upper bound internally, so a contract
  ending `2027-12-31` and one starting `2028-01-01` are correctly treated
  as adjacent, not overlapping.
- **Archiving is blocked, and locking closes the race, both ways.** A
  unit/property with a current-or-future rental contract cannot be
  archived (`unit_has_current_or_future_contract`/
  `property_has_current_or_future_contract` — this deliberately includes
  a contract terminated before it started, since that still represents
  future occupancy). Creating or updating a contract and archiving its
  unit/property are concurrent transactions that both touch the same
  rows, so every path that needs both a property and a unit lock
  acquires them in a single fixed order (property, then unit) — see
  `db::rental_contracts::lock_and_check_unit_and_property` — to avoid a
  deadlock between e.g. `properties::archive` and
  `rental_contracts::create_with_parties` locking in opposite orders.
- **Contract creation is one atomic transaction.** `create_with_parties`
  validates and persists the contract, every brand-new inline person,
  and every party row together — nothing is written if any part of the
  request is invalid (an unknown/archived unit or person, an invalid
  party list, a period conflict). The request body's parties are a
  tagged union (`{"type": "existing", "personId": ...}` or `{"type":
  "new", "person": {...}}`); a `#[serde(rename_all = "camelCase")]` on
  the enum only renames the `type` tag values, not each variant's
  fields — every variant needs its own `rename_all`, or camelCase field
  names silently fail to deserialize.
- **Money is always an integer count of minor units** (`i64`, e.g.
  haléře for CZK) — never a float, in the domain, the database, or the
  frontend (`frontend/src/lib/money.ts`'s `parseMoneyToMinor`/
  `formatMinorAsMoney` are the only place the frontend converts between
  that integer and a typed/displayed decimal string).

## Recurring charges

The third tenant-management domain slice — `domain`/schema
(`.agents/roadmap.md`'s PR 2.1), repository/API (PR 2.2), and the
contract-level management UI (PR 2.3) — see
`crates/domain/src/recurring_charge.rs`, the `recurring_charges`
migrations, `crates/db/src/recurring_charges.rs`,
`crates/api/src/recurring_charges/`, and
`frontend/src/components/recurringCharges/`. The monthly obligation
engine that turns effective charges into billable rows is a separate
domain slice — see "Monthly obligations" below. Points worth knowing
when touching this code:

- **Linked to a contract, not a unit or a person.** A `RecurringCharge`
  carries only a `contract_id`, resolved and workspace-checked by
  `db::recurring_charges` — the same pattern `NewRentalContract::unit_id`
  uses, and every HTTP handler in `recurring_charges::routes` resolves
  the parent contract through a workspace-scoped lookup first, the same
  pattern `rental_contracts::routes::list_contracts_for_unit` uses for
  its parent unit.
- **Single source of truth for base rent.** `rental_contracts
  .monthly_rent_amount_minor` stays the contractual rent as agreed at
  signing; the effective `rent`-category charge
  (`domain::recurring_charge::is_effective_on`) becomes the source of
  truth for what rent is actually due once a contract has one. See
  `CLAUDE.md`'s "Recurring charges" section and
  `.agents/domain-overview.md`'s "Resolved questions (Phase 2, PR 2.1)"
  for the full decision.
- **`custom` is the only category with a free-text label.** Every other
  category is already a stable, named concept; the database's
  `recurring_charges_custom_label_matches_category` check constraint
  backs up the same rule `domain::recurring_charge
  ::validate_new_recurring_charge` enforces.
- **Non-overlapping effective periods per charge definition is a
  database constraint, not just an application check.**
  `recurring_charges_no_overlapping_effective_period` is a PostgreSQL
  exclusion constraint (`btree_gist`, mirroring
  `rental_contracts_no_overlapping_occupancy`'s shape) over
  `(contract_id, category, COALESCE(lower(custom_label), ''), daterange(
  valid_from, valid_to, '[]'))` — the `COALESCE` matters because two
  `NULL` `custom_label`s (every non-custom category's shape) compare as
  unrelated to a bare exclusion constraint, which would otherwise let
  two `water` charges on the same contract overlap unchecked; `lower()`
  means `"Parking"` and `"parking"` are also treated as the same
  definition, not two independent ones.
- **"Update" never overwrites a version in place.** There is no
  `PATCH` on a single charge; `db::recurring_charges::supersede` (the
  HTTP `POST .../:charge_id/supersede` action) locks the currently open
  version (`valid_to IS NULL`), verifies the new terms'
  `validFrom` is strictly after it
  (`domain::recurring_charge::validate_supersession`), then closes the
  old version and inserts a new one carrying the same identity
  (`contract_id`/category/`custom_label`), both inside one transaction.
  `db::recurring_charges::end` (`POST .../:charge_id/end`) closes the
  currently open version with no replacement. Both reject a version
  that isn't currently open (`SupersedeChargeError`/
  `EndChargeError::InvalidTransition`) — only the open version of a
  charge definition can be changed going forward.
- **`create` and `supersede` check the contract's status and currency,
  not just its existence** — both insert a brand-new row, via a shared
  `lock_and_check_contract` helper that locks the contract row `FOR
  SHARE` *before* locking any `recurring_charges` row (the same
  contract-then-charge order in both, so no combination of contract and
  charge operations can deadlock on opposite lock orders). A
  `cancelled` contract is rejected (`ContractCancelled`) — its tenancy
  never started, so it can never owe a charge, which the
  `(contract_id, workspace_id)` foreign key alone can't express. A
  currency mismatch, or (for `create` only) a `validFrom` before the
  contract's own `startsOn`, is rejected as a `Validation` error via
  `domain::recurring_charge::validate_charge_currency_matches_contract`/
  `validate_new_charge_starts_on_or_after_contract`. `end` never needs
  any of this — it only closes an existing version, never creates one.
  A `confirmed` or `terminated` contract can still receive charges via
  `create`/`supersede`. `end` still locks the contract `FOR SHARE` first,
  same as `create`/`supersede` — not for a status/currency check, but so
  it can never commit a charge closure in the middle of a concurrent
  `db::monthly_obligations::generate_for_period` call on the same
  contract (see "Monthly obligations" below).
- **The frontend groups a contract's flat charge list into one card per
  definition** (`components/recurringCharges/chargeCategoryOptions.ts`'s
  `groupChargesByDefinition`, keyed by category + lower-cased custom
  label, mirroring the exclusion constraint's own normalization). Each
  group shows every version (open or closed) so "keep inactive
  historical versions visible" (`.agents/roadmap.md`'s PR 2.3) holds
  without a toggle; only the one version with `validTo === null` (if
  any) gets "Upravit"/"Ukončit" actions, since that is the only target
  `supersede`/`end` ever accept. There is deliberately no currency
  field on the create/edit forms — a charge's currency is always its
  contract's own, so the frontend fills it in rather than asking.

## Monthly obligations

The fourth tenant-management domain slice — `domain`/schema/repository/
API all landed together (`.agents/roadmap.md`'s PR 2.4) — see
`crates/domain/src/monthly_obligation.rs`, the `monthly_obligations`
migration, `crates/db/src/monthly_obligations.rs`, and
`crates/api/src/monthly_obligations/`. The obligation timeline UI landed
in PR 2.5 (see "Adjustments" below) — payment allocation and settlements
are still later, focused PRs. Points worth knowing when touching this
code:

- **Generation is on-demand, never automatic.** `POST .../obligations/
  generate` with a `period` (must be the first of a calendar month —
  `domain::monthly_obligation::validate_period_start`) is the only way
  obligation rows come into existence; there is no scheduled job that
  materializes them, mirroring the "temporal state is always derived, never
  kept in sync by a background process" rule `rental_contract`'s lifecycle
  already established.
- **A charge's period is bounded by the contract's own effective occupied
  window when generating obligations**, even though a charge's own
  `validTo` is stored unbounded past the contract (deliberately, per
  `domain::recurring_charge::validate_new_charge_starts_on_or_after_
  contract`'s doc comment). `domain::monthly_obligation` intersects every
  charge's period with `starts_on..=terminated_on`/`starts_on..=ends_on` —
  the same window `rental_contracts_no_overlapping_occupancy`'s `CASE`
  expression already uses — before ever pricing it.
- **Partial months are prorated by calendar days relative to the full
  month**, integer minor units, round-half-up
  (`domain::monthly_obligation::prorate`); a `due_day` of 29-31 clamps to
  a short month's actual last day (`clamp_due_day`). Both were explicitly
  deferred by the `recurring_charges` migration's `due_day` column
  comment — this is where they get decided.
- **The contractual-rent fallback applies per uncovered gap, not per
  month** (`domain::monthly_obligation::rent_coverage_gaps`) — a month
  can need more than one fallback row (e.g. two separate gaps between
  three rent-charge versions), so `monthly_obligations` has no
  `(contract_id, period_start)` uniqueness constraint for fallback rows
  (`recurring_charge_id IS NULL`); only a real charge-based row is
  constrained to one per `(recurring_charge_id, period_start)`.
- **`generate_for_period` locks the contract row `FOR UPDATE`, not `FOR
  SHARE`** — unlike `recurring_charges::lock_and_check_contract`. Two
  concurrent calls for the same contract must serialize on this lock so
  their delete-then-insert pairs (see next point) can never interleave,
  and the exclusive lock also blocks any concurrent recurring-charge
  create/supersede/end on this contract (each takes only a `FOR SHARE`
  lock on it first), so the charges read during generation are a
  consistent snapshot. Verified with a real-PostgreSQL test running two
  `generate_for_period` calls concurrently and asserting no duplicate
  rows.
- **Regeneration is a delete-then-insert inside one transaction** — every
  existing row for the requested `(contract_id, period_start)` is deleted
  and the freshly computed set is inserted, the same "close old, insert
  new" replace-not-mutate shape `recurring_charges::supersede` uses. This
  is what makes calling `generate_for_period` twice for the same period
  idempotent (same computed rows, not doubled) rather than accumulating.
- **`rental_contracts::cancel`, `terminate`, and `update` all clear
  obligations their change invalidates**, in the same transaction as the
  contract change. Generation never refreshes a row on its own, so
  something has to when a row's terms stop being true: `cancel` deletes
  everything (a cancelled tenancy never started, so it can never still
  appear to owe one; `generate_for_period` already refuses a cancelled
  contract outright, so without this, a future contract's pre-generated
  obligations — cancellation is only ever allowed before a contract's
  `startsOn` — would have no path left to be cleared); `terminate`
  deletes from the termination month onward (that month needs
  re-proration to the shorter window, later months no longer exist at
  all); `update` deletes everything whenever it changes a field the
  calculation reads (`starts_on`, `ends_on`,
  `monthly_rent_amount_minor`, `currency_code`, `payment_due_day`) —
  never on a metadata-only edit.
- **`recurring_charges::create`/`supersede`/`end` clear obligations their
  own change invalidates, the same way** — a charge's coverage changing
  is just as invalidating as a contract-level change, and generation
  still never refreshes a row on its own. `create` deletes from the new
  charge's own `validFrom` month onward (nothing earlier can be affected
  by a charge that didn't exist yet); `supersede` deletes from the new
  version's `validFrom` month onward (the version it replaces keeps its
  terms, unchanged, for every earlier month); `end` deletes from
  `ending_valid_to`'s month onward (re-proration plus a possible new
  rent-fallback row for the newly uncovered days). A Codex review on
  PR #74 caught this gap for `end`; `create`/`supersede` got the same fix
  proactively rather than leaving the identical hole two functions over.
- **A `period` is bounded to a fixed year range**
  (`domain::monthly_obligation::MIN_PERIOD_YEAR`/`MAX_PERIOD_YEAR`, 1900
  to 2200), on top of the "first of a month" check. `chrono::NaiveDate`'s
  own range is roughly ±262,000 years; a `period` near either extreme
  would otherwise reach an internal `.expect()` while computing that
  month's end — a real, HTTP-reachable panic, not just a theoretical one.

## Adjustments

The fifth tenant-management domain slice (`.agents/roadmap.md`'s PR
2.5), landed together with the monthly-obligation timeline UI —
`crates/domain/src/adjustment.rs`, the `adjustments` migration,
`crates/db/src/adjustments.rs`, and `crates/api/src/adjustments/`. A
manual, one-time debit or credit against a contract's expected totals,
entirely outside the recurring-charge/obligation machinery. Points
worth knowing when touching this code:

- **Deliberately simpler than the security-deposit ledger**: no
  reversal/correction kind. An adjustment is immutable and append-only —
  there is no `PATCH`/`DELETE` route — and a mistake is corrected by
  recording a new, opposite adjustment with a reason explaining the
  correction, not a dedicated reversal action tied back to the original
  row.
- **The same cross-cutting rules PRs 2.1-2.4 already established apply
  unchanged**: workspace-isolated queries (`db::adjustments::create`
  locks the parent contract row `FOR SHARE`, the same pattern
  `recurring_charges::lock_and_check_contract` uses, before checking its
  existence/status), a `cancelled` contract rejected outright (a tenancy
  that never started can't owe an adjustment either), and the
  adjustment's `currencyCode` must match its contract's.
- **`rental_contracts::cancel` also deletes every adjustment already
  recorded against the contract**, in the same transaction as the status
  change — the same treatment it already gives `monthly_obligations`.
  Since an adjustment's `effectiveOn` only has a lower bound (below), one
  can already exist against a still-upcoming contract before it is ever
  cancelled; without this, the create-time rejection above would have no
  path left to clear it. `terminate`/`update` do **not** get the same
  treatment: a terminated or edited contract's tenancy did actually
  happen, so its existing adjustments stay valid history.
- **`effectiveOn` has a lower bound but deliberately no upper one.**
  Cannot be before the contract's own `startsOn`
  (`domain::adjustment::validate_effective_on_not_before_contract_start`,
  mirroring `domain::recurring_charge::validate_new_charge_starts_on_or_
  after_contract`'s reasoning), but is left unbounded above — a late fee
  or goodwill credit for the tenancy's final days is still meaningful to
  record shortly after it ends, and (unlike a monthly obligation's charge
  period) an adjustment isn't priced against a coverage window that could
  double-count or omit days from bounding it.
- **The "expected totals by month"/"as of a selected date" UI was removed**
  in the contract-detail redesign — it required a manual "Vygenerovat"
  action to populate monthly obligations before it could total anything,
  which the landlord rejected as broken UX. See CLAUDE.md's "One-off
  adjustments" section for the current state and what a real fix needs
  (automatic generation, not just a friendlier button).

## Payments

The first Phase 3 slice (`.agents/roadmap.md`'s PR 3.1/3.2, combined into
one PR) — `crates/domain/src/payment.rs`, the `payments` migration,
`crates/db/src/payments.rs`, `crates/api/src/payments/`, and the
`PaymentsSection`/`CreatePaymentDialog` React UI wired into the "Předpisy
a platby" contract tab. A manual record of money received against a
contract, entirely outside the recurring-charge/monthly-obligation/
adjustment machinery — it records that money arrived, not what it's for
or against. Points worth knowing when touching this code:

- **Mirrors the security-deposit ledger's reversal shape, not
  `domain::adjustment`'s append-only-forever shape.** A payment row is
  either a `receipt` (positive `amount_minor`) or a `reversal` (negative,
  the exact opposite of the receipt it targets via
  `reverses_payment_id`) — there is no increase/return/deduction/
  correction kind like `deposit_transactions` has, since a payment has no
  running "held balance" invariant to protect; only `create` (always a
  receipt) and a dedicated `POST .../payments/:payment_id/reverse` action
  exist, no `PATCH`/`DELETE`. A `payments_one_reversal_per_payment`
  partial unique index (mirroring
  `deposit_transactions_one_reversal_per_transaction`) enforces at most
  one reversal per receipt at the database level; reversing a reversal is
  rejected by `db::payments::reverse` checking `kind == "receipt"` first.
- **The same cross-cutting rules PRs 2.1-2.5 already established apply
  unchanged**: workspace-isolated queries (`db::payments::reverse` locks
  the parent contract row `FOR SHARE`, the same pattern
  `recurring_charges::lock_and_check_contract` uses — `create` was
  upgraded to `FOR UPDATE` by the allocation engine below), a `cancelled`
  contract rejected outright for new receipts, and a payment's
  `currencyCode` must match its contract's.
- **`receivedOn` cannot be in the future** (`domain::payment::
  validate_new_payment`, checked against the real clock) — a payment
  records money already received, so a future date would describe money
  that hasn't arrived yet. This is a payment-specific rule; it has no
  analog in `domain::adjustment`'s `effectiveOn` (deliberately unbounded
  in both directions) since an adjustment can be planned ahead of time.
- **`rental_contracts::cancel` now also rejects cancellation while the
  contract's `payments` rows sum to a non-zero net amount**
  (`CancelContractError::PaymentsRecorded`) — the same "money actually
  held must be dealt with before cancelling" rule the held-deposit check
  already enforces, not the "delete on cancel" treatment
  `monthly_obligations`/`adjustments` get. A payment that was itself
  fully reversed nets to zero and does not block cancellation; there is
  no other mechanism (yet) to clear a non-zero net payment total off a
  contract someone wants to cancel besides reversing it first.
- **`source` is always `'manual'` today**, written by the `db` crate
  itself rather than trusted from the request body — there is exactly
  one legal value until the bank-statement-import PRs (roadmap Phase 3,
  PR 3.6/3.7) add a `'bank_import'` value once staged import candidates
  land. Do not add that value, or a `PaymentSource` domain enum, ahead of
  that PR actually needing it.
- **Out of scope, as planned**: a cross-contract arrears/account-balance
  view (PR 3.5) and bank statement import/matching (PR 3.6/3.7) remain
  untouched. Two narrower pieces were pulled forward ahead of those, by
  explicit landlord request: one payment linked to one calendar month
  (below), and the oldest-due-first allocation engine itself ("Payment
  allocation" below).

## Payment schedule

Pulled forward from PR 3.3/3.5 by explicit landlord request, layered on
top of the manual payment ledger above — `crates/api/src/scheduler.rs`,
`crates/api/src/payment_schedule/`, `crates/db/src/payment_schedule.rs`,
`domain::payment_schedule`, and the `PaymentsOverviewPage` React page
(the "Platby" sidebar entry, previously a planned-only placeholder).
Rather than a landlord typing in every payment, the app predicts what
each contract owes every month and the landlord just confirms it
arrived. Points worth knowing when touching this code:

- **Not a new stored concept — an aggregate view over
  `monthly_obligations`.** `db::payment_schedule::list_for_contract`
  sums a `(contract, period)`'s `monthly_obligations.amount_minor` rows
  (rent plus every other charge due that month) into one
  `expectedAmountMinor`, taking the *earliest* `due_on` among them as the
  aggregate's own due date. Deliberately per-month, not per-charge-
  category — the landlord's explicit choice over the alternative
  (confirming rent/water/electricity separately).
- **Confirming records an ordinary `Payment`, nothing new.**
  `db::payments::confirm_scheduled` computes the period's expected total
  itself (never client-supplied — the confirm endpoint has no amount
  field at all) and inserts a `receipt` with exactly one
  `payment_allocations` row targeting that period (see "Payment
  allocation" below for the table itself and the general, multi-period
  case an ad-hoc receipt uses instead). Undoing a confirmation is the
  *existing* `POST .../payments/:payment_id/reverse` action, completely
  unchanged: a reversal's allocation amounts are always the exact
  negative of the receipt's own, and `paidAmountMinor` is just
  `SUM(amount_minor)` over every `payment_allocations` row for a period,
  so reversing a schedule-confirming receipt already drops the period
  back to unpaid with no schedule-specific "unconfirm" code at all.
- **Status is derived fresh on every read, never stored** —
  `domain::payment_schedule::derive_schedule_status`, mirroring
  `derive_temporal_state`'s shape exactly: `paid` once
  `paidAmountMinor >= expectedAmountMinor`, `overdue` once the due date
  has passed without that, otherwise `upcoming`. Two concurrent
  confirmations for the same period can't both pass this check at once:
  `confirm_scheduled` locks the contract row `FOR UPDATE`, unlike
  `reverse`'s lighter `FOR SHARE`, for the same reason `generate_for_period`
  chose `FOR UPDATE` over `FOR SHARE` (`create` was upgraded to the same
  `FOR UPDATE` by the allocation engine below, for an analogous reason).
- **Generation is bounded to "this month" and "next month" relative to
  the real clock**, triggered two ways: a background daily sweep
  (`scheduler::spawn_daily_sweep`/`run_scheduled_generation_once`, the
  first background job this codebase runs — see "What not to build yet"
  below, and supervised: a panic inside the sweep loop is logged and the
  loop respawned, rather than silently losing the job for good) and the
  "Platby" page's own `GET /payment-schedule` handler regenerating on
  every view — so a brand-new contract's schedule never waits up to 24h
  for the first sweep. `generate_current_and_next_period` skips a period
  that already has at least one row rather than unconditionally
  regenerating it, since every operation that would make a row stale
  already deletes it in the same transaction — this is what keeps
  repeated page views cheap instead of re-locking every current
  contract's row on each one. Nothing backfills a historical period
  retroactively; a past period only has a schedule entry if it was
  already generated while it was still "this month"/"next month" — and
  even then, `list_payment_schedule` filters the response back down to
  just those two periods (`db::payment_schedule::list_for_contract`
  itself has no such limit, so without this filter the page would grow
  by one row per contract per month, forever). The cross-contract listing
  is one batched query (`db::payment_schedule::list_for_workspace`)
  rather than one query per contract in a loop; only generation stays
  per-contract, since each needs its own contract-row lock.
- **`list_ids_for_scheduled_generation` is a deliberate, narrow exception
  to the "always constrain by `workspace_id`" rule** — it spans every
  workspace, since the daily sweep is a legitimate background process,
  not a per-tenant request. It must never be exposed through an HTTP
  handler, which would leak cross-workspace contract ids.
- **The "Platby" page is workspace-wide and separate from a contract's
  own tab, by explicit landlord direction.** It replaced the sidebar's
  previously-planned "Platby" placeholder (`APP_NAV_GROUPS`). A
  contract's "Předpisy a platby" tab (`PaymentsSection`) is deliberately
  **unchanged** — still only the plain ledger and manual entry/reversal
  flow; the schedule table was never merged into it.

## Payment allocation

PR 3.3's own remaining scope, layered on top of the payment schedule
above — `crates/domain/src/payment_allocation.rs`,
`crates/db/src/payment_allocations.rs`, the `payment_allocations`
migration, and the corresponding changes to `db::payments`/
`crates/api/src/payments/routes.rs`. `payments.covers_period_start` (a
single nullable column, PR 3.2.5) is gone — a payment's amount can now be
split across more than one calendar-month period, and a period can be
covered by more than one payment. No new UI; this stays backend-only,
the same shape PR 3.1 had before PR 3.2 added its UI.

- **`payment_allocations`** (`workspace_id`, `contract_id`, `payment_id`,
  `period_start`, `amount_minor`) is the many-to-many link. A migration
  backfilled every existing `covers_period_start` row into exactly one
  allocation row before dropping that column. `amount_minor` always
  carries the same sign as the contribution it represents — positive for
  a receipt's allocation, negative for a reversal's — so
  `SUM(amount_minor)` grouped by period nets out a reversed contribution
  automatically, the same trick `payments.amount_minor` itself uses.
- **`domain::payment_allocation::allocate_oldest_due_first`** is a pure,
  framework-free function: given an amount and a list of periods (each
  with its expected total and what's already allocated, ordered
  oldest-`due_on`-first by the caller), it fills each period's remaining
  balance before moving on, skipping an already-fully-covered period
  entirely and stopping once the amount is exhausted.
- **Only `db::payments::create` (the ad-hoc entry point) calls this —
  `confirm_scheduled` never needs to.** A schedule confirmation already
  targets one specific period for exactly its own remainder, so it can
  never overpay it. An ad-hoc receipt has no period attached at all, so
  `create` looks up the contract's outstanding periods
  (`db::payment_allocations::outstanding_periods_for_contract`, ordered
  by `due_on`) and lets the algorithm decide: a small payment only
  partially covers the oldest period; a large one spills into the next.
  Any amount left over once every already-generated period (bounded to
  "this month"/"next month" by the payment schedule above) is fully
  covered is simply never allocated — not a choice this function makes,
  a consequence of there being nothing further to allocate to yet. It's
  never stored separately, always derivable as a payment's `amountMinor`
  minus the sum of its own allocations.
- **`create` now locks the contract row `FOR UPDATE`**, upgraded from the
  `FOR SHARE` it used before this slice — the same reasoning
  `confirm_scheduled` already applies: two concurrent ad-hoc receipts
  must never both read the same outstanding balance and over-allocate
  the same period.
- **`reverse` mirrors every allocation row onto the reversal**, negated,
  targeting the same periods — a generalization of PR 3.2.5's single-
  column copy, so a payment split across two periods correctly drops
  both back to their pre-reversal balance.
- **`PaymentResponse.allocations`** (`[{periodStart, amountMinor}]`)
  replaces the removed `coversPeriodStart` field. `api::payments::
  list_payments` hydrates every listed payment's allocations with one
  batched query (`db::payment_allocations::list_for_contract`) rather
  than one per row.
- **Out of scope, as planned**: a manual allocation editor/reallocation
  UI (PR 3.4, see below), an arrears/account-balance view as of a
  selected date (PR 3.5), and bank statement import/matching (PR
  3.6/3.7). Allocation stays aggregate-per-month, not per-charge-category,
  for the same landlord-chosen reason PR 3.2.5 already established.

## Payment allocation review and correction

PR 3.4 — `crates/domain/src/payment_allocation.rs`'s
`validate_new_reallocation`/`validate_reallocation_total_within_payment_amount`,
the new `db::payment_reallocations` module, `db::payments::reallocate`,
three new routes, and `PaymentsSection.tsx`/`ReallocatePaymentDialog.tsx`
on the frontend. See CLAUDE.md's "Payment allocation review and
correction" section for the full rule set (eligibility, validation split,
audit-trail schema); the architectural point worth repeating here:
`payment_allocations` stays exactly the current-state table PR 3.3 built —
this slice does not turn it into history. A reallocation's audit trail
lives entirely in a separate pair of tables
(`payment_reallocations`/`payment_reallocation_entries`) that `db::
payments::reallocate` writes to in the same transaction as the live
`payment_allocations` delete-and-reinsert, so the two can never disagree
about what a reallocation actually did.

One more architectural point, added after an early review caught it:
`outstanding_periods_for_contract` (PR 3.3's own query, used by `create`'s
algorithm and by `reallocate`'s "is this a real period" validation) must
keep returning *every* period the contract has ever generated
`monthly_obligations` for, unfiltered by paid status — both of those
callers need to see a period even if it's long since fully settled. The
`GET .../payment-allocation-periods` listing endpoint has no such
requirement, and a long-lived contract accumulates one settled
`monthly_obligations` row per month forever (nothing ever prunes old
ones), so reusing that same query there would make the reallocation
dialog grow by one form field per month, forever. `db::
payment_allocations::relevant_periods_for_reallocation` is therefore a
second, separate query — never a filtered wrapper around the first, since
their correctness requirements are opposite each other — that keeps only
a period still genuinely outstanding across every payment, plus (given an
optional `payment_id`) any period that specific payment currently has a
live allocation in.

## Arrears and account balance

PR 3.5 — `domain::account_summary`, `db::account_summary`, one new route
(`GET /rental-contracts/:contract_id/account-summary`), and
`AccountSummarySection.tsx` on the frontend. See CLAUDE.md's "Arrears and
account balance" section for the full rule set (the five figures'
definitions, the due-date-vs-status distinction, cache invalidation); the
architectural point worth repeating here: this slice adds **no new
table**. It is a pure read over rows every earlier Phase 3 slice already
writes, computed fresh on every request — the same "derive on demand,
never store a background-maintained cache" rule
`rental_contract::derive_temporal_state` and `payment_schedule::
derive_schedule_status` already established, just applied to a
five-figure aggregate instead of a single per-period status.

The one genuinely new query, `db::account_summary::period_ledger`, is
`payment_schedule::list_for_contract` with one addition: its
`payment_allocations` join is filtered to allocations whose own payment
was `received_on <= as_of`. Without that filter, this endpoint would just
be `payment_schedule::list_for_contract` again — the two queries look
almost identical, but they answer different questions. `payment_schedule`
always answers "what does this contract owe *right now*" (used by the
"Platby" page, which has no reason to ever ask about the past); this
endpoint answers "what did this contract owe *as of any given date*",
which requires excluding money that, as of that date, hadn't arrived yet
— even though it already exists in the database by the time the query
actually runs. Reusing `payment_schedule`'s own query here (rather than
adding the date filter) would silently make every historical snapshot
identical to "today", which defeats the entire point of the feature.

`db::account_summary::adjustments_net_minor` fetches a contract's
adjustments via the existing `adjustments::list_for_contract` and sums
them in Rust via `domain::adjustment::AdjustmentKind::signed_amount_minor`,
rather than a second SQL aggregate duplicating that sign rule — the kind
of small "two representations of the same fact must never drift"
decision this codebase generally resolves by picking one canonical home
(here, the existing Rust function) over a parallel SQL expression, since
an adjustment's own row count per contract is never large enough to make
the extra round trip worth avoiding.

## Bank statement import staging

PR 3.6 — `domain::bank_statement_import` (two pure, framework-free
parsers, `parse_abo` and `parse_fio_csv`), a new migration
(`bank_statement_imports`/`staged_payment_candidates`),
`db::bank_statement_imports`, three routes under `/bank-statement-
imports`, and a new "Bankovní výpisy" page on the frontend. See
CLAUDE.md's "Bank statement import staging" section for the full rule
set; the architectural points worth repeating here:

**Two new tables, deliberately not `payments`.** A staged candidate
hasn't been matched to a contract and might never be, so writing it
straight into the real payment ledger and "fixing it up later" would let
unverified data sit in a landlord's actual accounting, even briefly.
Staying in a separate, workspace-scoped staging table (never
contract-nested — one statement mixes every tenant's transactions at
once) means the ledger itself can never be at risk from an import. This
is the same boundary `payments.source`'s own migration comment had
already drawn for this exact PR, before this slice existed.

**The domain layer stays purely textual — no encoding, no I/O.**
`parse_abo`/`parse_fio_csv` both take an already-decoded Rust `String`
and return either a `ParsedStatement` or a specific, line-numbered
`ImportParseError`; neither function knows anything about file bytes,
`multipart/form-data`, or character encodings. The frontend is where the
one encoding-sensitive step actually happens: it reads the uploaded
`File` as an `ArrayBuffer` and decodes it with `TextDecoder`
(`'windows-1250'` for ABO, `'utf-8'` for Fio CSV) before ever calling the
API, so `POST /bank-statement-imports`'s `content` field is always plain
UTF-8 text by the time it reaches the Rust side. This keeps the parsing
logic testable with plain string fixtures (see the two parsers' own unit
tests) and keeps `domain` itself free of any encoding-conversion crate.

**Insert-then-update, not two round trips a caller could see
separately.** `db::bank_statement_imports::create` inserts the
`bank_statement_imports` summary row with every count at zero (trivially
satisfying its own `parsed_line_count = staged_count + duplicate_count +
skipped_count` check constraint), inserts every candidate via `ON
CONFLICT (workspace_id, source_identifier) DO NOTHING`, then updates all
four counts together once they're actually known — all inside one
transaction, so nothing outside that transaction can ever observe a
`bank_statement_imports` row whose own counts don't already add up.
Doing the count-computing insert first would require knowing
`staged_count` before the candidates exist yet, which isn't possible; the
zero-then-update shape sidesteps that without ever violating the
constraint mid-transaction.

**Deduplication is a database constraint doing real work, not a
`SELECT`-then-`INSERT` race.** `ON CONFLICT ... DO NOTHING` against
`staged_payment_candidates_source_identifier_unique` means two
concurrent imports of the same (or overlapping) statement can never both
insert the same real-world transaction, without this module ever needing
its own locking beyond the transaction Postgres already provides for a
single `INSERT` statement. `create` inserts candidates in a canonical
order (sorted by `source_identifier`, not file line order) specifically
so this stays true without a deadlock risk: two concurrent imports whose
candidates overlap always attempt to acquire the unique index's row
locks in the same relative order, rather than each new file's own,
possibly-opposite line order.

## What not to build yet

- No message queue, external job runner (e.g. Sidekiq-style), or cron
  system. The one exception is `api::scheduler`'s single in-process
  `tokio::spawn` daily sweep for the payment schedule (see "Payment
  schedule" above) — a concrete feature that needed exactly this and
  nothing more; do not generalize it into a task-queue abstraction for
  hypothetical future jobs (e.g. scheduled reminder emails) until one of
  those actually needs it.
- No caching layer — Postgres alone will comfortably serve this scale.
- No GraphQL — REST/JSON over `axum` is sufficient for a UI this small.
