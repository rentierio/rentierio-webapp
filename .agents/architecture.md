# Architecture Vision

## Guiding principles

- **Small system, boring architecture.** ~12 tenants means a single
  binary talking to a single PostgreSQL database is more than enough.
  Resist the urge to introduce queues, caches, or service boundaries
  before there is a real reason for them.
- **Domain logic stays free of framework code.** Business rules should be
  testable without an HTTP server or a database connection.
- **Compile-time checks over runtime surprises.** Prefer Rust's type
  system and `sqlx`'s compile-time-checked queries over stringly-typed or
  reflection-heavy patterns.

## Workspace layout

A Cargo workspace with one crate per layer:

```
crates/
  domain/   framework-free business types and rules (no I/O)
  db/       PostgreSQL access: connection pool, readiness check, repositories
  api/      HTTP layer: config, routing, request/response types, wiring
migrations/ SQL migration files (applied via sqlx-cli/Taskfile, never
            automatically by the application)
```

This is intentionally similar to a classic "ports and adapters" /
hexagonal layout, kept as flat as it can be while still separating
concerns:

- **`domain`** defines entities (e.g. `Property`, `Apartment`, `Tenant`,
  `Contract`, `Payment`, `MeterReading`, `Settlement`, `Document`) and the
  business rules that operate on them (e.g. "a contract's end date must
  not precede its start date", "an annual settlement nets advance
  payments against actual utility costs"). It depends on nothing beyond
  general-purpose crates (`serde`, `chrono`, `uuid`, `thiserror`) — no
  `axum`, no `sqlx`.
- **`db`** implements persistence for `domain` types: the connection
  pool, a readiness check, and repository implementations as they're
  added. Schema changes are SQL migration files applied via `sqlx-cli`
  (see `task db:migrate`/`db:revert`/`db:new`), not code in this crate.
  It depends on `domain` and `sqlx`, and is the only crate that knows SQL
  exists.
- **`api`** is the executable: HTTP routing (`axum`), request
  extraction/validation, response serialization, and wiring `db`
  repositories into handlers. It depends on `domain` and `db`.

Dependencies flow one way: `api` → `db` → `domain`. `domain` never
depends on the layers above it.

As the domain grows, prefer splitting `domain` and `db` into internal
modules (`domain::contracts`, `domain::payments`, ...) over splitting
into more crates — extra crates should earn their keep (e.g. a
genuinely separable subsystem, or a real need to reuse `domain` from a
second binary).

## Planned technology stack

- **Language**: Rust (stable toolchain).
- **Async runtime**: `tokio`.
- **HTTP framework**: `axum`.
- **Database**: PostgreSQL, accessed via `sqlx` (compile-time-checked
  queries, async, no ORM abstraction layer to fight).
- **Migrations**: `sqlx-cli` / `sqlx::migrate!`, SQL files in
  `migrations/`.
- **Serialization**: `serde` / `serde_json`.
- **Error handling**: `thiserror` for typed domain/library errors,
  `anyhow` at the edges (`main`, top-level handlers) where a typed error
  isn't worth the ceremony.
- **Logging/tracing**: `tracing` + `tracing-subscriber`.
- **Testing**: built-in `cargo test`, `sqlx`'s test fixtures for
  repository tests against a real (test) Postgres instance.

## Frontend

The frontend approach is now decided: a separate single-page application
under `frontend/` — React, TypeScript (strict), Vite, Tailwind CSS,
TanStack Router (code-based routing — simpler than file-based for the
small number of routes this foundation has), and TanStack Query for
server state. It is its own pnpm/Node toolchain, not a package inside a
JavaScript monorepo, and it depends on nothing in `crates/` — the two
sides only meet at the HTTP boundary.

- **Public site vs. application shell**: a pathless public layout route
  wraps the landing page and the login/registration placeholders; `/app`
  is a separate top-level layout route (sidebar, mobile nav, header) so a
  future authentication PR can wrap that one route with a protection
  check and cover every current and future `/app/*` page without
  reorganizing the public routes.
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
- Single deployable binary (`api`) plus a PostgreSQL instance, built via
  the root `Dockerfile`. Staging/production Compose and reverse-proxy
  (Caddy) configuration — for both the API and, eventually, the frontend's
  static build — live in a separate infrastructure repository, not here;
  this repository only builds the API's image.

## What not to build yet

- No message queue, background job runner, or cron system until a
  concrete feature needs one (e.g. scheduled reminder emails).
- No caching layer — Postgres alone will comfortably serve this scale.
- No GraphQL — REST/JSON over `axum` is sufficient for a UI this small.
