# Rentierio

Rentierio is a tenant management web application for a small independent
landlord, built to track properties, apartments, tenants, rental
contracts, payments, utility meter readings, annual utility settlements,
and related documents.

It's scoped for a small landlord's actual needs — around a dozen tenants
today — rather than a general-purpose multi-tenant SaaS product.

## Status

This repository currently contains the **application runtime and local
development foundation**, a **React frontend foundation**,
**passwordless magic-link authentication**, **property and rentable
unit management**, **people and rental contracts**, **recurring charges,
monthly obligations, and one-off adjustments**, a **security-deposit
ledger**, a **utility meter registry** (backend only), **manual
payment records**, an **automatic payment schedule**, a **payment
allocation engine**, a **manual allocation review/reallocation UI**, and
a **contract arrears/account-balance summary**: a Rust
workspace that builds and runs, a `/health`
and `/ready` HTTP surface, structured logging, a PostgreSQL connection
pool, a Taskfile-driven workflow for development, staging, and
production configuration, a public landing page, a working login flow
(magic-link email → verify → session), an authenticated `/app` shell, a
wizard to create properties with their rentable units, a wizard to
create rental contracts linking people to units, contract-level charge/
obligation/adjustment/deposit management, a contract-level manual
payment list and entry UI, and a workspace-wide "Platby" page that
derives each current contract's monthly paid/overdue/upcoming status
from a daily background sweep and lets a landlord confirm a month as
paid with one click. An ad-hoc payment is automatically allocated across
a contract's outstanding periods (oldest due date first, splitting
across periods if it overpays one); a landlord can manually correct that
allocation too, with every correction recorded in its own audit trail.
There are still no meter readings, no settlement, no
document data, and no public self-registration — see
[`Authentication`](#authentication),
[`Properties and units`](#properties-and-units), and
[`People and rental contracts`](#people-and-rental-contracts) below for
what exists, [`.agents/README.md`](./.agents/README.md) for the fuller
current-state summary, and [`.agents/roadmap.md`](./.agents/roadmap.md)
for what comes next.

## Technology stack

Backend:

- **Language**: Rust
- **Async runtime**: [Tokio](https://tokio.rs/)
- **HTTP framework**: [Axum](https://github.com/tokio-rs/axum)
- **Database**: PostgreSQL via [SQLx](https://github.com/launchbadge/sqlx)
  (async, runtime-checked queries — see
  [`.agents/coding-guidelines.md`](./.agents/coding-guidelines.md) for why)
- **Serialization**: [Serde](https://serde.rs/)
- **Logging**: [`tracing`](https://github.com/tokio-rs/tracing)
- **Authentication**: [`jsonwebtoken`](https://github.com/Keats/jsonwebtoken)
  (access tokens), [`lettre`](https://github.com/lettre/lettre) (magic-link
  email)

Frontend (see the [Frontend](#frontend) section below and
[`.agents/architecture.md`](./.agents/architecture.md) for the rationale):

- **Language**: TypeScript (strict mode)
- **UI**: [React](https://react.dev/)
- **Build tool**: [Vite](https://vite.dev/)
- **Styling**: [Tailwind CSS](https://tailwindcss.com/)
- **Routing**: [TanStack Router](https://tanstack.com/router) (code-based)
- **Server state**: [TanStack Query](https://tanstack.com/query)
- **Forms**: [React Hook Form](https://react-hook-form.com/) +
  [Zod](https://zod.dev/) (validation there is UX-only; the API is the
  authoritative validator)
- **Testing**: [Vitest](https://vitest.dev/) + React Testing Library
  (unit/component), [Playwright](https://playwright.dev/) (e2e, Chromium)

## Repository structure

```
crates/
  domain/         framework-free business types and rules
  db/             PostgreSQL access: connection pool, readiness check, repositories
  api/            HTTP server (Axum): config, routing, auth, entrypoint binary,
                  plus the provision_user administrative CLI binary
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

There is no public registration — provision an approved user before
logging in (see [Authentication](#authentication) below):

```sh
task auth:provision-user EMAIL=owner@example.com WORKSPACE_NAME="My rentals"
```

Local addresses:

- Frontend (Vite dev server): <http://127.0.0.1:3000>
- API: <http://127.0.0.1:8080> (`/health`, `/ready`)
- PostgreSQL: `127.0.0.1:5432` (`tenant_dev` / `tenant_dev_password` /
  `tenant_dev` — matches `.env.development.example`)
- Mailpit SMTP: `127.0.0.1:1025`
- Mailpit web UI: <http://127.0.0.1:8025>

Other useful tasks: `task fmt`, `task lint`, `task test`, `task build`,
`task ci` (the same checks CI runs), `task dev:down`, `task dev:logs`,
`task db:revert`, `task db:new -- <name>`, `task auth:provision-user`,
`task test:integration` (Rust tests requiring real PostgreSQL/Mailpit),
`task auth:e2e` (the full Playwright login flow — see
[Authentication](#authentication)), `task properties:test` and `task
properties:e2e` (backend and Playwright coverage for properties/units —
see [Properties and units](#properties-and-units)). Run `task
--list-all` for the full list with descriptions.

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

## Authentication

Passwordless magic-link login. There is no public registration — every
user is created via the `provision_user` administrative binary
(`task auth:provision-user EMAIL=... WORKSPACE_NAME=...`), which also
creates that user's one workspace.

Flow: a user requests a magic link with their email
(`POST /auth/magic-link/request`, always a generic response — this never
reveals whether the address is approved); if approved, an email with a
single-use, short-lived link is sent (via Mailpit in development, a real
relay in staging/production); visiting that link
(`POST /auth/magic-link/verify`) establishes a session: a short-lived
JWT access token (kept only in the frontend's memory — never
`localStorage`/`sessionStorage`, never survives a reload on its own) plus
a long-lived, revocable refresh session in an HttpOnly cookie. Reloading
the page silently re-establishes the access token via `POST
/auth/refresh`; the refresh token rotates on every use, and reusing an
already-rotated one revokes the session (replay detection). `POST
/auth/logout` revokes the refresh session; the `/app` route requires an
authenticated session and redirects to `/login` otherwise.

Every `/auth/*` endpoint is rate limited per client IP (see
`crates/api/src/rate_limit.rs`) to blunt automated credential-stuffing/
token-guessing traffic; this is keyed by the real TCP peer address, not a
client-supplied header, since no reverse proxy sits in front of this
service yet (see "Boundaries for this stage of the project" in
`CLAUDE.md`).

Local testing: `task dev:up` starts Mailpit alongside PostgreSQL — view
sent mail at <http://127.0.0.1:8025>. `task auth:e2e` runs the full
Playwright login flow against real PostgreSQL, Mailpit, the API, and the
Vite dev server, retrieving the actual email via Mailpit's HTTP API
rather than reading the token out of the database. `task test:integration`
runs the `#[ignore]`-gated Rust tests (repository tests, a real-SMTP
mailer test) that also need PostgreSQL/Mailpit.

## Properties and units

The first tenant-management domain slice: landlords manage **properties**
(a building or plot, with an address) and each property's **rentable
units** (apartment/house/room/garage/commercial/other — never called
"tenants"; a person will connect to a unit through a future rental
contract, not in this slice). Every property and unit is scoped to the
authenticated user's workspace; cross-workspace access returns `404`, and
the database itself enforces this via a composite foreign key
(`units(property_id, workspace_id) → properties(id, workspace_id)`), not
just application-level checks.

From `/app/properties`, a 5-step wizard creates a property together with
any number of initial units in one atomic transaction: basic info
(internal name, optional note) → address (defaults to Czechia) → how many
units, if any, to configure now → per-unit details (name, type, optional
floor and size) → review and save. Properties and units can later be
viewed, edited, and archived (never physically deleted) from the
property detail page; archiving a property with active units requires
an explicit confirmation to also archive them.

Local testing: `task properties:e2e` runs the full Playwright wizard
flow (creation, viewing, editing, adding/archiving units, and an
unauthenticated-redirect check) against real PostgreSQL, the API, and the
Vite dev server — same prerequisites as `auth:e2e`. `task
properties:test` runs the backend counterpart: domain validation tests,
the db crate's repository tests, and the api crate's HTTP-level
integration suite (the latter two need PostgreSQL — see `task
test:integration`).

## People and rental contracts

The second tenant-management domain slice: landlords manage **people**
(standalone contacts — name, contact details, date of birth, permanent
address) who become tenants only by being a **party** on a **rental
contract** for a unit. There is deliberately no `Tenant` entity and a
unit never references a person directly — a unit's "current tenant" (and
a person's "current unit") is always derived by looking at its active
contracts, never stored. A contract's stored lifecycle
(confirmed/cancelled/terminated) is separate from its derived temporal
state (upcoming/active/ended/terminated/cancelled), which is computed
fresh from dates and today's date on every read. Money (rent, deposit)
is always an integer count of minor units, never a float.

From a unit's detail page (or `/app/contracts/new`), a 5-step wizard
creates a rental contract: unit → tenants (existing people and/or
brand-new people entered inline, with exactly one marked as the primary
contact) → period (start date, optional end date — `None` means an
indefinite contract) → financial terms (monthly rent, deposit, payment
due day) → review and save, all in one atomic transaction. Two contracts
on the same unit can never overlap (enforced by a PostgreSQL exclusion
constraint). A confirmed contract can later be edited (period/financial
terms only — parties and unit stay fixed), cancelled (for a tenancy that
never took effect), or terminated early (preserving the originally
planned end date in history). A unit or property with a current-or-future
rental contract cannot be archived; archiving a person never touches
their contract history.

Local testing: `task contracts:e2e` runs the full Playwright wizard flow
(new and existing tenants, derived occupancy, cancel/terminate, overlap
rejection and adjacency, archived-person exclusion from the tenant
selector, mobile usability, and an unauthenticated-redirect check)
against real PostgreSQL, the API, and the Vite dev server — same
prerequisites as `auth:e2e`. `task contracts:test` runs the backend
counterpart: domain validation/derivation tests, the db crate's
repository tests, and the api crate's HTTP-level integration suite
(covers both `/people` and `/rental-contracts`; the latter two need
PostgreSQL — see `task test:integration`).

## Frontend

`frontend/` is a React + TypeScript + Vite application — see the stack
list above. It is a separate toolchain (pnpm/Node) from the Rust
workspace, not a monorepo package manager or build orchestrator; the two
are wired together only through the Taskfile and, in development, Vite's
dev-server proxy.

### Route structure

```
/                                      Public landing page
/login                                 Real login form (requests a magic link)
/login/check-email                     Generic "check your email" confirmation
/auth/verify                           Verifies the magic-link token, establishes a session
/register                              Test-access placeholder (still presentation-only)
/app                                   Authenticated application dashboard
/app/properties                        Properties list
/app/properties/new                    Property creation wizard
/app/properties/:propertyId            Property detail (units, archive)
/app/properties/:propertyId/edit       Edit property
/app/properties/:propertyId/units/new  Add a unit to a property
/app/units/:unitId                     Unit detail (derived occupancy, contract history)
/app/units/:unitId/edit                Edit a unit
/app/units/:unitId/contracts/new       Rental-contract wizard, pre-scoped to this unit
/app/people                            People list
/app/people/new                        Add a person
/app/people/:personId                  Person detail (contact info, contract history)
/app/people/:personId/edit             Edit a person
/app/contracts                         Rental contracts list
/app/contracts/new                     Rental-contract wizard (unit chosen in-wizard)
/app/contracts/:contractId             Contract detail (cancel/terminate)
/app/contracts/:contractId/edit        Edit a confirmed contract's terms
/*                                     Not-found page
```

`/`, `/login`, `/login/check-email`, `/auth/verify`, and `/register`
share a public layout (header with desktop/mobile navigation, footer).
`/app` uses a separate application layout (sidebar, mobile navigation, a
header showing the current user/workspace/role and a logout action) and
is its own top-level route — not nested under the public layout — so
this single route wraps every current and future `/app/*` page with one
protection check. **`/app` now requires an authenticated session** and
redirects to `/login` otherwise; `/register` remains presentation-only
(no public self-registration exists — see
[Authentication](#authentication)).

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
task frontend:screenshots  # regenerate docs/screenshots/pr-5/*.png and pr-6/*.png
task auth:e2e              # full Playwright login flow (see Authentication)
task properties:e2e        # full Playwright property/unit wizard flow
task contracts:e2e         # full Playwright people/rental-contract wizard flow
```

`frontend:e2e` starts both the real Rust API and the real Vite dev server
itself (see `frontend/playwright.config.ts`) — no mocked backend, and no
PostgreSQL needed, since its tests only depend on `/health`.
`frontend:screenshots` does the same, but its authenticated-dashboard
shots provision a real user and log in via Mailpit, so it additionally
needs PostgreSQL and Mailpit running (`task dev:up`) with migrations
applied (`task db:migrate`) — same prerequisites as `auth:e2e`. Update
the committed screenshots only when a change is an intentional visual
change.

### Current limitations (by design)

- Bank statement import (ABO/GPC and Fio banka CSV) parses an uploaded
  file into staged payment candidates only — there is still no automatic
  matching of a candidate to a contract, no meter readings/consumption,
  no settlement, and no document data or UI yet — see
  [`.agents/README.md`](./.agents/README.md) for exactly what
  has shipped so far ([Properties and units](#properties-and-units) and
  [People and rental contracts](#people-and-rental-contracts) below cover
  the first two slices in this README specifically). Rent prescriptions,
  service advances, deposits actually received/returned, contract PDFs/
  amendments/signatures, key handover, and tenant invitations/accounts
  are all still out of scope. The `/app` dashboard still shows only
  neutral placeholders (e.g. "Zatím bez dat") for anything beyond that,
  never fabricated counts.
- No public self-registration; `/register` remains a presentation-only
  placeholder. Every user is created via the `provision_user`
  administrative binary — see [Authentication](#authentication).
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
