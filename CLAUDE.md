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

## Properties and units

The first tenant-management domain slice (`.agents/roadmap.md`'s Phase
1a) — see `.agents/domain-overview.md` for the full entity model. Rules
from this slice apply to all future work in this area, not just its
initial implementation:

- A rentable unit must never directly reference a current tenant. A
  person connects to a unit through Person → Contract Party → Rental
  Contract → Unit, not a foreign key on the unit itself — this stays
  true now that `Person` and `RentalContract` have landed (Phase 1b). A
  unit's "current tenant" is always derived by querying active
  contracts, never stored on the unit. `GET /properties/:id` is the first
  concrete implementation of this: `db::rental_contracts::
  list_current_tenants_for_units` derives each unit's current tenant the
  same way `list_current_units_for_persons` derives occupancy, and
  `properties::routes::build_property_detail` merges the result into each
  `UnitSummary.currentTenant` — never persisted on `units`.
- Every property and unit query must constrain the authenticated
  workspace ID explicitly in the SQL (never `WHERE id = $1` alone).
  Cross-workspace access must return 404, never 403 — matching the
  database-level guarantee from the `units(property_id, workspace_id) →
  properties(id, workspace_id)` composite foreign key.
- Properties and units are archived, never physically deleted. Statuses
  and unit types are string-backed enums with stable English identifiers
  in backend/DB; Czech labels exist only in the frontend.
- A unit or property with a current-or-future rental contract cannot be
  archived (see "People and rental contracts" below) — the archive
  handlers must keep checking this, not just at the moment that check
  was added.

## People and rental contracts

The second tenant-management domain slice (`.agents/roadmap.md`'s Phase
1b) — see `.agents/domain-overview.md` for the full entity model. Rules
from this slice apply to all future work in this area, not just its
initial implementation:

- There is no `Tenant` entity, ever. A `Person` is a standalone
  workspace contact; it becomes a tenant only by being a `ContractParty`
  on a `RentalContract` for a unit. Do not add a `Tenant` type, table, or
  API resource — extend `Person`/`ContractParty` instead.
- A rental contract's stored lifecycle (`confirmed`/`cancelled`/
  `terminated`) and its user-facing temporal state
  (`upcoming`/`active`/`ended`/`terminated`/`cancelled`) are different
  things. Only the lifecycle is ever stored or changed by an explicit
  action; the temporal state is always derived from the lifecycle plus
  dates and "today" on every read (see
  `domain::rental_contract::derive_temporal_state`) — never add a
  scheduled job or trigger to keep a stored "current state" in sync with
  the calendar.
- Two rental contracts must never overlap on the same unit. This is
  enforced by a PostgreSQL exclusion constraint
  (`rental_contracts_no_overlapping_occupancy`), not only application
  code — do not remove or weaken it when touching contract creation/
  update.
- Money (rent, deposit, any future monetary amount) is always an integer
  count of minor units (`i64`/`BIGINT`), never a floating-point type, in
  the domain, the database, or the frontend. The frontend's only
  conversion points are `frontend/src/lib/money.ts`'s
  `parseMoneyToMinor`/`formatMinorAsMoney` — do not add a second
  ad-hoc conversion elsewhere.
- Archiving a person never touches its rental-contract history —
  archiving only removes it from the active new-contract selector, the
  same "archived, never deleted" rule as properties/units.
- **Once confirmed (signed), a contract cannot be edited at all — there is
  no `PATCH /rental-contracts/:contract_id` route, full stop.** A signed
  contract is a document; any change to what was agreed must go through a
  future amendment (dodatek), not a silent rewrite of the original. This
  is deliberately not scoped down to "only the locked fields" — the
  landlord asked for the entire edit capability removed, including
  `contractNumber`/`startsOn`/`requiredDepositAmountMinor`/`note`, which
  an earlier version of this rule still allowed as "metadata". There is
  no `ContractEditPage`/`ContractTermsForm` anywhere in this codebase
  anymore, and no `ContractInput`-shaped edit DTO on the Rust side — do
  not resurrect a narrower version of either. (The frontend's own
  `ContractInput`/`CreateContractRequest` types in
  `frontend/src/api/rentalContracts.ts` still exist, but only for
  *creating* a contract — a fundamentally different, still-supported
  operation from editing an already-signed one.) A landlord who needs to
  fix a typo in one of those fields
  before a contract is actually signed will get a dedicated editor once a
  "not yet signed" contract status exists — planned for a future
  Dokumenty-tab contract editor (`ContractDocumentsTab`, currently a
  placeholder) — not a return of this endpoint, which only ever served
  already-signed contracts. `monthlyRentAmountMinor`/`endsOn`/
  `paymentDueDay` specifically get their own narrower story below, since
  those need to be *proposable* even on an already-signed contract (an
  amendment starts from a real, signed document); `currencyCode` has no
  editing story at all now that `update` is gone.
  - **None of the three fields has an existing versioning mechanism that
    already covers this**, so each gets a narrow, single-slot **pending
    change** directly on the contract row
    (`pending_ends_on_is_set`/`pending_ends_on`/
    `pending_ends_on_proposed_at`; `pending_payment_due_day`/
    `pending_payment_due_day_proposed_at` using `pending_payment_due_day
    IS NOT NULL` as its own presence signal; and
    `pending_monthly_rent_amount_minor`/
    `pending_monthly_rent_amount_minor_proposed_at` the same way) — not a
    history/list table: a contract only ever has one live proposal per
    field at a time. There is deliberately no `note`/reason column on any
    of the three — an earlier version of this feature required one, but
    the landlord found typing a reason just to propose a change to be
    unwanted friction, so the columns were dropped outright rather than
    left as an always-empty field (CLAUDE.md's own "no speculative
    fields" rule applies just as much to a field nobody will ever fill in
    as to one that was never built). Proposing a new value replaces
    whatever was already pending, via `db::rental_contracts::
    propose_ends_on_change`/`propose_payment_due_day_change`/
    `propose_monthly_rent_amount_change` (each behind
    `domain::rental_contract::validate_proposed_ends_on_change`/
    `validate_proposed_payment_due_day_change`/
    `validate_proposed_monthly_rent_amount_change`, rejecting a value
    identical to the contract's current one — a proposal that changes
    nothing is meaningless) — exposed as `POST`/`DELETE
    /rental-contracts/:contract_id/pending-ends-on-change`,
    `.../pending-payment-due-day-change`, and
    `.../pending-monthly-rent-amount-change`. Only a `confirmed` contract
    can have a pending change proposed or cancelled
    (`ProposeTermChangeError`/`CancelTermChangeError::InvalidTransition`
    otherwise) — a cancelled/terminated contract is closed history and
    can never receive one, the same status check every other financial
    mutation on a contract (charges, adjustments, deposit transactions)
    already makes.
  - **The rent pending change is deliberately independent of the
    `rent`-category recurring charge** (see "Recurring charges" below),
    which remains the sole mechanism actually pricing what's billed —
    already versioned, already shows up in the Poplatky tab's "Historie
    změn" with its own planned-edit/cancel support, and unaffected by
    this mechanism in any way. `pending_monthly_rent_amount_minor` only
    ever records a landlord's declared intent for the next amendment,
    exactly like the other two fields, and never feeds into billing on
    its own — changing what's actually charged going forward still goes
    exclusively through "Změnit" on the `rent` charge row in Poplatky.
  - **Unlike a recurring charge's planned-edit, nothing here is
    date-gated or auto-applies.** A proposal isn't real — it never
    touches the contract's own `starts_on`/`ends_on`/`payment_due_day`/
    `monthly_rent_amount_minor` columns, and `monthly_obligations` (which
    reads the real values) is completely unaffected by one existing. It
    just sits there, editable or cancelable indefinitely **while the
    contract stays `confirmed`**, until a **future, not-yet-built PR**
    implements generating an amendment from the pending rent-charge
    version(s) plus these three pending changes — that PR is explicitly
    out of scope here; this slice only tracks and displays the proposals
    and blocks the direct-edit bypass. `db::rental_contracts::cancel`/
    `terminate` both clear all three pending slots in the same update as
    their own status change — proposing or cancelling a pending change is
    only ever allowed on a `confirmed` contract, so without this a
    proposal against a since-cancelled/terminated contract would be
    stranded forever with no way to dismiss it, the same "closed history
    can't still owe/hold something live" rule already applied to
    obligations and adjustments below.
  - The Přehled tab's "Podmínky smlouvy" card
    (`ContractTermsCard.tsx`) is where a pending change lives in the UI —
    the card has no other editing affordance at all now (see above): the
    "Doba nájmu"/"Smluvní měsíční nájemné"/"Den splatnosti" rows each show
    an amber preview (mirroring `ChargesSummaryCard`'s own "scheduled
    change" treatment) with the proposed value, plus "Upravit"/"Zrušit"
    text links; with nothing pending, a plain "Navrhnout změnu" link opens
    the matching dialog (`ProposeEndsOnChangeDialog.tsx`/
    `ProposeMonthlyRentAmountChangeDialog.tsx`/
    `ProposePaymentDueDayChangeDialog.tsx`) to propose one. These actions
    only show for a `confirmed` contract.
- Out of scope for this slice, do not build speculatively: rent
  prescriptions/indexation, service advances, tracking whether a deposit
  was actually received or returned, contract PDFs/amendments/
  signatures, key handover, tenant self-service invitations/accounts,
  reminders, and audit-log infrastructure. These land in later, focused
  PRs — see `.agents/roadmap.md`.

## Recurring charges

The third tenant-management domain slice (`.agents/roadmap.md`'s Phase
2, PRs 2.1-2.2) — see `.agents/domain-overview.md` for the full entity
model. Rules from this slice apply to all future work in this area, not
just its initial implementation:

- A recurring charge is a versioned, effective-dated term
  (`domain::recurring_charge::ValidatedRecurringCharge`) linked to a
  rental contract, never to a unit or a person directly — the same
  `contract_id`-only linkage every other financial term on a tenancy
  uses.
- **Single source of truth for base rent**: `rental_contracts
  .monthly_rent_amount_minor` remains the contractual rent as agreed at
  signing — a historical term of the contract, never rewritten when
  rent later changes, exactly like `required_deposit_amount_minor`. For
  any given date, the `rent`-category recurring charge version
  effective on that date (see `domain::recurring_charge::is_effective_on`)
  is the single source of truth for what rent is actually due. A rent
  change is always a new `rent` charge version with its own
  `valid_from`/`valid_to`, never a mutation of the contract row or of an
  already-closed version. Any later code that needs "the current
  monthly rent" (the monthly-obligation engine, settlements,
  dashboards) must read the effective `rent` charge for that date, and
  fall back to the contract's own field whenever *no* `rent` charge is
  effective on that specific date — whether the contract has none at
  all yet, its first version starts later, or a gap exists between two
  versions.
