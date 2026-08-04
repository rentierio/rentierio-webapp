# Rentierio

Rentierio is a tenant management web application for a small independent
landlord, built to track properties, apartments, tenants, rental
contracts, payments, utility meter readings, annual utility settlements,
and related documents.

It's scoped for a small landlord's actual needs — around a dozen tenants
today — rather than a general-purpose multi-tenant SaaS product.

## Status

This repository currently contains the **application runtime and local
development foundation** plus a **React frontend foundation**: a Rust
workspace that builds and runs, a `/health` and `/ready` HTTP surface,
structured logging, a PostgreSQL connection pool, a Taskfile-driven
workflow for development, staging, and production configuration, and a
public landing page with placeholder login/registration pages and a
future authenticated application shell under `/app`. There is still no
authentication (the login/registration pages are presentation-only) and
no tenant-management business logic or schema. See
[`.agents/roadmap.md`](./.agents/roadmap.md) for what comes next.

## Technology stack

Backend:

- **Language**: Rust
- **Async runtime**: [Tokio](https://tokio.rs/)
- **HTTP framework**: [Axum](https://github.com/tokio-rs/axum)
- **Database**: PostgreSQL via [SQLx](https://github.com/launchbadge/sqlx)
  (async, compile-time-checked queries)
- **Serialization**: [Serde](https://serde.rs/)
- **Logging**: [`tracing`](https://github.com/tokio-rs/tracing)

Frontend (see the [Frontend](#frontend) section below and
[`.agents/architecture.md`](./.agents/architecture.md) for the rationale):

- **Language**: TypeScript (strict mode)
- **UI**: [React](https://react.dev/)
- **Build tool**: [Vite](https://vite.dev/)
- **Styling**: [Tailwind CSS](https://tailwindcss.com/)
- **Routing**: [TanStack Router](https://tanstack.com/router) (code-based)
- **Server state**: [TanStack Query](https://tanstack.com/query)
- **Testing**: [Vitest](https://vitest.dev/) + React Testing Library
  (unit/component), [Playwright](https://playwright.dev/) (e2e, Chromium)

## Repository structure

```
crates/
  domain/         framework-free business types and rules
  db/             PostgreSQL access: connection pool, readiness check
  api/            HTTP server (Axum): config, routing, entrypoint binary
migrations/       SQL migrations (SQLx)
frontend/         React/TypeScript/Vite frontend (see "Frontend" below)
docs/screenshots/ reproducible Playwright screenshots for PR review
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
- Node.js LTS (22.x) and [pnpm](https://pnpm.io/) for the frontend (see
  `frontend/package.json`'s `packageManager` field for the exact pinned
  pnpm version). Corepack (bundled with Node) can install that exact
  version automatically: `corepack enable`.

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
task dev:up          # start PostgreSQL and Mailpit (compose.dev.yml)
task db:migrate      # apply SQLx migrations
task run             # run the API
task frontend:install  # first time only
task frontend:dev    # run the Vite dev server, in another terminal
```

These use `ENV=dev` (`APP_ENV=development`) by default — no flags needed.
`task dev` runs the backend's part of this sequence (`dev:up`,
`db:migrate`, `run`) in one step; the frontend dev server is started
separately (see [Frontend](#frontend) below for why).

Local addresses:

- Frontend (Vite dev server): <http://127.0.0.1:3000>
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

## Frontend

`frontend/` is a React + TypeScript + Vite application — see the stack
list above. It is a separate toolchain (pnpm/Node) from the Rust
workspace, not a monorepo package manager or build orchestrator; the two
are wired together only through the Taskfile and, in development, Vite's
dev-server proxy.

### Route structure

```
/          Public landing page
/login     Login placeholder (presentation-only, no backend calls)
/register  Test-registration placeholder (presentation-only)
/app       Application dashboard placeholder
/*         Not-found page
```

`/`, `/login`, and `/register` share a public layout (header with
desktop/mobile navigation, footer). `/app` uses a separate application
layout (sidebar, mobile navigation, header) and is its own top-level
route — not nested under the public layout — so a future authentication
PR can wrap that one route with a protection check and cover every
current and future `/app/*` page without reorganizing anything. **No
route protection exists yet**; `/app` is reachable by anyone, same as
every other route, until that PR lands.

### API access and the `/api` proxy

The frontend never talks to a hardcoded backend hostname. It always
requests same-origin `/api/*` paths; in development, Vite's dev server
(`frontend/vite.config.ts`) proxies `/api/*` to the real Rust API at
`http://127.0.0.1:8080`, stripping the `/api` prefix (`/api/health` →
`/health`). A future infrastructure repository is expected to provide the
equivalent same-origin behavior in staging/production via a reverse
proxy — the Rust API itself is never changed just to suit the frontend.
The dashboard's health status uses this to call the real `/health`
endpoint (never `/ready` — that stays an operational signal, not a
user-facing one) through [TanStack Query](https://tanstack.com/query).

An optional `VITE_API_BASE_PATH` variable (default `/api`) can override
the path prefix. Like all `VITE_*` variables, it ends up in the built
JavaScript bundle in plain text — never put a secret in it.

### Local development, tests, and screenshots

```sh
task frontend:install      # install dependencies (pnpm, frozen lockfile)
task frontend:dev          # Vite dev server at http://127.0.0.1:3000
task frontend:typecheck    # tsc, no emit
task frontend:lint         # ESLint
task frontend:test         # Vitest (unit/component), once, not watch mode
task frontend:build        # production build → frontend/dist/
task frontend:e2e          # Playwright smoke tests (Chromium)
task frontend:screenshots  # regenerate docs/screenshots/pr-3/*.png
```

`frontend:e2e` and `frontend:screenshots` start both the real Rust API
and the real Vite dev server themselves (see
`frontend/playwright.config.ts`) — no mocked backend, and no PostgreSQL
needed, since they only depend on `/health`. Update the committed
screenshots only when a change is an intentional visual change; running
`task frontend:screenshots` regenerates all five from the current code.

### Current limitations (by design)

- No authentication, no working login/registration, no protected routes,
  no user accounts. The login and registration pages are a presentation
  foundation for a dedicated future authentication PR (passwordless email
  login, JWTs, refresh sessions, logout) — see
  [`.agents/roadmap.md`](./.agents/roadmap.md).
- No tenant-management business data or UI yet; the `/app` dashboard
  shows only neutral placeholders (e.g. "Zatím bez dat"), never
  fabricated counts.
- No production frontend serving in this repository. `task
  frontend:build` produces a standard static build in `frontend/dist/`
  (not committed); how that gets served in staging/production (Caddy, a
  static container, bundled into another deployment image) is deferred to
  the separate infrastructure repository.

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
