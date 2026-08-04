# CLAUDE.md

Repository-wide rules for AI coding agents (and humans) working on this
codebase. Read [`.agents/README.md`](./.agents/README.md) too — it indexes
project intent, architecture, domain model, and roadmap docs.

## Before making changes

- Inspect the existing Cargo workspace, crates, Taskfile, CI, and `.agents/`
  docs before adding anything — extend the existing foundation, don't
  rebuild it.
- Preserve the current workspace layout (`crates/domain`, `crates/db`,
  `crates/api`) unless there is a clear, documented reason to change it.
- Update documentation in the same change when architecture or workflows
  change. A stale doc misleads more than no doc.

## Environments

- Go Task (`Taskfile.yml`) is the standard workflow entry point. Do not add
  a Makefile or justfile.
- The Taskfile's `ENV` variable is `dev` (default), `staging`, or `prod` —
  nothing else. It maps to the Rust application's `APP_ENV`
  (`development`/`staging`/`production`) and to a `.env.<environment>` file.
  See the README for the full mapping table.
- `APP_ENV` is the only canonical runtime setting the Rust code reads for
  environment identity. Never rename it to `ENV`, never infer it from a
  hostname, domain, Cargo build profile, or Docker image — it must always
  come from an explicit, validated environment variable
  (`crates/api/src/config.rs`).
- Keep environment-specific behavior centralized in the configuration
  layer. Don't scatter `if production` checks through the codebase.
- Never commit real `.env.*` files or secrets — only the `.env.*.example`
  templates.
- If a task ever seems to target the wrong environment despite no `ENV=`
  argument, check for an ambient `ENV` shell variable (some shells, e.g.
  ksh, export one by default) — Go Task falls back to matching OS
  environment variables when no CLI `ENV=value` is given, so an exported
  `ENV` silently overrides the `dev` default. See the comment at the top
  of `Taskfile.yml`.

## Rust style

- Prefer simple, readable Rust over clever abstractions. Avoid unnecessary
  traits, generics, and macros. Prefer owned values over complex lifetime
  designs when the difference doesn't matter.
- No speculative abstractions: don't add repository traits, DI frameworks,
  or placeholder services for features that don't exist yet.
- Don't introduce a new dependency without a reason a reviewer could
  restate in one sentence.
- Keep `domain` free of I/O and framework dependencies; `db` is the only
  crate that knows SQL exists (see `.agents/architecture.md`).

## Database

- All schema changes go through an SQLx migration in `migrations/`
  (`task db:new -- <name>`). Never hand-edit an already-committed migration.
- The application never runs migrations automatically at startup. Staging
  and production migrations are explicit, separate deployment actions.
- `task db:migrate`/`task db:revert` against staging/production require
  either interactive confirmation (type `yes`) or `CONFIRM=yes` for
  non-interactive use (future CI/deployment automation) — see
  `Taskfile.yml`'s `db:migrate`/`db:revert` tasks for the exact guard.

## Testing and validation

- Add tests for new behavior. Prefer a real PostgreSQL instance
  (`task dev:up`, or a CI service container) over mocks for anything that
  touches the database.
- Before calling a change done: `task fmt-check`, `task lint`, `task test`,
  `task build` (equivalently, `task ci`). Do not claim a check passed
  unless you actually ran it — if the environment prevents running
  something, say so explicitly instead.

## Frontend

- Keep all frontend code under `frontend/`. It is a separate pnpm/Node
  toolchain, not a JavaScript monorepo — do not introduce Turborepo, Nx,
  multiple frontend packages, or move the Rust workspace to accommodate it.
- Use pnpm (see `frontend/package.json`'s `packageManager` field for the
  exact version) and commit `frontend/pnpm-lock.yaml`.
- Use React, Vite, and strict TypeScript. Use Tailwind CSS rather than
  another CSS framework. Use TanStack Router for routing and TanStack
  Query for server state.
- Do not add global client state (Redux, MobX, Zustand, or a hand-rolled
  equivalent) before a concrete need justifies it.
- Never put a secret in a `VITE_*` variable — all of them end up in the
  built JavaScript bundle in plain text.
- Keep the public layout (landing/login/register) and the application
  layout (`/app`) as separate components. Don't merge them into one
  conditional layout.
- User-facing frontend text is Czech. Code, identifiers, comments, tests,
  and technical documentation stay in English.
- Prefer semantic HTML and accessible components (labels, visible focus,
  keyboard operability) over ad-hoc `div`-based widgets.
- Test user-visible behavior (Vitest/React Testing Library for
  unit/component, Playwright for e2e against the real API and frontend),
  not implementation details.
- Update the committed screenshots under `docs/screenshots/` only for an
  intentional visual change, via `task frontend:screenshots`.
- Authentication (passwordless magic-link login, JWTs, refresh sessions,
  logout, `/app` route protection) is implemented — see the root
  `README.md`'s "Authentication" section and `.agents/architecture.md`.
  Do not reimplement or bypass it (e.g. no new unauthenticated way to
  reach `/app`, no client-side persistence of the access token).
- Do not fabricate business data (property/tenant/contract/payment
  counts) or imply a capability that isn't actually implemented yet; use
  neutral placeholders instead (e.g. "Zatím bez dat").

## Boundaries for this stage of the project

- Authentication exists, but no tenant-management business logic or
  business database tables yet — those land in later, focused PRs. There
  is still no public self-registration; `/register` remains a
  presentation-only placeholder, and every user is created via the
  `provision_user` administrative binary.
- No staging/production deployment configuration and no Caddy
  configuration in this repository; that belongs to a separate
  infrastructure repository. This includes serving the frontend's
  production build (`frontend/dist/`) — how that happens in staging/
  production is deferred to that repository.
