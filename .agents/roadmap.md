# Roadmap

Rough phases, in intended order. Each phase should land as its own set of
focused PRs, not one giant change. Update this file as phases complete or
priorities shift — a stale roadmap misleads more than no roadmap.

## Phase 0 — Foundation (done)

- Clean repository structure: Cargo workspace (`domain`, `db`, `api`),
  CI, `.agents/` docs, `.gitignore`, README.
- No business logic, no schema, no UI.

## Phase 0.5 — Application runtime and local development foundation (done)

- Three-environment configuration model (`ENV` in the Taskfile,
  canonical `APP_ENV` in the application), typed and validated in
  `crates/api/src/config.rs`.
- `Taskfile.yml` as the standard workflow entry point; `compose.dev.yml`
  for local PostgreSQL and Mailpit; a multi-stage `Dockerfile`.
- `/health` (liveness) and `/ready` (readiness against PostgreSQL),
  structured logging with request IDs, graceful shutdown.
- Staging and production prepared only as a configuration contract
  (`.env.staging.example`, `.env.production.example`) and safety rules —
  not deployed. No authentication, no frontend, no business schema.

## Phase 0.75 — Frontend foundation (done)

- React + TypeScript (strict) + Vite + Tailwind CSS frontend under
  `frontend/`, routed with TanStack Router (code-based) and using
  TanStack Query for server state.
- Public landing page, login and registration placeholders
  (presentation-only — no backend calls, no persistence, no session),
  and an `/app` application shell with a dashboard placeholder
  connected to the real `/health` endpoint via a Vite dev-server proxy.
- `/app` is its own top-level route (not nested under the public
  layout) so a future authentication PR can wrap it with a protection
  check without reorganizing routes. No route protection, no
  authentication, no business data yet.
- Vitest/React Testing Library unit/component tests and Playwright e2e
  smoke tests running against the real Rust API; reproducible PR
  screenshots (`task frontend:screenshots`).
- Frontend tasks wired into `Taskfile.yml` and CI (`task ci` plus a
  separate Playwright job). No production frontend serving — deferred
  to the infrastructure repository, same as staging/production Compose
  and Caddy configuration for the API.

## Phase 0.9 — Authentication (done)