- `ChargeCategory::Custom` is the only category that carries a free-text
  label (`custom_label`); every other category is already a stable,
  named concept and must not carry one — enforced both in
  `domain::recurring_charge::validate_new_recurring_charge` and by the
  `recurring_charges_custom_label_matches_category` database check
  constraint.
- **A charge version is never overwritten in place.** Changing an
  existing charge's terms going forward always closes the currently
  open version (`valid_to IS NULL`) and inserts a new one with the same
  identity (`contract_id`/category/`custom_label`) — exposed as the
  explicit `POST .../:charge_id/supersede` action
  (`db::recurring_charges::supersede`), never a `PATCH`. Ending a charge
  with no replacement is the separate `POST .../:charge_id/end` action
  (`db::recurring_charges::end`). Both require the target version to
  still be open; acting on an already-closed one is rejected
  (`InvalidTransition`), not silently accepted.
- **Non-overlapping effective periods for two versions of "the same
  charge" (same contract, category, and custom label) is a PostgreSQL
  exclusion constraint** (`recurring_charges_no_overlapping_effective_
  period`), not only an application-level check — do not remove or
  weaken it when touching charge creation/supersession. Different
  categories, and different `custom_label`s within `custom`, are
  independent definitions and may freely overlap. `custom_label`
  matching is case-insensitive (`lower(custom_label)`) so `"Parking"`
  and `"parking"` are the same definition, not two independent ones
  that could double-charge the same thing.
- **A cancelled contract can never receive a new charge.** Cancellation
  means the tenancy never started (see `rental_contracts::cancel`'s doc
  comment), so it can never owe rent or any other charge either —
  both `db::recurring_charges::create` *and* `supersede` (which also
  inserts a brand-new row) lock and check the contract's status before
  inserting, not just its existence via the foreign key. `end` is
  exempt: it only closes an existing version and never creates a new
  one, so it remains allowed regardless of contract status (e.g.
  closing out a charge that predates a since-cancelled contract). A
  `confirmed` or `terminated` contract can still receive new charges via
  `create`/`supersede`, including one backfilled for the period before
  termination.
- **A charge's `currencyCode` must match its contract's.** Every other
  financial term on a tenancy (rent, deposit) already shares one
  currency; `create` and `supersede` both validate this against the
  contract row locked in their own transaction
  (`domain::recurring_charge::validate_charge_currency_matches_contract`),
  so a charge can never introduce a second currency for later phases
  (obligations, settlements) to reconcile.
