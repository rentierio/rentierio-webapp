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
  db/       PostgreSQL access: connection pool, migrations, repositories
  api/      HTTP layer: routing, request/response types, wiring
migrations/ SQL migration files (managed via sqlx-cli)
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
  pool, migrations, and repository traits/implementations. It depends on
  `domain` and `sqlx`, and is the only crate that knows SQL exists.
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

Frontend approach is deliberately undecided in this foundation commit.
Reasonable options to evaluate when UI work starts: server-rendered HTML
via `askama`/`tera` templates (simplest, matches the "boring" principle),
or a small separate SPA if richer interactivity turns out to be needed.
Whichever is chosen, keep it out of `domain` and `db`.

## Configuration and deployment

- Configuration via environment variables (see `.env.example`), loaded
  with `dotenvy` in development.
- Single deployable binary (`api`) plus a PostgreSQL instance. Container
  image / deployment target to be decided when there's something to
  deploy.

## What not to build yet

- No message queue, background job runner, or cron system until a
  concrete feature needs one (e.g. scheduled reminder emails).
- No caching layer — Postgres alone will comfortably serve this scale.
- No GraphQL — REST/JSON over `axum` is sufficient for a UI this small.
