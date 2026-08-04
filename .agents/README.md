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
development foundation** plus a **React frontend foundation**: a Rust
Cargo workspace that builds, lints, and runs a real HTTP server with
`/health` and `/ready`, structured logging, typed configuration for three
environments, a PostgreSQL connection pool, and (under `frontend/`) a
public landing page, presentation-only login/registration placeholders,
and an `/app` application shell with a dashboard connected to the real
`/health` endpoint. See the root [`README.md`](../README.md) for the
environment model, frontend stack, and local development workflow, and
[`CLAUDE.md`](../CLAUDE.md) for repository-wide rules — this document set
doesn't repeat either. No domain model, no database schema, and no real
authentication exist yet (no route protection, no sessions). Do not
assume anything beyond that has been started — check the crates and
`frontend/` directly rather than inferring from this document set.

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
