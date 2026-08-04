# Coding Guidelines

## General

- Run `task fmt-check`, `task lint`, and `task test` (or just `task ci`)
  before considering a change done — this is what CI runs. See the root
  `README.md`/`CLAUDE.md` for the full Taskfile workflow and the
  `ENV`/`APP_ENV` environment model; not repeated here.
- Keep `domain` free of I/O and framework dependencies (see
  `architecture.md`). If a type in `domain` needs `sqlx` or `axum` to
  compile, it's in the wrong crate.
- Prefer explicit, boring code over clever abstractions. This is a small
  system for a small number of users — do not add generic plugin
  systems, trait-heavy abstraction layers, or config knobs for
  requirements that don't exist yet.
- No speculative features. Build what the current task needs; don't add
  fields, endpoints, or tables "for later" unless asked.

## Error handling

- Use `thiserror` for typed errors in `domain` and `db` where callers
  might reasonably match on the error variant.
- Use `anyhow::Result` at the edges (`main`, top-level `axum` handlers)
  where the error just needs to be logged/reported, not matched on.
- Don't `unwrap()`/`expect()` on inputs that can come from a user or the
  database. `unwrap()` is fine for genuine invariants (e.g. a `const`
  regex that's known to compile) — comment why when it's not obvious.

## Database

- All schema changes go through a migration in `migrations/`, generated
  with `task db:new -- <name>` (wraps `sqlx migrate add`). Never hand-edit
  a migration that has already been applied/committed; add a new one.
  Migrations are never run automatically by the application — applying
  them (`task db:migrate`) is always an explicit, separate step.
- Use `sqlx::query`/`sqlx::query_as::<_, T>` (runtime-checked), not the
  `query!`/`query_as!` compile-time macros — this was a deliberate switch
  made during the authentication work: compile-time macros require a
  live, migrated database reachable at `cargo build` time (via
  `DATABASE_URL` or `.sqlx` offline data), which would force every
  contributor and CI job to stand up PostgreSQL just to compile. Runtime
  queries still get `sqlx`'s connection pooling, async execution, and
  `FromRow` mapping — they just aren't checked against the schema until
  they actually run, so repository tests (see Testing below) are what
  catches a real SQL mistake, not the build.
- Keep repository functions in `db` narrow and named after the domain
  operation they support (e.g. `find_active_contract_for_apartment`), not
  generic CRUD wrappers, so the call sites read like business operations.

## API layer

- Handlers should stay thin: parse/validate input, call into `db`/domain
  logic, map the result to a response. Business rules belong in `domain`,
  not inline in a handler.
- Model request/response types explicitly (`serde` structs) rather than
  exposing internal domain/database types directly over HTTP, so the
  wire format can evolve independently of storage.

## Testing

- `domain` logic should be unit-testable without a database — that's the
  point of keeping it framework-free.
- Repository (`db`) tests run against a real PostgreSQL instance (a local
  or CI-provisioned test database), not mocks — `sqlx` makes this cheap
  and it catches real SQL mistakes.
- Prefer a small number of meaningful tests over exhaustive coverage of
  trivial getters/setters.

## Commits and PRs

- Keep commits scoped to one logical change; write commit messages that
  explain *why*, not just *what*.
- Don't mix foundational/structural changes with business-logic changes
  in the same commit when avoidable.
