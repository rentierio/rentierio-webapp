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

As of this commit, the repository is a **clean foundation only**: a Rust
Cargo workspace that builds, lints, and runs a placeholder HTTP server with
a `/health` endpoint. No domain model, no database schema, and no business
logic exist yet. Do not assume any of that has been started — check the
crates directly rather than inferring from this document set.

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
