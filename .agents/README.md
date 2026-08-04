# `.agents/` — Notes for AI Coding Agents

This directory is written for AI agents (and humans) picking up work on
this repository. Read these files before making non-trivial changes.

| File | Purpose |
|---|---|
| [`project-overview.md`](./project-overview.md) | What this project is, who it's for, and what "done" looks like. |
| [`architecture.md`](./architecture.md) | The intended system shape: crates, layers, data flow, tech choices. |
| [`domain-overview.md`](./domain-overview.md) | The business domain: entities, relationships, and lifecycle. |
| [`coding-guidelines.md`](./coding-guidelines.md) | Conventions to follow when writing Rust in this repo. |
| [`roadmap.md`](./roadmap.md) | Planned phases of work, in order. |

## Current state

As of this commit, the repository has an **application runtime and local
development foundation**, a **React frontend foundation**, and
**passwordless magic-link authentication**: a Rust Cargo workspace that
builds, lints, and runs a real HTTP server with `/health` and `/ready`,
structured logging, typed configuration for three environments, a
PostgreSQL connection pool, a `users`/`workspaces`/`workspace_memberships`/
`magic_link_tokens`/`sessions` schema, and auth endpoints (magic-link
request/verify, refresh, logout, current-user). The frontend (under
`frontend/`) has a public landing page, a real login flow (email →
magic-link → verify → session), and an `/app` application shell that now
requires an authenticated session, with a dashboard connected to the real
`/health` endpoint. See the root [`README.md`](../README.md) for the
environment model, frontend stack, authentication flow, and local
development workflow, and [`CLAUDE.md`](../CLAUDE.md) for repository-wide
rules — this document set doesn't repeat either. There is still no
tenant-management business logic or business database tables (no
properties, tenants, contracts, payments), and no public self-registration
— users are only ever created via the `provision_user` administrative
binary. Do not assume anything beyond that has been started — check the
crates and `frontend/` directly rather than inferring from this document
set.

## How to use these docs

- Treat `domain-overview.md` as the source of truth for business concepts
  when naming types, tables, and modules — keep new code's vocabulary
  consistent with it.
- Treat `architecture.md` as the default layout for new code. Deviating
  from it (new crate, new dependency, new layer) is fine when justified,
  but update that file in the same change so it stays accurate.
- Update `roadmap.md` as phases complete or the plan changes. Stale
  roadmaps are worse than no roadmap.
- These documents describe intent, not a spec to implement literally.
  When a task's instructions conflict with something written here, the
  task instructions win — but flag the conflict so the docs can be fixed.