- **A charge's `validFrom` cannot be before its contract's own
  `startsOn`.** A charge cannot take effect before the tenancy it
  belongs to has begun
  (`domain::recurring_charge::validate_new_charge_starts_on_or_after_contract`,
  checked only on `create` — a superseding version's `validFrom` is
  already constrained to be after the version it replaces, which was
  itself already on or after the contract's `startsOn`). The *upper*
  bound (the contract's `endsOn`/`terminatedOn`) is deliberately left
  unbounded for now — see `.agents/roadmap.md`'s PR 2.4.
- **Billing periods: a charge's rate never changes partway through a
  period.** A billing period is one calendar month, starting on the same
  day-of-month as the contract's own `starts_on` (clamped to a shorter
  month's last day, exactly the same clamping
  `monthly_obligation::clamp_due_day` already does for `due_day`, just
  anchored to the contract's start day instead —
  `domain::recurring_charge::period_start_in_month`/`is_period_start`).
  Every new write enforces this: `valid_from` must be a period start
  (`validate_valid_from_is_period_start`) and `valid_to`, when set, must be
  a period end — the day before the next period's start
  (`validate_valid_to_is_period_end`) — checked on `create` (both fields),
  `supersede` (both, on the new version), and `end` (`ending_valid_to`
  only). **Existing rows written before this rule existed are deliberately
  left as-is** — no migration, no backfill; the UI just displays whatever
  date they actually have. The frontend mirrors this in
  `lib/billingPeriods.ts` (`isPeriodStart`/`periodEndFor`/
  `periodStartContaining`/`nextPeriodStart`/`periodStartsFrom`) — kept in
  sync with the domain functions if either changes — and the create/
  supersede/end dialogs offer a `<select>` of period options instead of a
  free date, so a user cannot even attempt a misaligned date through the
  UI (the equivalent server-side rejection codes, `not_period_start`/
  `not_period_end`, exist as defense-in-depth for any other path).
- The contract-level charge management UI
  (`frontend/src/components/recurringCharges/`, wired into the Poplatky tab
  as `ContractChargesTab`/`RecurringChargesSection`, and summarized
  read-only on the Přehled tab as `ChargesSummaryCard`) never shows a
  currency field on the create/edit forms — a charge's currency is always
  the contract's own (`validate_charge_currency_matches_contract` leaves no
  other valid choice), so the frontend sends it automatically instead of
  asking the user to pick a value that could only ever be wrong. The
  Poplatky tab's own current-charges table shows one row per charge
  definition that has a version genuinely effective *today*
  (`RecurringChargesSection.tsx` filters `chargeCategoryOptions.ts`'s
  `groupChargesByDefinition` groups directly via `lib/date.ts`'s
  `isEffectiveOnDate`, the frontend mirror of
  `domain::recurring_charge::is_effective_on`) with plain text-link
  actions — a fully-ended definition with no successor, a brand-new
  definition that hasn't started yet, and a definition whose only change
  is still scheduled all stay out of this table entirely until their own
  `validFrom` actually arrives, even though "Změnit"/"Ukončit" on an
  already-listed row still act on the definition's currently *open*
  version regardless of its own date (unchanged — those actions must
  target the row the backend's `/supersede`/`/end` would actually affect).
  A single merged **"Historie změn" change log** (`lib/chargeChangeLog.ts`'s
  `buildChargeChangeLog`) replaces what used to be a per-charge "Zobrazit
  historii" disclosure — one entry per billing period in which *any*
  charge changed, newest first, the oldest always being the contract's own
  "Zahájení nájmu", split at a "Dnes …" divider into planned (not yet
  effective) and already-effective halves (see the planned-edit exception
  below) — this is where a not-yet-effective charge's own existence is
  still visible, even though it no longer gets a row in the table above.
  A log entry's own total, and the Poplatky tab's own header caption
  ("Platné od …") and table footer, are all computed strictly as of a
  given date (`chargeChangeLog.ts`'s `computeChargeTotalMinorOnDate`) — so
  they can never disagree with each other or with what the table itself
  lists. This is deliberately **not** the same function as
  `lib/chargeTotals.ts`'s `computeCurrentChargeTotals`, which always
  prefers a definition's *open* version regardless of the probed date —
  still used, on purpose, by the contract header banner and
  `ChargesSummaryCard` on the Přehled tab, both of which intentionally
  preview a scheduled-but-not-yet-effective replacement ahead of time
  (`ChargesSummaryCard`'s own amber "od <date>" row) rather than waiting
  for it to take effect like the Poplatky tab now does — reusing the
  Poplatky tab's strict "today" semantics there would hide a change the
  landlord already knows is coming. The "Historie změn" heading sits
  outside its own bordered table, exactly like "Poplatky" sits outside
  the current-charges table above it — never inside a shared box with
  it — and that table has its own column-header row (Datum/Změna/Celkem),
  matching "Aktuální poplatky"'s header row treatment; each log entry is
  `role="row"`/`role="cell"` accordingly, not `role="listitem"`.
- **A narrow, explicit exception to "a version is never overwritten in
  place" (see above)**: a version whose `valid_from` is still in the future
  has never been the basis for any predicted obligation or settlement, so
  it may be edited in place or deleted outright instead of only ever
  superseded — `domain::recurring_charge::validate_planned_edit`,
  `db::recurring_charges::edit_planned`/`delete_planned`, and
  `PATCH`/`DELETE .../recurring-charges/:charge_id` (this codebase's first
  real `DELETE` route — every other "removal" elsewhere is an
  archive/end-style `POST`, deliberately, since those target rows *were*
  real history; a never-effective planned version has none to preserve).
  This only ever applies to a charge definition's *currently open* version
  (`valid_to IS NULL`) that also hasn't started yet (`valid_from > today`,
  checked under the row's lock against *both* the existing row's own
  `valid_from` and the submitted new one, closing the race where it became
  effective while the edit dialog was open, and the path that would
  otherwise let a caller backdate a version into being retroactively
  "already effective"). A version that has already become effective
  remains supersede-only, forever — the ordinary rule, unchanged. If an
  earlier version of the same definition exists, editing re-binds its
  `valid_to` to stay exactly adjacent to the edited `valid_from` (mirroring
  `supersede`'s own closing logic — the two `UPDATE`s run in whichever
  order can never transiently overlap under the exclusion constraint, which
  is not deferred), and deleting reopens it (`valid_to = NULL`) so
  cancelling a planned change reverts to exactly what was already running,
  never leaving a gap or a permanent "phantom" log entry for something that
  never actually took effect. The Poplatky tab's "Historie změn" log splits
  at a "Dnes …" divider into planned changes (above, `StatusBadge`
  "Naplánováno", with "Upravit"/"Zrušit" actions) and already-effective
  ones (below, unchanged, no actions) — only a log entry backed by the
  currently open version gets those actions; a closed-but-still-future
  "phantom" row from an old `Změnit`-only chain (still possible, since
  `Změnit`/`Ukončit` are otherwise unchanged) shows with no actions, the
  same as any other historical entry. `PlannedChargeEditDialog.tsx`
  (`?editVersion=<id>` on the contract detail route) is the dialog this
  drives.
## Monthly obligations

The fourth tenant-management domain slice (`.agents/roadmap.md`'s Phase
2, PR 2.4) — see `.agents/domain-overview.md` for the full entity model.
Rules from this slice apply to all future work in this area, not just
its initial implementation:

- A monthly obligation is always a materialized, on-demand computation —
  `POST .../obligations/generate` with a `period` (the first of a
  calendar month) is the only way rows come into existence. There is no
  scheduled job or trigger that generates or keeps them in sync with the
  calendar, the same rule `rental_contract::derive_temporal_state`
  already established for temporal state: derive on demand, never store
  a background-maintained cache of it.
- **A charge's period is bounded by the contract's own effective occupied
  window when generating obligations**, even though a charge's own
  `validTo` is stored unbounded past the contract's `endsOn`/
  `terminatedOn` (deliberately, per
  `domain::recurring_charge::validate_new_charge_starts_on_or_after_
  contract`'s doc comment). `domain::monthly_obligation` intersects every
  charge's period with `starts_on..=terminated_on` (terminated) or
  `starts_on..=ends_on` (otherwise, unbounded above when `ends_on` is
  `None`) — the same window `rental_contracts_no_overlapping_occupancy`'s
  `CASE` expression already uses — before ever pricing it. A `cancelled`
  contract occupies nothing, ever, so generation must reject one outright
  (`GenerateObligationsError::ContractCancelled`) rather than ever
  calling into the calculation for it.
- **Cancelling a contract deletes every obligation already generated for
  it.** A future contract can have obligations generated ahead of time
  before it is ever cancelled; since generation refuses a cancelled
  contract outright (previous bullet), nothing could otherwise clear
  those rows again — `db::rental_contracts::cancel` deletes them in the
  same transaction as the status change, so a cancelled contract's
  tenancy (which never started) can never still appear to owe one.
- **Terminating a contract clears the obligations its old terms
  computed** — generation is on-demand only (no scheduled job refreshes a
  row when the terms it was computed from change), so something has to
  invalidate a now-wrong row instead. `terminate` deletes every
  obligation from the termination month onward (the termination month
  itself needs re-proration to the shorter window; every later month is
  now entirely outside it), in the same transaction as the status
  change. There is no `update` to worry about here anymore — a confirmed
  contract can no longer be edited at all (see "People and rental
  contracts" above), so none of the five fields
  `domain::monthly_obligation` reads (`startsOn`, `endsOn`,
  `monthlyRentAmountMinor`, `currencyCode`, `paymentDueDay`) can change
  outside of `terminate` itself, or of a `rent`-category recurring
  charge/pending-change proposal, neither of which touches these
  obligation-invalidation rules (a proposal isn't real yet; a recurring
  charge has its own, separate invalidation rule below).
- **Creating, superseding, or ending a recurring charge clears the
  obligations its old coverage computed, from the earliest affected month
  onward** — the same rule as the previous bullet, since a charge's own
  coverage changing invalidates already-generated rows just as much as a
  contract-level change does (a Codex review on PR #74 caught this gap
  for `end` specifically; `create`/`supersede` need the identical fix for
  the same reason). `create` deletes from the new charge's own
  `validFrom` month onward (it cannot affect an earlier month);
  `supersede` deletes from the new version's `validFrom` month onward
  (the version being replaced keeps its old terms, unchanged, for every
  earlier month); `end` deletes from `endingValidTo`'s month onward (that
  month needs re-proration to the now-shorter coverage, and may need a
  new rent-fallback row for the newly uncovered days). All three run the
  delete in the same transaction as their own insert/update.
- **Partial months are prorated by calendar days relative to the full
  month**, in integer minor units, round-half-up on ties
  (`domain::monthly_obligation::prorate`) — never a float. A charge
  version that covers the requested month in full is billed at its exact
  `amount_minor`, never a 31/31 "proration" that could drift a minor unit
  from rounding.
- **A `due_day` of 29-31 clamps to a short month's actual last day**
  (`domain::monthly_obligation::clamp_due_day`) — a due day of 31 in
  April resolves to April 30th, never a rollover into the next month or
  a skipped charge. Both this and the proration rule above were the
  exact calendar behaviors the `recurring_charges` migration's `due_day`
  column comment deferred to this slice.
- **The contractual-rent fallback (`domain::recurring_charge`'s module
  doc comment) is evaluated per uncovered gap, not per month** — a month
  with a `rent`-category charge covering only part of it (started or
  ended mid-month, or two versions leave a gap between them) still owes
  the contract's own `monthly_rent_amount_minor` for exactly the
  uncovered days, computed by
  `domain::monthly_obligation::rent_coverage_gaps`. A single month can
  therefore need more than one fallback row — `monthly_obligations` has
  no `(contract_id, period_start)` uniqueness constraint for fallback
  rows (`recurring_charge_id IS NULL`) for exactly this reason; only a
  real charge-based row is constrained to one per `(recurring_charge_id,
  period_start)`.
- **Regeneration is idempotent and safe under concurrent execution**:
  `db::monthly_obligations::generate_for_period` locks the contract row
  `FOR UPDATE` (not `FOR SHARE`, unlike
  `recurring_charges::lock_and_check_contract`), then deletes and
  reinserts every row for the requested `(contract_id, period_start)` in
  one transaction. The exclusive lock serializes concurrent generation
  calls for the same contract/period and also blocks any concurrent
  recurring-charge create/supersede/end on it (each of those takes only a
  `FOR SHARE` lock on the contract first), so the charges read during
  generation are always a consistent snapshot. Keep this lock ordering
  (contract before any dependent row) when touching either module, so no
  combination of operations can deadlock on opposite lock orders.
  `recurring_charges::end` locks the contract `FOR SHARE` for exactly
  this reason too, even though (unlike `create`/`supersede`) it never
  checks the contract's status — without that lock, `end` could commit a
  charge closure in the middle of a concurrent `generate_for_period`
  call, letting a freshly generated row price a charge from after it
  closed.
- A `period` is validated to fall within a fixed, generous year range
  (`domain::monthly_obligation::MIN_PERIOD_YEAR`/`MAX_PERIOD_YEAR`, 1900
  to 2200) in addition to being the first of a month — wide enough for
  any real contract, but finite, unlike `chrono::NaiveDate`'s own range
  (roughly ±262,000 years), whose extremes would otherwise reach an
  internal `.expect()` while computing a month's end.
- Out of scope for this slice, do not build speculatively: payment
  allocation and settlements. These land in later, focused PRs — see
  `.agents/roadmap.md`. (The obligation timeline/breakdown UI and one-off
  debit/credit adjustments landed in the next slice, PR 2.5, below.)

## One-off adjustments

The fifth tenant-management domain slice (`.agents/roadmap.md`'s Phase
2, PR 2.5) — see `.agents/domain-overview.md` for the full entity model.
Rules from this slice apply to all future work in this area, not just
its initial implementation:

- An adjustment (`domain::adjustment::ValidatedAdjustment`) is a manual,
  one-time debit (tenant owes more) or credit (tenant owes less) against
  a contract's expected totals, linked to a `contract_id` only — never a
  unit or person directly, the same linkage every other financial term
  on a tenancy uses. It exists entirely outside the recurring-charge/
  monthly-obligation machinery: it is never priced, prorated, or
  generated, and never feeds into `monthly_obligations` rows.
- **Deliberately simpler than the security-deposit ledger: there is no
  reversal or correction kind, ever.** An *already-effective* adjustment
  is immutable, append-only history. A mistake against one is corrected
  by recording a new, opposite adjustment with a reason explaining the
  correction, not a dedicated reversal action tied back to the original
  row. Do not add a reversal/correction kind later without a concrete
  requirement that actually needs one — the deposit ledger's reversal
  machinery solves a problem (an auditable link back to a specific voided
  transaction, held-balance recalculation) an adjustment does not have.
- **Narrow exception: a not-yet-effective adjustment (`effectiveOn` still
  in the future) can be edited in place or removed outright** — the exact
  same shape as the recurring-charge planned-edit exception below, just
  simpler: an adjustment has no supersession chain or "open version"
  concept to preserve, so *every* field (kind, amount, `effectiveOn`,
  reason) is editable, and there is no previous version to reopen on
  delete. `domain::adjustment::validate_planned_edit` rejects
  `effectiveOn <= today` — checked against both the existing row's own
  date and (on edit) the submitted new one, closing the same
  "became-effective-while-the-dialog-was-open" race the charge version's
  check closes. `db::adjustments::edit_planned`/`delete_planned` lock the
  contract `FOR SHARE` then the target row `FOR UPDATE`, mirroring
  `create`'s own lock discipline; `PATCH`/`DELETE
  /rental-contracts/:contract_id/adjustments/:adjustment_id` are the
  corresponding routes, returning `ApiError::AdjustmentAlreadyEffective`
  (409) on the race and `ApiError::AdjustmentNotFound` (404) for a
  missing/cross-workspace/cross-contract id. Once `effectiveOn` is today
  or in the past, the adjustment is permanent history again, with no
  further exception.
- **A `reason` is always required**, unlike `DepositTransactionKind`'s
  reason (only required for a subset of kinds) — "auditable" for a
  one-off adjustment means every one explains itself, with no exception.
- **A cancelled contract can never receive a new adjustment.** Same rule
  as recurring charges: cancellation means the tenancy never started, so
  it can never owe (or receive) an adjustment either —
  `db::adjustments::create` locks the contract row `FOR SHARE` (the same
  pattern `recurring_charges::lock_and_check_contract` uses) and checks
  its status before inserting. A `confirmed` or `terminated` contract can
  still receive a new adjustment (e.g. one backfilled for a date before
  termination).
- **Cancelling a contract deletes every adjustment already recorded
  against it**, in the same transaction as the status change. An
  adjustment's `effectiveOn` only has a lower bound (the contract's own
  `startsOn`, not "today" — see below), so one can already exist against
  a still-upcoming contract before it is ever cancelled; without this,
  `create`'s refusal above would have no path left to clear it, the same
  gap `rental_contracts::cancel` already closes for `monthly_obligations`
  (see "Monthly obligations" above) and for the same reason: a cancelled
  tenancy never started, so it can never still appear to owe one. This
  does not extend to `terminate`/`update`: a terminated or edited
  contract's tenancy did actually happen (at least in part), so its
  existing adjustments remain valid history, unlike a cancelled
  contract's.
- **An adjustment's `currencyCode` must match its contract's** — the same
  rule every other financial term on a tenancy already follows
  (`domain::adjustment::validate_adjustment_currency_matches_contract`,
  validated against the contract row locked in `create`'s own
  transaction). The contract-level adjustments UI never shows a currency
  field on its create form, for the same reason
  `RecurringChargesSection` doesn't: there is no other valid choice, so
  the frontend sends the contract's own currency automatically.
- **An adjustment's `effectiveOn` cannot be before its contract's own
  `startsOn`**
  (`domain::adjustment::validate_effective_on_not_before_contract_start`,
  checked on `create` only), mirroring
  `validate_new_charge_starts_on_or_after_contract`'s reasoning for a
  charge's `validFrom`. Unlike a charge's `validFrom`/`validTo` window,
  there is deliberately no upper bound — a late fee or goodwill credit
  for the tenancy's final days is still meaningful to record shortly
  after it ends, and an adjustment is never priced against a coverage
  window that an unbounded upper end could cause to double-count or omit
  days from. The create form's own "Datum účinnosti" field is a period
  `<select>` (`CreateAdjustmentDialog.tsx`, `lib/billingPeriods.ts`),
  matching the recurring-charge dialogs' own widget for UI consistency —
  this is **not** a new domain rule: an adjustment's `effectiveOn` has no
  period-alignment requirement of its own, so every option offered is
  already legal on its own terms, just conveniently pre-aligned to a
  billing-period boundary instead of a free date picker. Unlike the
  charge dialogs (which only ever offer periods forward from today), this
  one also looks a few periods into the past (`previousPeriodStart`,
  `EFFECTIVE_ON_LOOKBACK_PERIODS`) — the most common one-off adjustment
  (e.g. a late-payment penalty) is for something that already happened,
  not something being scheduled ahead.
- **The "expected totals by month"/"as of a selected date" UI (once built
  in PR 2.5 as `ObligationTimelineSection`, combining the monthly-
  obligations list with the adjustments list into a client-side rollup)
  was removed** in the contract-detail redesign (`.agents/roadmap.md`) at
  the landlord's explicit direction: a manual "Vygenerovat" action for
  something that should just happen on its own read as broken UX, and
  there is no real automatic/background replacement yet. The Poplatky
  tab's own current-charges table footer is still the only "celkem
  měsíčně" figure — nothing combines it with adjustments into a projected
  monthly figure right now (see the next bullet for why adjustments stay
  out of that total on purpose). `domain::monthly_obligation` and its
  `POST .../obligations/generate` endpoint are unchanged and still
  on-demand-only (no scheduled job); they simply have no frontend caller
  at the moment. Do not resurrect the old manual-generate button as the
  fix for this gap — a real solution needs actual automatic generation
  (e.g. triggered by a payment being recorded, once Phase 3 exists), not
  a friendlier button.
- **There is no standalone adjustments list/section anymore.** The
  landlord asked for one-off adjustments to live *inside* "Historie
  změn" the same way a recurring-charge change does, so
  `AdjustmentsSection.tsx`/its own "Jednorázové úpravy" heading were
  deleted outright — `RecurringChargesSection.tsx` now fetches
  adjustments itself and folds them into the same merged log
  (`lib/chargeChangeLog.ts`'s `buildChargeChangeLog(contract, charges,
  adjustments)`), with its own "Přidat úpravu" button next to the
  "Historie změn" heading (mirroring "Přidat poplatek" next to
  "Poplatky"). Each adjustment gets its own `ChargeChangeLogAdjustment`
  line, dated to its `effectiveOn`, sharing an entry with any charge
  changes on the same date — but its signed amount is **never** folded
  into that entry's `totalMinor` (the strict, per-date recurring total):
  an adjustment is a one-time event, and blending it into "celkem" would
  make it look like a permanent change to the ongoing monthly total,
  which it isn't. An adjustment dated exactly on the contract's own
  `startsOn` is folded into the inception entry's own `changes` array
  instead of getting a second, duplicate entry at the same date. A
  planned (not-yet-effective) adjustment's line gets the same
  "Naplánováno" badge and Upravit/Zrušit actions a planned charge change
  gets, wired to the narrow planned-edit exception above
  (`PlannedAdjustmentEditDialog.tsx`, reusing `CreateAdjustmentDialog`'s
  own period-`<select>`/lookback logic via the shared
  `lib/adjustmentEffectiveOnOptions.ts`) — once effective, the line
  renders exactly like an already-effective charge change: muted, no
  actions.
- Out of scope for this slice, do not build speculatively: payment
  allocation and settlements, and recording incoming payments against an
  adjustment or obligation. These land in later, focused PRs — see
  `.agents/roadmap.md`.

## Payments

The first Phase 3 slice (`.agents/roadmap.md`'s PR 3.1 and PR 3.2,
combined into one PR at the requester's explicit direction rather than
shipping the backend-only PR 3.1 first) — see `.agents/domain-overview.md`
for the full entity model. Rules from this slice apply to all future work
in this area, not just its initial implementation:

- A payment (`domain::payment::ValidatedPayment`) is a manual record of
  money actually received against a rental contract — amount, currency,
  received date, method (`bank_transfer`/`cash`/`card`/`other`), an
  optional bank reference/variable symbol, `source` (currently always
  `manual`), and an optional note. It exists entirely outside the
  recurring-charge/monthly-obligation/adjustment machinery: a payment is
  never priced, prorated, or allocated against a specific obligation —
  it only records that money arrived. Linked to a `contract_id` only,
  the same linkage every other financial term on a tenancy uses.
- **Mirrors the security-deposit ledger's reversal shape below, not
  one-off adjustments' append-only-forever shape.** A payment row's
  `kind` is either `receipt` (a positive `amountMinor`) or `reversal` (a
  negative `amountMinor`, the exact opposite of the receipt it targets
  via `reversesPaymentId`) — there is no increase/return/deduction/
  correction kind the way `deposit_transactions` has, since a payment has
  no running "held balance" invariant to protect (a payment is a plain
  fact, not money still held pending return). `create` only ever inserts
  a `receipt`; a mistaken one is corrected exclusively through the
  dedicated `POST /rental-contracts/:contract_id/payments/:payment_id/
  reverse` action (requiring a `reason`, which becomes the reversal row's
  own `note`) — there is no `PATCH`/`DELETE` route on a payment at all.
  Reversing an already-reversed payment, or reversing a reversal itself,
  is rejected (`ApiError::PaymentAlreadyReversed`/
  `ApiError::InvalidPaymentReversal`) — enforced both in
  `db::payments::reverse` and by the database's
  `payments_one_reversal_per_payment` partial unique index (mirroring
  `deposit_transactions_one_reversal_per_transaction`), so it holds under
  concurrent reversal attempts too.
- **A cancelled contract can never receive a new payment.** Same rule as
  recurring charges/adjustments: cancellation means the tenancy never
  started, so it can never have received money either —
  `db::payments::create` locks the contract row (the same pattern
  `recurring_charges::lock_and_check_contract` uses — `FOR UPDATE` since
  PR 3.3's allocation engine, see "Payment allocation" below for why)
  and checks its status before inserting. A `confirmed` or `terminated`
  contract can still receive a new payment (e.g. one backfilled for a
  date before termination).
- **A payment's `currencyCode` must match its contract's** — the same
  rule every other financial term on a tenancy already follows
  (`domain::payment::validate_payment_currency_matches_contract`,
  validated against the contract row locked in `create`'s own
  transaction). The frontend never shows a currency field on
  `CreatePaymentDialog` for the same reason `RecurringChargesSection`/the
  adjustments dialog don't: there is no other valid choice, so it sends
  the contract's own currency automatically.
- **`receivedOn` cannot be in the future**
  (`domain::payment::validate_new_payment`, checked against the real
  clock, both server-side and via the entry dialog's own `max` date
  attribute) — a payment records money already received, so a future
  date would describe money that hasn't arrived yet. This is deliberately
  different from an adjustment's `effectiveOn`, which is unbounded in
  both directions since an adjustment can be planned ahead of time; a
  payment cannot, since money either has or hasn't arrived.
- **Cancelling a contract is blocked while its `payments` rows sum to a
  non-zero net amount** (`CancelContractError::PaymentsRecorded` →
  `ApiError::ContractHasReceivedPayments`) — the same "money actually
  held/received must be dealt with before cancelling" rule the
  held-deposit check below already enforces on `rental_contracts::
  cancel`, applied to `payments` too. This is deliberately **not** the
  "delete every row on cancel" treatment `monthly_obligations`/
  `adjustments` get: unlike those, a payment represents real money that
  changed hands, so it must be reversed (netting back to zero) rather
  than silently discarded before the contract can be cancelled. A
  contract with only a fully-reversed payment (net zero) cancels
  normally.
- **`source` is always `'manual'` today**, written by `db::payments::
  create` itself rather than trusted from the request body — the create
  endpoint's input shape (`domain::payment::NewPayment`) doesn't even
  carry the field. There is exactly one legal value until a future
  bank-statement-import PR (`.agents/roadmap.md`'s Phase 3, PR 3.6/3.7)
  adds a `'bank_import'` value once staged import candidates land — do
  not add that value, or a `PaymentSource` domain enum, ahead of that PR
  actually needing it (this codebase's own "no speculative fields" rule).
- The contract-level payment UI (`PaymentsSection`/`CreatePaymentDialog`,
  wired into the "Předpisy a platby" tab — previously a planned-only
  placeholder in `ContractDetailLayout`) shows every payment (receipts
  and reversals alike) in one list, newest-`receivedOn`-last, with a net
  "Celkem přijato" total computed by summing every row's own signed
  `amountMinor` — a reversed receipt's contribution nets to zero this way
  without a separate filtering step, the same trick
  `DepositLedgerSection` uses for its own "held" figure. A reversed
  receipt's row gets a "(stornováno)" badge and stays in the list
  (history is never hidden); its reversal row shows a "Storno platby z
  …" back-reference. Only an unreversed receipt on a non-cancelled
  contract gets a "Stornovat" action.
- Out of scope for this slice (PR 3.1/3.2 itself), do not build
  speculatively: a cross-contract arrears/account-balance view and bank
  statement import/matching remain out of scope. Two things later
  roadmap PRs originally owned were pulled forward onto this same
  ledger by explicit landlord request instead: linking a payment to a
  calendar month (PR 3.2.5, see "Payment schedule" below) and the
  oldest-due-first allocation engine (PR 3.3, see "Payment allocation"
  below) — the rest of those PRs' scope remains untouched.

## Payment schedule

Pulled forward from PR 3.3 (allocation) and PR 3.5 (arrears) by explicit
landlord request, on top of the manual payment ledger above: rather than
a landlord typing in every payment by hand, the app now predicts what
each contract owes every month and the landlord just confirms it
arrived. See `.agents/architecture.md`'s "Payment schedule" section for
the implementation; the rules that matter for future work in this area:

- **The "schedule" is not a new stored concept — it's `monthly_obligation`
  rows grouped into one aggregate figure per `(contract, period)`.**
  `db::payment_schedule::list_for_contract` sums a period's
  `monthly_obligations.amount_minor` (rent plus every other charge due
  that month) into one `expectedAmountMinor`, and takes the *earliest*
  `due_on` among that period's rows as the aggregate's own due date —
  deliberately per-month, not per-charge-category, per the landlord's
  explicit choice (one "Přišlo" action per month, not one per rent/water/
  electricity line).
- **Confirming is just recording an ordinary `Payment`.** `db::payments::
  confirm_scheduled` computes the period's expected total itself (never
  trusted from the request — there is no amount field on the confirm
  endpoint at all) and inserts a `receipt` for the outstanding amount (the
  expected total minus whatever already covers this period, so a second
  confirmation after a partial ad-hoc payment tops up rather than
  double-counts), with exactly one `payment_allocations` row targeting
  that period — see "Payment allocation" below for the table this writes
  to and the general, multi-period case an ad-hoc receipt uses instead.
  Undoing a mistaken confirmation is the existing `POST .../payments/
  :payment_id/reverse` action, completely unchanged — reversing a
  schedule-confirming receipt already drops the period back to unpaid,
  since `paidAmountMinor` is just `SUM(amount_minor)` over every
  `payment_allocations` row for that period and a reversal's allocation
  amounts are always the exact negative of the receipt's own.
- **A period is `paid` once `paidAmountMinor >= expectedAmountMinor`,
  `overdue` once its due date has passed without that, otherwise
  `upcoming`** (`domain::payment_schedule::derive_schedule_status`) —
  derived fresh on every read, exactly like `derive_temporal_state`,
  never stored. Confirming an already-paid period again is rejected
  (`ApiError::PaymentSchedulePeriodAlreadyPaid`) rather than silently
  double-recording it — `confirm_scheduled` locks the contract row `FOR
  UPDATE`, not the lighter `FOR SHARE` `reverse` uses, precisely so two
  concurrent confirmations for the same period can't both pass this check
  at once, the same reasoning `generate_for_period` already documents for
  its own lock choice (`create` was upgraded to the same `FOR UPDATE` by
  PR 3.3's allocation engine, for an analogous reason — see "Payment
  allocation" below).
- **Nothing generates a schedule entry retroactively for old periods.**
  Only "this month" and "next month" (relative to the real clock) are
  (re)generated, both by a background daily sweep (`api::scheduler`) and
  by viewing the "Platby" page itself (so a brand-new contract's schedule
  never waits up to 24h for the first sweep) — see
  `payment_schedule::routes`'s module doc comment. A period further in
  the past only has a schedule entry if it was already generated while
  it was still "this month" or "next month" at the time; there is no
  backfill for a contract that predates this feature.
  `generate_current_and_next_period` skips a period that already has at
  least one `monthly_obligations` row, rather than unconditionally
  deleting and reinserting it on every call — safe because every
  operation that would make a row stale already deletes it as part of
  that same transaction (see "Monthly obligations" above), so "a row
  exists" reliably means "nothing invalidated it since". Without this,
  every view of the "Platby" page re-ran a `FOR UPDATE`-locked
  delete-and-reinsert for every current contract even when nothing had
  changed.
- **The list a caller actually sees is also bounded to "this month" and
  "next month"**, not just what gets generated: `db::payment_schedule::
  list_for_contract` itself returns every period a contract has *ever*
  had obligations generated for (no time-based expiry), so
  `api::payment_schedule::list_payment_schedule` — the only caller —
  filters the result down to those two periods itself before responding.
  Skipping this filter would make the "Platby" page grow by one row per
  contract per month, forever. The cross-contract listing itself is one
  batched query (`db::payment_schedule::list_for_workspace`, grouped by
  `contract_id`) rather than one query per contract in a loop —
  generation still has to stay one call per contract (each needs its own
  `FOR UPDATE` lock), but listing doesn't.
- **The "Platby" page (workspace-wide, not contract-nested) is the only
  place this schedule appears.** It replaced what was previously a
  planned-only sidebar placeholder (`APP_NAV_GROUPS`'s "Platby" entry).
  **A contract's own "Předpisy a platby" tab is deliberately unchanged**
  — it still shows only the plain payment ledger (`PaymentsSection`) and
  manual entry/reversal flow from the previous slice, by explicit
  landlord direction; do not merge the schedule table into that tab.
- **`list_ids_for_scheduled_generation` is the one deliberate exception
  to this codebase's "always constrain by `workspace_id`" rule** — it
  spans every workspace, since the daily sweep is a legitimate background
  process, not a per-tenant request. Never expose it (or a handler built
  on it) through an HTTP route.
- Out of scope, do not build speculatively: per-charge-category
  confirmation (rent separately from water/electricity — the landlord
  explicitly chose the aggregate-per-month shape) and a cross-contract
  arrears/dashboard view (the "Platby" page already *is* cross-contract,
  but shows only current contracts' upcoming schedule, not a historical
  balance/arrears report). Partial/split payments against a period are
  **no longer** out of scope — see "Payment allocation" below.

## Payment allocation

The third Phase 3 slice pulled forward onto the manual payment ledger,
PR 3.3's own narrow scope — see `.agents/roadmap.md`'s "Note" on that PR
for exactly what it still owns versus what this slice already covers.
`payments.covers_period_start` (a single nullable column, one payment to
at most one period) from PR 3.2.5 is gone; a payment's amount can now be
split across more than one calendar-month period, and a period can be
covered by more than one payment's allocations.

- **`payment_allocations`** (`workspace_id`, `contract_id`, `payment_id`,
  `period_start`, `amount_minor`) is the many-to-many link, replacing that
  column outright — a migration backfilled every existing
  `covers_period_start` row into exactly one allocation row before
  dropping it. An allocation's `amount_minor` always carries the same
  sign as the payment contribution it represents (positive for a
  receipt's, negative for a reversal's), so `SUM(amount_minor)` grouped
  by period is self-netting, the same trick `payments.amount_minor`
  itself already uses.
- **`domain::payment_allocation::allocate_oldest_due_first`** is the
  actual algorithm: given an amount and a contract's outstanding periods
  (each period's expected total minus whatever's already allocated to
  it, ordered oldest-due-date-first), it fills each period's remaining
  balance before moving to the next, stopping once the amount runs out.
  A period already fully covered is skipped entirely — it never gets a
  zero-amount allocation row. Pure and framework-free, tested independent
  of any database.
- **Only `db::payments::create` (the ad-hoc entry point) runs this
  algorithm — `confirm_scheduled` never needs it.** A landlord confirming
  a specific schedule row already knows which period it's for and the
  amount is always exactly that period's own remainder, so it can never
  overpay and spill into another period. An ad-hoc receipt just says "the
  tenant paid X" with no period specified, so `create` looks up the
  contract's outstanding periods (`db::payment_allocations::
  outstanding_periods_for_contract`, ordered by `due_on`) and lets the
  amount fall where it lands — a partial payment only covers what it can
  of the oldest period; an overpayment spills into the next.
- **An amount left over once every already-generated period is fully
  covered is deliberately unallocated — not a design choice `create`
  makes, a consequence of PR 3.2.5's own generation bound.** Only "this
  month" and "next month" ever have `monthly_obligations` rows to
  allocate against; there is nothing further to put an excess toward
  until a later sweep or page view generates the next period. It is
  never stored as a separate "unallocated" field — always derivable as
  a payment's own `amountMinor` minus the sum of its `allocations`.
- **`create` now locks the contract row `FOR UPDATE`, upgraded from the
  lighter `FOR SHARE` it used before this slice** — the same reasoning
  `confirm_scheduled` already documents for its own lock choice: two
  concurrent ad-hoc receipts must never both read the same "outstanding"
  balance and over-allocate the same period.
- **Reversing a payment mirrors every one of its allocation rows onto the
  reversal, with the exact opposite amount, targeting the same periods**
  (`db::payments::reverse`) — generalizing the single-column copy PR
  3.2.5 did, so a payment that was split across two periods correctly
  drops both back to their pre-reversal balance, not just one.
- **`PaymentResponse.allocations`** (an array of `{periodStart,
  amountMinor}`) replaces the old `coversPeriodStart` field — empty for a
  payment not yet allocated to anything.
- Out of scope for this slice, do not build speculatively: a manual
  allocation editor and reallocation UI (PR 3.4, see below), an
  arrears/account-balance view as of a selected date (PR 3.5), and bank
  statement import/matching (PR 3.6/3.7). Allocation stays
  aggregate-per-month, not per-charge-category, for the same
  landlord-chosen reason PR 3.2.5 already established.

## Payment allocation review and correction

The fourth Phase 3 slice, PR 3.4 — the manual allocation editor and
reallocation UI PR 3.3 explicitly deferred. `payment_allocations` (above)
remains a **current-state** table: its rows already get silently deleted
wherever the obligations they were computed from become invalid, and the
automatic oldest-due-first algorithm is a sensible default, not always what
actually happened. This slice lets a landlord correct that, with its own
audit trail — never by editing `payment_allocations` rows in place and
calling it done.

- **`payment_reallocations`/`payment_reallocation_entries`** are a
  separate, append-only audit trail — deliberately not a "make
  `payment_allocations` itself immutable history" redesign, which would
  have meant reworking every existing invalidation site (see "Payment
  allocation" above) for a table that was never meant to be permanent
  history in the first place. One `payment_reallocations` row per manual
  reallocation action (`workspace_id`, `contract_id`, `payment_id`, a
  required `reason` — the same "an audit trail nobody has to explain
  isn't one" rule `adjustments.reason` already establishes), plus a
  `payment_reallocation_entries` before/after snapshot (`side` `'before'`/
  `'after'`, `period_start`, `amount_minor`) capturing exactly what
  changed. `db::payments::reallocate` writes both this and the live
  `payment_allocations` rows together, in one transaction — the audit
  entry is never separately reconstructable from `payment_allocations`'
  own current state, since that table doesn't preserve history.
- **A reallocation replaces a receipt's *entire* current allocation in one
  call — never an incremental add/remove of individual rows**, and is
  deliberately scoped to one payment's own money: moving an amount between
  two *different* payments isn't supported. A landlord who wants that
  reallocates each payment separately, since each is independently
  bounded by its own `amountMinor`
  (`domain::payment_allocation::validate_reallocation_total_within_payment_amount`,
  checked against the payment row `reallocate` has already locked, the
  same DB-dependent-check split `validate_payment_currency_matches_contract`
  already uses).
- **Only an unreversed receipt is eligible.** A reversal is rejected
  outright (it only ever mirrors its own target's allocations — there's
  nothing of its own to redistribute), and so is an already-reversed
  receipt (reallocating it would desync from the reversal's own
  already-mirrored rows) — both `ReallocatePaymentError::
  InvalidReallocation` (409 `invalid_payment_reallocation`).
- **A proposed period must be one the contract has actually generated
  `monthly_obligations` for** — checked against the same
  `outstanding_periods_for_contract` rows the automatic algorithm itself
  reads, inside `reallocate`'s own transaction (400 `validation_failed`
  with an `unknown_period` field code, the same status every other
  `ApiError::ValidationFailed` uses), not a client-trusted date.
- **A proposal identical to the payment's current live allocation is
  rejected** (`ReallocatePaymentError::Unchanged`, 409
  `payment_reallocation_unchanged`) — the same "a proposal that changes
  nothing is meaningless" rule a rental contract's own pending-change
  proposals already follow. Comparing sorted before/after entry lists is
  plain Rust, not a domain function, since it only needs `Allocation`'s
  own `PartialEq`.
- **A cancelled contract is rejected before the target payment is even
  looked up** (`ReallocatePaymentError::ContractCancelled`) — the same
  contract-lock-first discipline `create`/`confirm_scheduled` already use,
  even though a cancelled contract's `payment_allocations` rows are
  already deleted by `rental_contracts::cancel` (see "Payment allocation"
  above), making this check largely unreachable in practice today; it
  stays explicit anyway for the same defense-in-depth reason
  `recurring_charges::end`'s own contract lock stays explicit despite never
  checking status.
- **Nothing caps how much of a single period's own expected total a
  reallocation can push into it — only the payment-wide total is bounded.**
  This is deliberate, not an oversight: the whole point of a manual
  override is that the landlord's explicit choice wins over what the
  automatic algorithm would have done, and a period the landlord has
  decided to treat as "settled" (even if the exact figure runs slightly
  over) is exactly that kind of choice. The consequence is contained
  either way — `allocate_oldest_due_first` already skips any period whose
  outstanding balance is `<= 0` regardless of *why* (over-allocated by a
  landlord or exactly matched), and `confirm_scheduled`'s own `paid >=
  expected` guard means a period can never end up owing a *negative*
  amount from this.
- **`GET /rental-contracts/:contract_id/payment-allocation-periods`** is a
  new, small read exposing `db::payment_allocations::
  relevant_periods_for_reallocation` over HTTP — the reallocation dialog's
  own list of candidate periods, so the frontend never has to guess which
  `periodStart` values `reallocate` would accept. Deliberately *not* the
  same unbounded set `outstanding_periods_for_contract` returns (every
  period the contract has ever generated `monthly_obligations` for,
  needed by `create`'s algorithm and by `reallocate`'s own period
  validation, but not by a list a human actually has to read): a
  long-lived contract accumulates one settled `monthly_obligations` row
  per month forever, so this endpoint keeps only a period that's still
  genuinely outstanding across every payment, plus — when the caller
  passes `?paymentId=`, the reallocation dialog's own target payment —
  any period that specific payment currently has a live allocation in,
  even if other payments have already fully covered it, so the dialog
  never hides where its own target payment's money currently sits. Not
  scoped to *which contracts'* other payments count toward "already
  allocated" — within the returned set, that figure is always the total
  *across every payment* on the contract, letting the dialog show
  "already allocated by other payments" context for whichever period the
  landlord is moving money into.
- **`GET /rental-contracts/:contract_id/payments/:payment_id/reallocations`**
  returns a payment's full reallocation history, newest first, each with
  its own before/after snapshot — the "Historie přealokací" disclosure on
  `PaymentsSection.tsx` fetches this lazily, only once actually opened, not
  alongside the main payment list.
- The frontend shows every payment's current allocation and unallocated
  remainder inline (`PaymentsSection.tsx`, derived the same
  `amountMinor` minus `sum(allocations)` way the backend already treats it
  as derivable, never a separately stored field) and adds a "Přealokovat"
  action next to "Stornovat" for the same eligible payments — opening
  `ReallocatePaymentDialog.tsx`, which fetches the candidate periods,
  pre-fills each with the payment's own current amount for it (formatted
  through `lib/money.ts`'s `formatMinorAsMoney`, never a raw minor-unit
  integer — the dialog's inputs are ordinary money text fields, parsed
  back through `parseMoneyToMinor`), and computes the running unallocated
  remainder live as the landlord edits.
- Out of scope for this slice, do not build speculatively: an
  arrears/account-balance view as of a selected date (PR 3.5) and bank
  statement import/matching (PR 3.6/3.7).

## Arrears and account balance

The fifth Phase 3 slice, PR 3.5 — the arrears/account-balance view every
earlier Payments-area slice deliberately deferred (see the "Out of scope"
bullets above). This is a **read-only report**, not a new stored ledger:
every underlying fact (`monthly_obligations`, `payment_allocations`,
`payments`, `adjustments`) is already written by its own existing module,
and this slice adds no migration at all.

- **`domain::account_summary::compute_account_summary`** is a pure
  function over a contract's period ledger (`PeriodLedgerEntry`, one row
  per period with a generated `monthly_obligations` row), the net signed
  total of every adjustment already effective by the selected date
  (`domain::adjustment::AdjustmentKind::signed_amount_minor` — a debit
  adds, a credit subtracts), and the net total of every payment received
  on or before that date. It returns five figures: `expected` (every due
  period's own total, plus adjustments), `paid` (total money received,
  regardless of allocation), `overdue` (the unpaid remainder of every
  *due* period, summed, never negative per period), `prepaid` (money
  already applied to a period that isn't due yet), and `unallocated`
  (money received that isn't tied to any period at all —
  `paid` minus the sum of every period's own `paidAmountMinor`, due or
  not).
- **A period is "due" purely by `dueOn <= asOf`, never by its own
  `ScheduleStatus`.** `PeriodLedgerEntry::status` (generalizing
  `domain::payment_schedule::derive_schedule_status` from "today" to any
  `asOf`, for the period ledger's own display badge) reports `Paid` for a
  period that's been fully prepaid ahead of schedule, regardless of its
  due date — exactly like `payment_schedule` already does for "today".
  Bucketing that same period's money into `expected`/`overdue` instead of
  `prepaid` using that status would be wrong, since `Paid` doesn't
  distinguish "paid and due" from "paid ahead of time" — `compute_account_summary`
  therefore checks `dueOn <= asOf` directly, never the status.
- **Adjustments fold into `expected` but never into `overdue`.** An
  adjustment has no due-date concept of its own (see "One-off
  adjustments" above) — once `effectiveOn` has passed, it is simply
  owed, with no separate "became overdue" transition the way a recurring
  charge's period has. `overdue` stays a purely period-based figure.
- **`db::account_summary::build`'s period-ledger query is deliberately
  not `payment_schedule::list_for_contract`, even though that query's own
  doc comment already anticipated this exact use** ("a future caller
  wanting a full historical view... can read every period without a
  schema change"). The one thing a genuine historical snapshot needs that
  `payment_schedule` (always "right now") never did: `payment_allocations`
  must be filtered to allocations whose own payment was *received on or
  before* `asOf` — a payment recorded after the selected date (or a
  reversal recorded after it) must not appear in an earlier snapshot, even
  though it already exists in the database by the time the query runs.
  `db::account_summary::adjustments_net_minor` sums via
  `AdjustmentKind::signed_amount_minor` after fetching a contract's
  adjustments (never numerous enough to need a raw SQL aggregate instead)
  rather than duplicating that sign rule as a second, hand-written SQL
  `CASE` expression.
- **`GET /rental-contracts/:contract_id/account-summary?asOf=`**
  (`asOf` optional, defaulting to the server's own today) is the only new
  route — no write endpoint exists for this slice at all. A missing/
  cross-workspace contract 404s the same way every other contract-nested
  route does.
- **The "Stav účtu" section (`AccountSummarySection.tsx`) sits above the
  existing `PaymentsSection` on the "Předpisy a platby" tab** — a new
  section on an existing tab, not a new tab and not merged into the
  workspace-wide "Platby" page (which stays exactly as PR 3.2.5 left it:
  current-and-next-month schedule only, cross-contract, one-click
  confirm). Its own date picker (`todayIsoDate()`-defaulted, ordinary
  local-timezone UI convention — there is no strict "future" validation
  on `asOf` the way `receivedOn` has, so the UTC/local distinction that
  matters for those fields doesn't apply here) stays visible while its
  data loads or reloads, rather than the whole section disappearing
  behind a loading state the way `PaymentsSection` does — a deliberate
  difference, since losing the selected date while the query for it is in
  flight would be worse UX than a stable header with a loading body.
  Each stat tile is its own `role="group"` (nested inside the row's own
  `role="group" aria-label="Souhrn účtu"`), so a caller — a test, an
  assistive technology — can address one figure precisely without
  depending on which other figures happen to share its formatted amount.
- **No new background job.** The account summary is recomputed on every
  request from whatever `monthly_obligations`/`payment_allocations`/
  `payments`/`adjustments` rows already exist — it never triggers
  generation itself (unlike the "Platby" page's own `GET
  /payment-schedule`, which calls `generate_current_and_next_period`
  before reading). A period that was never generated (e.g. a month
  further back than the daily sweep ever reached — see "Payment
  schedule" above) simply has no row in the ledger; it is not treated as
  "expected: 0", it is absent, exactly mirroring the schedule's own "no
  backfill for old periods" rule.
- **Every payment/adjustment mutation invalidates the account-summary
  query cache by contract-id prefix** (`accountSummaryKeys.forContract`)
  — `useCreatePayment`, `useReversePayment`, `useReallocatePayment`,
  `useConfirmScheduledPayment`, and the adjustment create/edit-planned/
  delete-planned hooks all do this, the same "any action that changes
  what's outstanding contract-wide" trigger `allocationPeriodKeys.forContract`
  already established for PR 3.4. Recurring-charge and contract-lifecycle
  mutations (supersede/end a charge, terminate/cancel a contract) do
  **not** yet invalidate it — a deliberate, narrower scope for this
  slice, not an oversight; the summary still self-corrects on the next
  full remount/refetch, it just isn't instantly live across every action
  that could theoretically shift a `monthly_obligations` row.
- Out of scope for this slice, do not build speculatively:
  cross-contract household accounting (this stays a single-contract
  view, the same boundary the "Platby" page's own cross-contract listing
  already draws by staying current-periods-only rather than historical),
  and bank statement import/matching (PR 3.6/3.7).

## Bank statement import staging

The sixth Phase 3 slice, PR 3.6 — expanded from the roadmap's originally
planned single format to two, at the landlord's explicit request
("prosím udělej to pro ABO a CSV"), since either could plausibly be what
their own bank's internet banking actually exports. This slice only
parses an uploaded file into staged candidates; it never matches a
candidate to a contract and never writes a `payments` row — both are
PR 3.7's job, same as the roadmap always scoped it.

- **Two formats, both in `domain::bank_statement_import`**: `parse_abo`
  (the ABO/GPC fixed-width format essentially every Czech bank's
  internet banking offers, record types `074`/`075`) and `parse_fio_csv`
  (Fio banka's own documented CSV export, chosen for the second format
  specifically because its "ID pohybu" column is a genuinely unique,
  bank-assigned transaction id — exact deduplication, not a heuristic
  one). ABO's own `075` record carries a similar per-transaction
  reference (the item-identification field, positions 36-48) that
  `parse_abo` folds into its own composite `source_identifier` too —
  strengthening it well past "account + amount + date", though not
  documented by any primary source this codebase could reach as a
  guaranteed-globally-unique id the way Fio's own field explicitly is
  (see the verification-source caveat right below). Both share the same
  result type (`ParsedStatement`/`ParsedCandidate`) and the same staging
  tables below — adding a third format later would cost a third parser
  function, not a second pipeline.
- **A verification-source transparency caveat, stated in the module's own
  doc comment, not hidden**: this codebase's development sandbox could
  not reach either bank's official format-specification PDF (network
  egress to those domains is blocked). The ABO field layout is instead
  cross-checked against a real, published open-source parser's source
  (`gpc2csv`) and the Fio CSV column list against several
  independently-converging secondary descriptions. Both parsers are
  deliberately strict — a field that doesn't parse the way the module
  expects aborts the whole import with a specific, line-numbered error
  rather than silently guessing — so a real-world mismatch surfaces as
  an obvious rejection instead of quietly wrong financial data. Test
  against a real exported statement from your own bank before trusting
  either parser in production.
- **ABO is single-byte-per-character (Windows-1250) on the wire, but by
  the time `parse_abo` runs the caller has already decoded it into a
  Rust `String`**, where a Czech diacritic is multi-byte UTF-8.
  `parse_abo` therefore slices by `Vec<char>` position
  (`char_slice`), never by byte position — byte-slicing a decoded line
  at the spec's own character offsets would silently misalign every
  field after the first diacritic. Covered by a dedicated test with a
  diacritic in an earlier field than the ones actually being checked.
- **Fio's own CSV export lets the user choose which columns to
  include, so `parse_fio_csv` locates each column by its header name,
  never by position** — only `ID pohybu`/`Datum`/`Objem` are required at
  all; every other column this module reads (`Měna`, `Protiúčet`, `Kód
  banky`, `VS`, `KS`, `SS`, `Zpráva pro příjemce`, `Komentář`) is
  optional, and a missing optional column behaves exactly like a
  present-but-blank one. A leading UTF-8 byte-order mark is stripped
  before the header row is read (a common artifact of "UTF-8 with BOM"
  exports), and a value quoted per ordinary CSV convention (embedding a
  `;` or an escaped `"`) is unquoted correctly by a small hand-rolled
  splitter — not a new dependency, since this is the entire quoting rule
  a bank CSV export could plausibly produce.
- **Only a plain incoming credit ever becomes a candidate** — an
  outgoing/debit line, or a correction ("storno") of an earlier line, is
  recognized (so it still counts toward `parsedLineCount`/
  `skippedCount`) but deliberately not staged, the same "not this slice's
  job" reasoning `parse_fio_csv`'s own negative-`Objem` handling follows:
  reconciling a correction against a candidate that might already have
  been matched to a contract needs PR 3.7's matching infrastructure,
  which doesn't exist yet.
- **`bank_statement_imports`/`staged_payment_candidates` are new,
  workspace-scoped tables — never contract-nested, and never
  `payments`.** A staged candidate is explicitly not yet a payment: it
  hasn't been matched to a contract, and might never be (it could belong
  to a tenant not yet in the system, or turn out to be a misread line).
  Writing it into `payments` first and "fixing it later" would put
  unverified rows into a landlord's real ledger even briefly; staying in
  a separate staging table means the ledger itself is never at risk —
  exactly what `payments.source`'s own migration comment had already
  anticipated for this PR.
- **Deduplication is exact, enforced by a database constraint, not
  application logic**: `staged_payment_candidates_source_identifier_
  unique` (`UNIQUE (workspace_id, source_identifier)`).
  `db::bank_statement_imports::create` inserts every parsed candidate
  with `ON CONFLICT (workspace_id, source_identifier) DO NOTHING` in one
  transaction alongside the `bank_statement_imports` summary row —
  re-uploading the same file (or one with an overlapping date range)
  counts every already-staged line as `duplicateCount`, never stages it
  twice. `bank_statement_imports_counts_add_up`
  (`parsed_line_count = staged_count + duplicate_count + skipped_count`)
  is the same kind of database-level bookkeeping guarantee
  `payments_one_reversal_per_payment` already established for the
  payment ledger.
- **`POST /bank-statement-imports`** (`{format, fileName, content}`) is
  workspace-scoped, top-level — not nested under a contract, since a
  single bank statement mixes transactions for every tenant at once.
  `content` is already UTF-8 text by the time it reaches this endpoint:
  the frontend decodes an ABO file's Windows-1250 bytes with
  `TextDecoder('windows-1250')` (Fio's CSV export is plain UTF-8)
  *before* sending, so this module never has to know about byte-level
  encoding at all. `GET /bank-statement-imports` lists every import,
  newest first; `GET /bank-statement-imports/:id/candidates` lists one
  import's own staged rows — a missing/cross-workspace id 404s the same
  way every other workspace-scoped lookup in this codebase does.
- **The "Bankovní výpisy" page** (`BankStatementImportsPage.tsx`, added
  to the sidebar's "Peníze" group next to "Platby") is the only frontend
  surface for this slice: an upload dialog with a format picker and a
  plain `<input type="file">` (this codebase's first file-upload UI —
  there is no drag-and-drop, and no precedent for one), a list of past
  imports with their parsed/staged/duplicate/skipped counts, and a
  read-only candidates table for whichever import a "Zobrazit" click
  selects. There is no editing, matching, or conversion affordance
  anywhere on this page — that UI doesn't exist until PR 3.7.
- Out of scope for this slice, do not build speculatively: automatic
  matching, a match-confirmation UI, and direct bank APIs — all PR 3.7,
  exactly as the roadmap always scoped it.

## Security deposits

The immutable deposit ledger is the source of truth for actual money held;
the required deposit on `rental_contracts` remains only the contractual term.

- No movement may make the held balance negative: this covers returns,
  deductions, negative corrections, and reversals. The database transaction
  locks the parent contract first, so this holds under concurrent entries as
  well.
- The guided closing workflow is available only once the contract has ended.
  The server checks the effective end against its own current date and rejects
  both future closing dates and client-supplied dates before that end.
  It atomically writes one reasoned `deduction` row for each retained amount
  and one `final_return` for the exact remainder, so the held balance reaches
  zero without a mutable reconciliation record.
- These generated movements share a `deposit_closing_id` (stored as
  `deposit_transactions.closing_id`). `deposit_closings` is intentionally a
  stable future target for handover and settlement documents; this milestone
  does not introduce a document domain or file storage. Closing movements
  cannot be individually reversed; a later correction/replacement workflow
  must preserve the original closing for documents already linked to it.
- **Once a contract's deposit is closed, no further deposit transaction of
  any kind may be created** — not a new receipt, correction, or reversal —
  enforced inside the same locked-contract transaction `create`/`close`
  already use, so it holds under concurrent entries too. This is the
  application-level backstop for the previous bullet: a correction to a
  closed deposit must go through the not-yet-built replacement workflow,
  never the ordinary transaction endpoint.
- **A closing's own date can never precede an already-recorded later
  transaction.** Closing settles the balance *as of* its date; accepting an
  earlier date while a later movement already exists would show a return
  happening before the receipt that funded it. Rejected the same way an
  unended contract or a future date is — before any deduction/final-return
  row is written.
- The frontend deposit ledger (`DepositLedgerSection.tsx`) mirrors this
  finality: once any transaction carries a `closingId`, "Zapsat pohyb",
  "Uzavřít kauci", and "Stornovat" are hidden rather than left to fail
  server-side, and `DepositClosingDialog`'s date field uses
  `lib/date.ts`'s `utcTodayIsoDate` (not the local-timezone `todayIsoDate`)
  for its `today` default/max, since the server's own "today" for this
  check is UTC (`Utc::now().date_naive()`) — using the browser's local date
  here would disagree with the server by a day during the UTC-to-Prague
  offset window.
- `DepositLedgerSection.tsx`'s own ledger table, and `ChargesSummaryCard.tsx`
  (the Přehled tab's read-only Poplatky summary), both use the same
  `role="table"`/`role="row"` CSS-grid-div pattern (colors, `px-5` padding,
  typography) as the Poplatky tab's own "Aktuální poplatky" table
  (`RecurringChargesSection.tsx`) — not a semantic `<table>`, and not
  `Card` — so all three look and feel the same; every grid row that has an
  adjacent right-aligned column followed by a left-aligned one (e.g. the
  deposit ledger's Částka → Důvod) needs an explicit `gap-*` on the row, or
  the two touch with no visual space at all (CSS Grid has no default
  gutter). `ChargesSummaryCard` keeps its own amber "scheduled change"
  preview (background + struck-through old amount) — a deliberately
  different feature from the Poplatky tab's own table, not a leftover
  inconsistency to remove. Every Přehled-tab card (`ChargesSummaryCard`,
  `ContractTermsCard`, and the inline "Nájemníci" card in
  `ContractOverviewTab.tsx`) is a plain bordered `<div>`, never `Card`, for
  the same `.p-6`/`.p-0` cascade-order reason `RecurringChargesSection.tsx`
  already documents — passing `p-0` to `Card` to zero out its own default
  padding never actually wins the cascade, so every one of these was
  silently rendering with an extra, unwanted 24px of padding around its
  header and body until this was caught. Their own section headings also
  all match "Poplatky"'s `text-base font-semibold` size exactly, not the
  slightly-smaller `text-[15px]` a couple of them used before.

## Utility meters

The first Phase 5 slice (`.agents/roadmap.md`'s PR 5.1) — see
`.agents/domain-overview.md` for the full entity model. Rules from this
slice apply to all future work in this area, not just its initial
implementation:

- A utility meter belongs to a property (a "main meter") or, optionally, to
  one of that property's units (a "sub-meter") — never directly to a
  tenant, the same rule "Properties and units" above already establishes
  for occupancy. `utility_meters.property_id` is always set;
  `utility_meters.unit_id` is set only for a sub-meter. Scope, `meter_type`,
  `measurement_unit`, and `decimal_places` are all fixed at creation and
  never change afterward — there is no "move meter" operation, and
  `measurement_unit`/`decimal_places` describe the physical device just as
  much as `meter_type` does, so silently changing either once readings
  exist (a later phase) would reinterpret or truncate every historical
  reading derived from them. A meter registered with the wrong scope, unit,
  or precision is corrected by archiving it and creating a new one, not by
  editing it in place. Creation is exposed as two entry points
  (`POST /properties/:property_id/meters` and
  `POST /units/:unit_id/meters`) so a client never supplies a `property_id`
  that could mismatch a unit's own property, and both reject an archived
  property/unit the same way `units::create` already rejects an archived
  property — a meter is never created active under a parent that is
  already read-only history.
- **A sub-meter's `unit_id` must belong to the exact `property_id`/
  `workspace_id` already stored on its own row — enforced by a composite
  foreign key**, `utility_meters(unit_id, property_id, workspace_id) ->
  units(id, property_id, workspace_id)`, not only application code. This
  required adding `units_id_property_id_workspace_id_unique` (a `UNIQUE
  (id, property_id, workspace_id)` constraint on `units`, additive to the
  original properties/units migration) so the composite foreign key has
  something to reference. Standard Postgres `MATCH SIMPLE` behavior means
  the check is skipped entirely when `unit_id IS NULL` (a main meter) —
  `utility_meters(property_id, workspace_id) -> properties(id,
  workspace_id)` is the separate, always-checked foreign key for that case.
- `meter_type` is a string-backed enum with stable English identifiers
  (`electricity`, `cold_water`, `hot_water`, `gas`, `heat`, `custom`) and,
  unlike `recurring_charges`' `custom` category, carries no separate
  free-text label column — a meter's required `name` field already serves
  that purpose for a `custom` meter.
- **Archiving a property or unit archives every meter that belongs to it,
  in the same transaction** (`db::properties::archive`,
  `db::units::archive`) — an archived property/unit never leaves an active
  meter behind, and this is exactly what makes the previous bullet's
  archived-parent rejection on create consistent: a parent is never
  "closed for new meters" while an old one under it stays active. A
  property's own meter-archiving update matches on `property_id` alone, so
  it covers its own main meters and every one of its units' sub-meters in
  one statement, regardless of whether `cascade_archive_units` was used.
- `status` (`active`/`archived`) and `removed_on` are deliberately
  independent facts, not one field driving the other. `status` is the
  registry-visibility lifecycle — the same archived-never-deleted
  semantics "Properties and units" already establishes; archiving a meter
  itself has no dependency-blocking check (unlike a unit/property blocking
  on an active contract) because no child table depends on a meter row
  yet. `removed_on` is a physical fact (the meter was physically taken out
  of service / replaced on-site on that date) that can be set without
  archiving the record. The active-meter listings
  (`db::utility_meters::list_active_for_property_and_workspace`/
  `list_active_for_unit_and_workspace`, mirroring
  `units::list_active_for_property`'s naming and `status = 'active'`
  filter) are what actually hides an archived meter — a removed-but-not-
  archived meter's history stays visible in them until a separate archive
  action drops it out.
- Active serial numbers are unique per workspace using a normalized
  (trimmed, case-insensitive) comparison
  (`utility_meters_active_serial_number_unique`, a partial unique index
  mirroring `units_property_id_active_name_normalized_unique`'s shape) —
  the same physical meter can't be registered twice while both records are
  active. `serial_number` itself is nullable: a landlord often doesn't have
  an old meter's serial number on hand when first registering it.
- Out of scope for this slice, do not build speculatively: meter UI,
  meter readings, consumption calculation, and replacement/rollover
  history — these land in later, focused PRs (`.agents/roadmap.md`'s PR
  5.2 onward).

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
- Do not fabricate business data (payment counts, or any property/unit/
  person/contract data beyond what the API actually returned) or imply a
  capability that isn't actually implemented yet; use neutral
  placeholders instead (e.g. "Zatím bez dat").

## Boundaries for this stage of the project

- Authentication, property/rentable-unit management, people/rental
  contracts, recurring charges, monthly obligations, one-off adjustments,
  a utility meter registry, manual payment records, automatic payment
  allocation and its manual reallocation/correction UI, a contract's
  read-only arrears/account-balance summary, and bank statement import
  staging (ABO/GPC and Fio CSV, parsed into staged candidates only) all
  exist (see "Properties and units", "People and rental contracts",
  "Recurring charges", "Monthly obligations", "One-off adjustments",
  "Payments", "Payment schedule", "Payment allocation", "Payment
  allocation review and correction", "Arrears and account balance",
  "Utility meters", and "Bank statement import staging" above), but
  there is still no
  automatic matching of a staged candidate to a contract (PR 3.7), no
  meter readings/consumption, no settlement, and no document data/tables
  yet — those land in later, focused PRs (`.agents/roadmap.md`'s Phase 3
  PR 3.7 onward, Phase 5 PR 5.2 onward, and Phase 7/8). There is still no
  public self-registration; `/register` remains a presentation-only
  placeholder, and every user is created via the `provision_user`
  administrative binary.
- No staging/production deployment configuration and no Caddy
  configuration in this repository; that belongs to a separate
  infrastructure repository. This includes serving the frontend's
  production build (`frontend/dist/`) — how that happens in staging/
  production is deferred to that repository.
