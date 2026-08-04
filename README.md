# Rentierio

Rentierio is a tenant management web application for a small independent
landlord, built to track properties, apartments, tenants, rental
contracts, payments, utility meter readings, annual utility settlements,
and related documents.

It's scoped for a small landlord's actual needs — around a dozen tenants
today — rather than a general-purpose multi-tenant SaaS product.

## Status

This repository currently contains the **application runtime and local
development foundation**: a Rust workspace that builds and runs, a
`/health` and `/ready` HTTP surface, structured logging, a PostgreSQL
connection pool, and a Taskfile-driven workflow for development, staging,
and production configuration. There is still no authentication, no
frontend, and no tenant-management business logic or schema. See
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
  domain/         framework-free business types and rules
  db/             PostgreSQL access: connection pool, readiness check
  api/            HTTP server (Axum): config, routing, entrypoint binary
migrations/       SQL migrations (SQLx)
.agents/          project docs written for AI coding agents (and humans)
Taskfile.yml      standard workflow entry point (task run, task dev, ...)
compose.dev.yml   development-only PostgreSQL and Mailpit
Dockerfile        multi-stage build for the `api` binary
.env.*.example    configuration contract per environment
```

## Required developer tools

- Rust stable toolchain ([rustup](https://rustup.rs/)), with `rustfmt` and
  `clippy` components.
- [Docker](https://docs.docker.com/get-docker/) and Docker Compose (v2, the
  `docker compose` subcommand).
- [Go Task](https://taskfile.dev/installation/) — the standard workflow
  entry point for this repository (see `Taskfile.yml`); no Makefile or
  justfile is used.
- [SQLx CLI](https://github.com/launchbadge/sqlx/tree/main/sqlx-cli) for
  migrations: `cargo install sqlx-cli --no-default-features --features
  rustls,postgres`.

## Environment model

The application supports three environments: development, staging, and
production. Two related variables describe them:

| Taskfile `ENV` | Application `APP_ENV` | Local dotenv file    |
|----------------|------------------------|----------------------|
| `dev` (default) | `development`         | `.env.development`  |
| `staging`      | `staging`              | `.env.staging`       |
| `prod`         | `production`           | `.env.production`    |

- `ENV` is a short, Taskfile-only convenience switch (`dev`/`staging`/`prod`
  — nothing else). It defaults to `dev`, so ordinary commands
  (`task run`, `task db:migrate`, `task build`) target development without
  any extra flags. Alternative environments are always explicit:
  `task run ENV=staging`.
- `APP_ENV` (`development`/`staging`/`production`) is the canonical setting
  the Rust application itself reads. It is never inferred from a hostname,
  domain, Cargo build profile, or Docker image — only from an explicit,
  validated `APP_ENV` environment variable. Missing or unsupported values
  make the process refuse to start, with a clear error that never prints a
  variable's value.
- Configuration precedence (highest to lowest): explicit process
  environment variables, then values from the matching `.env.<environment>`
  file (loaded by the application itself via `dotenvy`), then safe code
  defaults — and only in development, only for non-sensitive fields.
  `DATABASE_URL` never has a default in any environment.
- Real `.env.development` / `.env.staging` / `.env.production` files are
  never committed (see `.gitignore`); only the three `.env.*.example`
  templates are. Staging and production are expected to receive their
  configuration as real environment variables from the deployment
  infrastructure — a local `.env.staging`/`.env.production` file is just an
  optional administrative convenience.

## Local development

```sh
cp .env.development.example .env.development
task dev:up       # start PostgreSQL and Mailpit (compose.dev.yml)
task db:migrate    # apply SQLx migrations
task run           # run the API
```

These use `ENV=dev` (`APP_ENV=development`) by default — no flags needed.
`task dev` runs the same sequence in one step.

Local addresses:

- API: <http://127.0.0.1:8080> (`/health`, `/ready`)
- PostgreSQL: `127.0.0.1:5432` (`tenant_dev` / `tenant_dev_password` /
  `tenant_dev` — matches `.env.development.example`)
- Mailpit SMTP: `127.0.0.1:1025`
- Mailpit web UI: <http://127.0.0.1:8025>

Other useful tasks: `task fmt`, `task lint`, `task test`, `task build`,
`task ci` (the same checks CI runs), `task dev:down`, `task dev:logs`,
`task db:revert`, `task db:new -- <name>`. Run `task --list-all` for the
full list with descriptions.

### Alternative environments

Staging and production are only ever selected explicitly:

```sh
task run ENV=staging
task build ENV=prod
task db:migrate ENV=staging
```

Database-mutating tasks (`db:migrate`, `db:revert`) against staging or
production require interactive confirmation, or `CONFIRM=yes` for
documented non-interactive use (future CI/deployment automation) — see
`CLAUDE.md`. `dev`, `dev:up`, `dev:down`, and `dev:logs` always target
development and fail clearly if asked to target anything else.

Staging and production are prepared here only as a **configuration
contract** (`.env.staging.example`, `.env.production.example`) plus safety
rules and this documentation — not deployed. Their Compose files, Caddy
configuration, and deployment automation live in a separate infrastructure
repository.

## Health and readiness

- `GET /health` — liveness. Confirms the HTTP process is running. Never
  queries PostgreSQL.
- `GET /ready` — readiness. Runs a short-timeout `SELECT 1` against
  PostgreSQL; returns `200` when reachable, `503` (with a generic JSON
  error body, never SQL/connection internals) otherwise.

## Docker image

```sh
docker build .
```

Multi-stage build producing a small runtime image that runs as a non-root
user. `APP_ENV` is never baked into the image — whatever runs the
container must always supply it explicitly.

Both base images (`rust:1-slim-bookworm`, `debian:bookworm-slim`) publish
AMD64 and ARM64 manifests. A multi-arch build/push uses `docker buildx`:

```sh
docker buildx build --platform linux/amd64,linux/arm64 -t rentierio-api .
```

Building for a foreign architecture this way compiles under QEMU emulation
and is noticeably slower than a native build — fine occasionally, but
prefer native per-arch runners for routine CI builds if that becomes a
bottleneck.

## For AI coding agents

Read [`.agents/README.md`](./.agents/README.md) first — it indexes the
project's goals, architecture, domain model, coding guidelines, and
roadmap.

## License

Not yet decided; source is currently unlicensed for external use.