- Passwordless email login as a complete vertical slice across the
  stack: PostgreSQL migrations (`users`, `workspaces`,
  `workspace_memberships`, `magic_link_tokens`, `sessions`), Rust API
  endpoints (magic-link request/verify, refresh, logout, current-user),
  email delivery through Mailpit in development, short-lived JWT access
  tokens, long-lived revocable refresh sessions (rotation + replay
  detection), logout, protected `/app` routes, and the real React login
  flow (replacing Phase 0.75's placeholder).
- Manually-provisioned users only — no public registration. The
  `provision_user` administrative binary (`task auth:provision-user`) is
  the only way to create an approved user, and it also creates that
  user's one workspace, laying the groundwork for workspace-scoped
  business data in later phases without a retrofit.
- A real end-to-end Playwright suite (`task auth:e2e`) exercises the full
  flow — including retrieving the actual email via Mailpit's HTTP API —
  against real PostgreSQL, Mailpit, the Rust API, and the Vite dev
  server; `#[ignore]`-gated Rust integration tests (`task
  test:integration`) cover the repository and mailer layers against real
  PostgreSQL/Mailpit. Both run in CI with service containers.
- Still no tenant-management business logic — this phase was only about
  who can access the application, not what they can do in it.

## Phase 1 — Core domain model

### Phase 1a — Properties and rentable units (done)

- `Property` and `Unit` (rentable unit — apartment/house/room/garage/
  commercial/other) domain types in `domain`, with authoritative
  validation (status, address, unit type, floor, area); the frontend's
  Zod schemas mirror these only for UX, never as the source of truth.
- PostgreSQL schema for `properties` and `units`, including a composite
  foreign key (`units(property_id, workspace_id) → properties(id,
  workspace_id)`) that enforces workspace isolation at the database
  level, not just in application code.
- REST endpoints to atomically create a property with its initial units,
  and to list/view/update/archive properties and units — all explicitly
  scoped to the authenticated workspace. Archival is the only
  "deletion": no physical delete, ever.
- A React property-creation wizard (basic info → address → unit count →
  per-unit configuration → review) plus properties list/detail/edit and
  unit add/edit pages, wired into `/app`.
- Still no `Tenant`, `RentalContract`, or any link between a unit and a
  person — see Phase 1b below and the "A rentable unit must never
  directly reference a current tenant" rule in `CLAUDE.md`.

### Phase 1b — People and rental contracts (done)

- `Person` (never a `Tenant` entity) and `RentalContract`/`ContractParty`
  domain types in `domain`: a person becomes a tenant only through
  `Person → ContractParty → RentalContract → Unit`, never a direct unit
  → tenant reference. Stored lifecycle status (`confirmed`/`cancelled`/
  `terminated`) is deliberately separate from the derived temporal state
  (`upcoming`/`active`/`ended`/`terminated`/`cancelled`), which is always
  computed from dates + "today", never stored.
- PostgreSQL schema/migrations for `persons`, `rental_contracts`, and
  `rental_contract_parties`, workspace-scoped via composite foreign
  keys, with a GiST exclusion constraint preventing two contracts from
  overlapping occupancy on the same unit. Money is stored as integer
  minor units, never floats.
- Archive interaction: a unit or property with a current-or-future
  rental contract cannot be archived; archiving a person never touches
  its contract history.
- REST endpoints for `/people` and `/rental-contracts` (full CRUD plus
  cancel/terminate lifecycle actions), with atomic transactional
  contract creation covering brand-new and existing people in one
  request.
- A React rental-contract wizard (unit → tenants → period → financial
  terms → review), people list/detail/add/edit pages, a unit detail
  page with derived occupancy, and contracts list/detail/edit pages
  with cancel/terminate dialogs, wired into `/app`.
- Still no `Payment`, deposit tracking, utility meters, or settlements —
  see Phase 2 onward.

## Phase 2 — Payments and arrears

- `Payment` domain type and persistence, linked to a contract/period.
- Logic to compute what's owed vs. paid as of a given date (arrears).
- API endpoints to record payments and view a tenant's/contract's payment
  history and current standing.

## Phase 3 — Utilities

- `UtilityMeter` and `MeterReading` domain types and persistence.
- Endpoints to register meters and record readings over time.
- Basic consumption-between-readings calculations.

## Phase 4 — Annual settlements

- `AnnualSettlement` domain type: reconcile advance utility payments
  against actual costs for a contract/year.
- Whatever supporting data entry (e.g. per-property utility invoices) is
  needed to compute actual costs — depends on answers from Phase 1's open
  questions about how utilities are billed to the landlord.
- Endpoints to generate/view a settlement for a tenant/year.

## Phase 5 — Documents

- `Document` domain type: metadata plus a reference to stored file
  content (local disk to start; object storage if/when that's justified).
- Attach documents to properties, apartments, tenants, contracts, or
  settlements.
- Endpoints to upload/list/download documents.

## Phase 6 — UI

- The frontend approach and application shell are already decided and
  built (Phase 0.75, `architecture.md`) — this phase extends them, it
  does not choose a stack from scratch.
- Build views covering the workflows above: manage properties/tenants/
  contracts, record payments and meter readings, view settlements,
  manage documents.

## Later / not yet scheduled

- Tenant self-service access (view own contract/payments, submit meter
  readings).
- Notifications/reminders (e.g. upcoming payment due, contract expiring).
- Authentication/authorization hardening beyond a single landlord user
  (only relevant once there's more than one user role in practice).

Do not start a later phase's work inside an earlier phase's PR just
because it's convenient — land phases in order so each stays reviewable
and the domain model has a chance to stabilize before more is built on
top of it.
