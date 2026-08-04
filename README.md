# Rentierio

Rentierio is a tenant management web application for a small independent
landlord, built to track properties, apartments, tenants, rental
contracts, payments, utility meter readings, annual utility settlements,
and related documents.

It's scoped for a small landlord's actual needs — around a dozen tenants
today — rather than a general-purpose multi-tenant SaaS product.

## Status

This repository currently contains only the **foundation**: a clean
project structure and a Rust workspace skeleton that builds and runs, with
no business logic, database schema, or UI implemented yet. See
[`.agents/roadmap.md`](./.agents/roadmap.md) for what comes next.

## Planned technology stack

- **Language**: Rust
- **Async runtime**: [Tokio](https://tokio.rs/)
- **HTTP framework**: [Axum](https://github.com/tokio-rs/axum)
- **Database**: PostgreSQL via [SQLx](https://github.com/launchbadge/sqlx)
  (async, compile-time-checked queries)
- **Serialization**: [Serde](https://serde.rs/)
- **Logging**: [`tracing`](https://github.com/tokio-rs/tracing)

Frontend approach is not yet decided — see
[`.agents/architecture.md`](./.agents/architecture.md).

## Repository structure

```
crates/
  domain/   framework-free business types and rules
  db/       PostgreSQL access: connection pool, migrations, repositories
  api/      HTTP server (Axum) — entrypoint binary
migrations/ SQL migrations (SQLx)
.agents/    project docs written for AI coding agents (and humans)
```

## Getting started

Requires a recent stable Rust toolchain ([rustup](https://rustup.rs/)) and
PostgreSQL for later phases (not required yet — nothing touches the
database at this stage).

```sh
cp .env.example .env
cargo build --workspace
cargo test --workspace
cargo run -p api
```

The API server starts on `0.0.0.0:8080` and exposes `GET /health` as a
smoke test.

## For AI coding agents

Read [`.agents/README.md`](./.agents/README.md) first — it indexes the
project's goals, architecture, domain model, coding guidelines, and
roadmap.

## License

Not yet decided; source is currently unlicensed for external use.
