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
  `Unit` (`property.rs`, `unit.rs`) are implemented (status/type enums,
  address/floor/area validation); `Tenant`, `RentalContract`, `Payment`,
  `MeterReading`, `Settlement`, and `Document` are still just the
  planned vocabulary in `.agents/domain-overview.md`.
- **`db`** implements persistence for `domain` types: the connection
  pool, a readiness check, and repository implementations as they're
  added (`properties.rs`, `units.rs`, alongside the auth-related
  repositories). Schema changes are SQL migration files applied via
  `sqlx-cli` (see `task db:migrate`/`db:revert`/`db:new`), not code in
  this crate. It depends on `domain` and `sqlx`, and is the only crate
  that knows SQL exists.
- **`api`** is the executable: HTTP routing (`axum`), request
  extraction/validation, response serialization, and wiring `db`
  repositories into handlers. It depends on `domain` and `db`. Its
  authentication code lives under `crates/api/src/auth/` (JWT
  issuing/validation, magic-link/refresh token generation and hashing,
  email delivery, the `AuthContext` extractor, cookie handling) — kept
  inside `api` rather than a separate crate since it's fundamentally an
  HTTP-layer concern (issuing tokens, setting cookies) even though it
  calls into `db` repositories. Property/unit routes live under
  `crates/api/src/properties/`. The crate also builds a second binary,
  `provision_user` (`crates/api/src/bin/provision_user.rs`), the only way
  to create an approved user — see "Authentication" below.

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

## What not to build yet

- No message queue, background job runner, or cron system until a
  concrete feature needs one (e.g. scheduled reminder emails).
- No caching layer — Postgres alone will comfortably serve this scale.
- No GraphQL — REST/JSON over `axum` is sufficient for a UI this small.
