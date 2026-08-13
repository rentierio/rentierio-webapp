# Roadmap

This roadmap describes the intended delivery order for Rentierio. It is an
implementation plan, not only a list of product areas.

Every numbered `PR x.y` section below represents one intended pull request.
Bullets inside that section are acceptance criteria for that PR, not separate
pull requests. Update this document whenever priorities, domain assumptions, or
completed work change.

## Pull-request sizing guidance

The original roadmap grouped complete product areas into large vertical slices.
That produced changes that were difficult to review, test, and safely adjust.
Future work should prefer smaller, focused changes, but size is a planning
heuristic rather than a merge gate:

- Aim for roughly 800-3,000 changed lines when that produces a coherent,
  independently reviewable capability.
- Treat changed-line count as a signal, not an acceptance criterion. Count
  additions and deletions across handwritten source, tests, migrations, and
  documentation; report lockfiles and generated artifacts separately.
- Larger pull requests are acceptable when splitting would create artificial
  architectural seams, duplicate migrations, non-deployable intermediate
  states, or more review risk than keeping tightly coupled work together.
- Prefer one primary user capability, one migration set, and one main UI flow
  per PR, but combine closely related pieces when they are clearer and safer as
  one change.
- Keep each PR independently buildable, migratable, testable, and deployable
  whenever practical.
- A PR may introduce a small backend seam before its UI when that is the cleanest
  review boundary. The following PR should consume that seam; do not accumulate
  unused infrastructure.
- Do not include unrelated refactors, formatting churn, dependency upgrades, or
  documentation rewrites merely because the same files are already open.
- When a change becomes difficult to review, first consider splitting by
  behavior rather than arbitrarily by crate. A small end-to-end capability is
  generally preferred over a complete backend followed much later by a complete
  frontend.
- When a larger PR remains the better option, explain the coupling and provide a
  review guide in the PR description.
- Every PR should state what is deliberately out of scope.

## Definition of done for every implementation PR

- Workspace isolation is explicit in domain boundaries, SQL, API handlers, and
  authorization-sensitive UI behavior.
- Cross-workspace resources appear as not found.
- Domain validation and PostgreSQL constraints remain authoritative; frontend
  validation exists for user experience only.
- Migrations have a reviewed down migration when reversal is safe.
- New behavior has focused unit or component tests and integration coverage
  where persistence or authorization is involved.
- The relevant Rust, frontend, integration, and end-to-end checks pass.
- User-facing text is Czech; code, comments, commits, PR text, and technical
  documentation are English.
- No known dead code, unused API shape, or placeholder path is left behind.

## Standing product and architecture rules

- All business data belongs to a workspace and every read or mutation is scoped
  by the authenticated `workspace_id`.
- A rentable unit never directly references a current tenant. Occupancy is
  derived from rental contracts and their parties.
- People are modeled as `Person`. A person becomes a tenant through a rental
  contract, not through a permanent `Tenant` entity.
- Historical business records are archived, cancelled, terminated, finalized,
  reversed, or replaced rather than physically deleted when they may be needed
  for contracts, payments, settlements, or documents.
- Money is stored as integer minor units with an explicit currency code.
- Date-only rental concepts use one documented business timezone consistently
  in SQL, Rust, and the frontend.
- Every product area gains UI incrementally. There is no final phase that builds
  all remaining UI at once.

## Completed foundations

### Phase 0 — Repository foundation (done)

- Cargo workspace with `domain`, `db`, and `api` crates.
- CI, repository documentation, formatting, linting, tests, and repository
  conventions.

### Phase 0.5 — Runtime and local development (done)

- Typed development, staging, and production configuration.
- Taskfile workflow, PostgreSQL and Mailpit development services, Docker image,
  health/readiness endpoints, structured logging, and graceful shutdown.

### Phase 0.75 — Frontend foundation (done)

- React, strict TypeScript, Vite, Tailwind CSS, TanStack Router, TanStack Query,
  Vitest, React Testing Library, Playwright, and screenshot generation.

### Phase 0.9 — Authentication and workspace boundary (done)

- Passwordless magic-link authentication, revocable rotating sessions, manual
  provisioning, protected application routes, and real Mailpit end-to-end tests.

### Phase 1a — Properties and rentable units (done)

- Workspace-scoped properties and units, property creation wizard, CRUD and
  archival flows, and database-level cross-workspace relationship protection.

### Phase 1b — People and rental contracts (done)

Implemented in PR #7 as one larger coherent vertical slice before this roadmap
was split into smaller implementation units.

- Workspace-scoped `Person` records with contact details, date of birth,
  permanent address, notes, active/archive behavior, and archive safety.
- `Person -> ContractParty -> RentalContract -> Unit` model with multiple
  tenants per contract and exactly one primary contact.
- Contract records include an optional contract number, inclusive start and
  nullable end dates for indefinite terms, base monthly rent, currency, payment
  due day, required contractual deposit, and an optional note.
- Contract lifecycle, inclusive periods, non-overlap database constraint,
  atomic creation with inline people, editing, cancellation, and termination.
- People and contract list/detail/edit flows, five-step contract wizard, and
  unit occupancy history.
- Current/future contracts block unit and property archival.
- Lifecycle filters, current occupancy summaries, and contract actions were
  aligned during review before merge.

## Phase 2 — Recurring charges and obligations

### PR 2.1 — Charge category and recurring-charge domain (done)

- Added `domain::recurring_charge` (a `ChargeCategory` enum — rent, water,
  electricity, gas, heating, waste, cleaning, common-area electricity,
  internet, custom — plus validated, versioned, effective-dated charge
  terms) and the `recurring_charges` migration, linked to a rental contract
  by id.
- Stores amount, currency, valid-from, optional valid-to, due day, and
  whether the charge participates in settlement; only `custom` carries a
  free-text label.
- Decided and documented the single source of truth for base rent: a
  contract's own `monthly_rent_amount_minor` stays its contractual term as
  agreed at signing, while the effective `rent`-category recurring charge
  becomes the source of truth for what rent is actually due once a
  contract has one — see `CLAUDE.md`'s "Recurring charges" section and
  `.agents/domain-overview.md`'s "Resolved questions (Phase 2, PR 2.1)".
- Out of scope, as planned: API/UI, generated monthly obligations, the
  repository that creates/lists/updates charges, and preventing
  overlapping versions of the same charge — all PR 2.2's job.

### PR 2.2 — Recurring-charge CRUD (done)

- Added `db::recurring_charges` (create/list/supersede/end) and the HTTP
  API nested under a contract (`/rental-contracts/:contract_id/
  recurring-charges`, plus `/:charge_id/supersede` and `/:charge_id/end`).
- "Update" is exposed as an explicit `/supersede` action, not a `PATCH`:
  it never overwrites a version's terms in place — it closes the
  currently open version and inserts a new one carrying the same
  identity, both in one transaction, preserving history rather than
  overwriting effective amounts.
- Added `recurring_charges_no_overlapping_effective_period`, a PostgreSQL
  exclusion constraint (mirroring `rental_contracts_no_overlapping_
  occupancy`'s shape) enforcing non-overlapping effective periods for the
  same charge definition (same contract, category, and custom label) —
  the invariant PR 2.1 deliberately deferred.
- Added workspace isolation (a charge/contract from another workspace is
  always `..._not_found`, never a distinguishable forbidden response) and
  contract isolation (a charge id from a different contract in the *same*
  workspace also 404s) tests, at both the `db` and HTTP layers.
- Out of scope, as planned: the React management UI and the
  monthly-obligation engine that would turn effective charges into
  billable monthly rows — both later, focused PRs.

### PR 2.3 — Contract charge management UI (done)

- Added `frontend/src/components/recurringCharges/` (a `RecurringChargesSection`
  wired into `ContractDetailPage`, plus create/supersede/end dialogs and
  forms) and the matching `frontend/src/api/recurringCharges.ts`
  client/hooks.
- Groups a contract's flat charge list into one card per definition
  (category + custom label), shows every version — open or closed — so
  historical versions stay visible with no toggle, and puts
  "Upravit"/"Ukončit" only on the one version with `validTo === null`,
  matching what `supersede`/`end` actually accept.
- Shows the currently effective monthly total split into fixed
  (`participatesInSettlement: false`) and settleable (`true`) amounts,
  computed client-side via `lib/date.ts`'s `isEffectiveOnDate` (mirroring
  `domain::recurring_charge::is_effective_on`).
- No currency field on the create/edit forms — a charge's currency is
  always its contract's own, so the frontend fills it in automatically
  rather than exposing a choice that could only ever be wrong.
- Out of scope, as planned: monthly obligation rows and payments — both
  later, focused PRs.

### PR 2.4 — Monthly obligation engine (done)

- Added `domain::monthly_obligation` (`generate_obligations_for_period`, a
  pure function over a contract's own bounds and its recurring charge
  versions) and the `monthly_obligations` migration/`db::monthly_obligations`
  repository, plus the HTTP API nested under a contract
  (`/rental-contracts/:contract_id/obligations`, `.../obligations/generate`).
- Decided and documented the three calendar behaviors the `recurring_charges`
  migration deferred: a charge's period is bounded by the contract's own
  effective occupied window (mirroring `rental_contracts_no_overlapping_
  occupancy`'s `CASE` expression); partial months are prorated by calendar
  days relative to the full month, round-half-up, in integer minor units;
  a `due_day` of 29-31 clamps to a short month's actual last day — see
  `CLAUDE.md`'s "Recurring charges" section and `domain::monthly_obligation`'s
  module doc comment.
- Decided that the contractual-rent fallback (deferred since PR 2.1) applies
  per uncovered gap within a month, not per month — a `rent`-category charge
  covering only part of a month still leaves the rest billed at the
  contract's own `monthly_rent_amount_minor`, computed by
  `rent_coverage_gaps`.
- `generate_for_period` is idempotent (a delete-then-insert transaction per
  `(contract_id, period_start)`) and safe under concurrent execution (the
  contract row is locked `FOR UPDATE`, serializing concurrent generation
  calls and blocking any concurrent recurring-charge create/supersede/end on
  it) — verified with a real-PostgreSQL concurrency test.
- Out of scope, as planned: obligation UI, payment allocation, and
  settlements — all later, focused PRs.

### PR 2.5 — Obligation timeline and adjustments (done)

- Added `domain::adjustment` (`NewAdjustment`/`ValidatedAdjustment`,
  `AdjustmentKind::Debit`/`Credit`) and the `adjustments` migration/
  `db::adjustments` repository, plus the HTTP API nested under a contract
  (`/rental-contracts/:contract_id/adjustments`) — deliberately simpler than
  the security-deposit ledger: append-only, no reversal/correction kind, a
  mistake is corrected by recording a new, opposite adjustment with a reason
  instead.
- Reused the same cross-cutting rules PR 2.1-2.4 already established:
  workspace-isolated queries, a cancelled contract rejected outright
  (a tenancy that never started can't owe an adjustment either), the
  adjustment's currency must match its contract's, and `effectiveOn` cannot
  be before the contract's own `startsOn` (deliberately unbounded above,
  unlike a charge's `validFrom` window, since a late fee for the tenancy's
  final days is still meaningful to record shortly after it ends).
- Added the contract obligation timeline UI (`ObligationTimelineSection`: a
  month picker plus the existing PR 2.4 generate/list API, a breakdown of
  the selected month's rows) and the adjustments UI (`AdjustmentsSection`:
  list plus an add-adjustment dialog), both wired into `ContractDetailPage`.
- "Expected totals by month" and "as of a selected date" (`lib/
  obligationTotals.ts`) are computed entirely client-side from the two lists
  already fetched for the page, not a new backend aggregation endpoint — the
  same "small system" rationale `.agents/architecture.md` already applies
  elsewhere.
- Out of scope, as planned: recording incoming payments — a later, focused
  PR.
- **Later removed** (contract-detail redesign): `ObligationTimelineSection`
  and `lib/obligationTotals.ts` no longer exist. The manual "Vygenerovat"
  action this UI depended on was rejected as broken UX — obligations
  should populate on their own, not by a button click — and no automatic
  replacement exists yet. `AdjustmentsSection` and the PR 2.4 backend
  (`domain::monthly_obligation`, `POST .../obligations/generate`) are
  unaffected and still exist; only this specific frontend combination was
  removed. See CLAUDE.md's "One-off adjustments" section.

## Phase 3 — Payments, allocation, and arrears

### PR 3.1 — Manual payment records (done)

- Added `domain::payment` (`NewPayment`/`ValidatedPayment`, `PaymentMethod`:
  bank transfer/cash/card/other) and the `payments` migration/`db::payments`
  repository, plus the HTTP API nested under a contract
  (`/rental-contracts/:contract_id/payments`) — stores contract, received
  date, amount, currency, method, reference, source (currently always
  `manual`), and note.
- Mirrors the security-deposit ledger's reversal shape rather than
  `domain::adjustment`'s append-only-forever shape: a mistaken receipt is
  never edited or deleted, only reversed via a dedicated `POST
  .../payments/:payment_id/reverse` action that inserts a second row with
  the exact opposite amount, linked back via `reverses_payment_id`.
  Reversing a reversal, or reversing an already-reversed payment, is
  rejected.
- Reused the same cross-cutting rules PR 2.1-2.5 already established:
  workspace-isolated queries, a cancelled contract rejected outright, and
  the payment's currency must match its contract's. Additionally: cancelling
  a contract is now blocked while it has a non-zero *net* recorded payment
  amount, mirroring the existing held-deposit cancellation guard — a
  payment that was itself fully reversed nets to zero and does not block
  cancellation.
- Combined with PR 3.2 (below) into one PR at the requester's explicit
  direction, rather than shipping the backend alone first — noted here since
  this deviates from this file's own "frontend payment entry is out of
  scope for 3.1" line, which described the original plan before that
  direction was given.

### PR 3.2 — Manual payment UI (done)

- Added the contract payment list/entry UI (`PaymentsSection`,
  `CreatePaymentDialog`), wired into the "Předpisy a platby" tab that was
  previously a planned-only placeholder in `ContractDetailLayout`.
- A reversed payment shows a "(stornováno)" badge and a link back to the
  receipt it reverses; the net-received total sums every row's signed
  amount, so a reversed receipt's contribution nets to zero without a
  separate filtering step.
- Added component tests (`ContractPaymentsTab.test.tsx`) and updated
  `ContractTabBar.test.tsx` for the tab's new routed-link state. Real-stack
  Playwright E2E coverage (mirroring `contracts.spec.ts`) is not yet added —
  a follow-up, not blocking this UI from landing.
- Out of scope, as planned: automatic allocation and bank import.

### PR 3.2.5 — Automatic payment schedule (done)

Pulled forward from PR 3.3 (allocation) and PR 3.5 (arrears) by explicit
landlord request, immediately after PR 3.1/3.2 landed — not part of the
original plan, inserted here rather than renumbering everything after it.

- Added `domain::payment_schedule::derive_schedule_status` (paid/
  overdue/upcoming, derived fresh from expected/paid totals and today,
  mirroring `derive_temporal_state`), `db::monthly_obligations::
  generate_current_and_next_period` (the automatic replacement for the
  removed manual "Vygenerovat" button — see CLAUDE.md's "One-off
  adjustments" section for why that button was removed rather than kept),
  `db::payment_schedule::list_for_contract` (aggregates
  `monthly_obligations` into one expected total + earliest due date per
  calendar month), and `db::payments::confirm_scheduled` (records an
  ordinary receipt for a period's already-computed total).
- Added `crates/api/src/scheduler.rs`: a background daily sweep —
  deliberately the *only* background job this codebase runs (see
  `.agents/architecture.md`'s "what not to build yet") — that keeps every
  current/terminated contract's schedule generated for "this month" and
  "next month" without anyone opening a page first. The "Platby" page's
  own `GET /payment-schedule` handler also regenerates on every view, so
  a brand-new contract's schedule never waits up to 24h for the first
  sweep.
- Added the workspace-wide "Platby" page (`PaymentsOverviewPage`,
  replacing what was previously a planned-only sidebar placeholder), with
  one-click "Přišlo dnes"/"Přišlo…" (date-picker) confirmation actions.
  **Deliberately separate from a contract's own "Předpisy a platby" tab**,
  which stays exactly as PR 3.2 left it (plain ledger, manual entry,
  reversal) — the landlord explicitly did not want the schedule merged
  into the per-contract tab.
- Undoing a confirmation reuses PR 3.1's existing payment-reversal action
  unchanged; there is no separate "unconfirm" endpoint.
- Out of scope, as planned: per-charge-category confirmation (the
  landlord explicitly chose one aggregate figure per month), a
  cross-contract arrears/balance report beyond the current-month
  schedule list, and partial/split payments against a period — those
  remain PR 3.3/3.4/3.5's own scope, still to come.

### PR 3.3 — Payment allocation engine (done)

- Added `payment_allocations` (`workspace_id`, `contract_id`,
  `payment_id`, `period_start`, `amount_minor`), replacing PR 3.2.5's
  single-column `payments.covers_period_start` outright (backfilled by
  migration before the column was dropped) — a payment's amount can now
  be split across more than one calendar-month period.
- Added `domain::payment_allocation::allocate_oldest_due_first`: given an
  amount and a contract's outstanding periods (ordered oldest-due-date-
  first), fills each period's remaining balance before moving to the
  next, skipping an already-covered period, stopping once the amount
  runs out. Pure and framework-free.
- `db::payments::create` (the ad-hoc entry point) now calls this
  algorithm after inserting the receipt, allocating across whatever
  periods already have generated obligations — a small payment partially
  covers the oldest one; a large one spills into the next.
  `confirm_scheduled` is exempt (and stays exempt permanently, not just
  for now): it already targets one specific period for exactly its own
  remainder, so it can never overpay it, and writes exactly one
  allocation row.
- Any amount beyond what every already-generated period can absorb is
  left unallocated — a consequence of PR 3.2.5's own generation bound
  ("this month"/"next month" only), not a choice this PR makes; it's
  always derivable as a payment's `amountMinor` minus the sum of its
  allocations, never stored separately.
- `create`'s contract lock was upgraded from `FOR SHARE` to `FOR UPDATE`
  (matching `confirm_scheduled`'s own reasoning) so two concurrent ad-hoc
  receipts can't both read the same outstanding balance and over-allocate
  the same period. `reverse` mirrors every allocation row onto the
  reversal, negated, generalizing PR 3.2.5's single-column copy.
  `PaymentResponse.allocations` replaces the removed `coversPeriodStart`
  field.
- Out of scope, as planned: manual allocation editor and arrears UI —
  see PR 3.4/3.5 below, both still untouched by this PR. No new UI of any
  kind was added; this stays backend-only, the same shape PR 3.1 had
  before PR 3.2 added its UI.

### PR 3.4 — Allocation review and correction UI (done)

- Added `payment_reallocations`/`payment_reallocation_entries` (an
  append-only audit trail, separate from `payment_allocations` itself —
  see CLAUDE.md's "Payment allocation review and correction" section for
  why) and `db::payments::reallocate`, which replaces a receipt's entire
  current allocation with a landlord-chosen distribution in one
  transaction, scoped to that one payment's own money.
- Added `POST .../payments/:payment_id/reallocate`,
  `GET .../payments/:payment_id/reallocations` (a payment's own history),
  and `GET .../payment-allocation-periods` (the candidate periods a
  reallocation dialog offers).
- Only an unreversed receipt is eligible; a proposed period must be one
  the contract has generated obligations for; a no-op proposal (identical
  to what's already live) is rejected.
- Added `PaymentsSection.tsx`'s inline allocation/unallocated-remainder
  display, the "Přealokovat" action, `ReallocatePaymentDialog.tsx`, and a
  lazily-fetched "Historie přealokací" disclosure.
- Out of scope, as planned: bank import (PR 3.6/3.7) and the
  arrears/account-balance view (PR 3.5).

### PR 3.5 — Arrears and account balance (done)

- Added `domain::account_summary`/`db::account_summary` — a read-only
  aggregation over rows every earlier Phase 3 slice already writes
  (`monthly_obligations`, `payment_allocations`, `payments`,
  `adjustments`), never a new stored table. `compute_account_summary`
  computes `expected`/`paid`/`overdue`/`prepaid`/`unallocated` as of a
  caller-supplied date, exactly the five figures this bullet originally
  asked for; `db::account_summary::build`'s period-ledger query is the
  same one `payment_schedule::list_for_contract`'s own doc comment had
  already anticipated ("a future caller wanting a full historical view...
  can read every period without a schema change"), just with
  `payment_allocations` additionally filtered to allocations from
  payments *received on or before* the selected date — the one thing a
  genuine historical snapshot needs that `payment_schedule` (always
  "right now") never did.
- Added `GET /rental-contracts/:contract_id/account-summary?asOf=`
  (defaults to today) and the "Stav účtu" section on the "Předpisy a
  platby" tab, above the existing `PaymentsSection` — five stat tiles
  plus the full period ledger table with a per-period status badge
  (reusing `domain::payment_schedule::derive_schedule_status`, generalized
  from "today" to any `as_of`).
- Added edge-case tests for reversals (a payment received after `asOf` is
  excluded; reversing one drops the period back to overdue), adjustments
  (a debit/credit only counts once `effectiveOn <= asOf`), and partial/
  manual allocations (an overpayment beyond every generated period is
  `unallocated`; a manual reallocation, PR 3.4, can leave one period
  overdue while another is prepaid, and the summary reports both rather
  than netting them against each other).
- Out of scope, as planned: cross-contract household accounting — this
  stays a single-contract view, the same boundary PR 3.2.5's "Platby"
  page already draws for its own cross-contract listing (current periods
  only, not a historical/arrears report).

### PR 3.6 — Bank statement file import (done)

- Expanded from the originally planned single format to two, at the
  landlord's explicit request, since either could plausibly be the one
  their own bank actually exports: `domain::bank_statement_import::
  parse_abo` (the ABO/GPC fixed-width format essentially every Czech
  bank's internet banking offers) and `parse_fio_csv` (Fio banka's own
  documented CSV export, chosen for a second format because its "ID
  pohybu" column is a genuinely unique, bank-assigned transaction id —
  exact deduplication instead of a heuristic one).
- Added `bank_statement_imports`/`staged_payment_candidates` — new,
  workspace-scoped (not contract-nested) tables. Parsing and staging
  never touches `payments`/`payment_allocations` at all; matching a
  candidate to a contract is PR 3.7's job.
- `db::bank_statement_imports::create` inserts every recognized
  candidate in one transaction, using `ON CONFLICT (workspace_id,
  source_identifier) DO NOTHING` against a database-level unique
  constraint to reject a duplicate import row exactly, not
  approximately — a re-uploaded (or date-overlapping) statement counts
  as `duplicateCount`, never staged twice.
- Added `POST /bank-statement-imports` (`{format, fileName, content}`,
  `content` already UTF-8 text — the frontend decodes an ABO file's
  Windows-1250 bytes with `TextDecoder('windows-1250')` before sending),
  `GET /bank-statement-imports`, and `GET
  /bank-statement-imports/:id/candidates`.
- Added the "Bankovní výpisy" page (under "Peníze" in the sidebar): an
  upload dialog with a format picker and file input, a list of past
  imports with their parsed/staged/duplicate/skipped counts, and a
  read-only candidates table for a selected import.
- Both parsers are deliberately strict — a field that doesn't parse the
  way the module expects aborts the whole import with a specific,
  line-numbered error rather than silently guessing — since this
  codebase's own sandboxed development environment couldn't reach
  either bank's official format-specification PDF; see
  `domain::bank_statement_import`'s module doc comment for the
  verification-source transparency note this required.
- Out of scope, as planned: automatic matching, a confirmation UI, and
  direct bank APIs — all PR 3.7.

### PR 3.7 — Payment matching workflow

- Suggest contract matches from amount, reference/variable symbol, account, and
  date.
- Require confirmation for uncertain matches.
- Convert confirmed candidates into ordinary payment records through the same
  API invariants as manual entry.
- Out of scope: direct bank synchronization.

## Phase 4 — Security deposits

### PR 4.1 — Deposit ledger backend (done)

- Add deposit transactions linked to a rental contract.
- Support receipt, increase, partial return, final return, deduction, reversal,
  and correction.
- Keep required contractual deposit separate from actual money held.
- Out of scope: deposit UI and generated confirmations.

### PR 4.2 — Deposit balance UI (done)

- Add contract deposit summary and transaction history.
- Show required, received, deducted, returned, and currently held amounts.
- Add transaction entry dialogs with clear Czech explanations.
- Out of scope: PDF confirmation.

### PR 4.3 — Deposit closing workflow (done)

- Add guided final return/deduction workflow when a contract ends.
- Prevent returning more than the held balance.
- Preserve reasons and links to later handover or settlement documents.
- Out of scope: automatic accounting export.

## Phase 5 — Utility meters and readings

Meters and readings belong to a property or unit. They never belong directly to
one tenant. Contract links explain handover boundaries only.

### PR 5.1 — Meter registry backend (done)

- Added `domain::utility_meter` (a `MeterType` enum — electricity, cold
  water, hot water, gas, heat, custom — plus validated meter fields) and the
  `utility_meters` migration, `db::utility_meters` repository, and HTTP API
  nested under a property or a unit (`/properties/:property_id/meters`,
  `/units/:unit_id/meters`, plus `/meters/:meter_id` and
  `/meters/:meter_id/archive`).
- Stores name, optional serial number, measurement unit, decimal precision,
  installation date, optional removal date, and status (active/archived).
- Decided a meter's ownership shape: `property_id` always set, `unit_id`
  set only for a sub-meter, kept consistent by a composite foreign key
  (`utility_meters(unit_id, property_id, workspace_id) -> units(id,
  property_id, workspace_id)`) — see `CLAUDE.md`'s "Utility meters" section
  and `.agents/domain-overview.md`'s "Resolved questions (Phase 5, PR
  5.1)".
- Out of scope, as planned: meter UI (PR 5.2) and readings (PR 5.3
  onward).

### PR 5.2 — Meter registry UI

- Add property/unit meter list, create, detail, edit, remove, and archive flows.
- Distinguish property main meters from unit sub-meters.
- Preserve replaced meters in history.
- Out of scope: readings.

### PR 5.3 — Meter reading backend

- Add date-based readings with decimal-safe values, source, and note.
- Calculate consumption between adjacent readings.
- Reject unexplained decreases.
- Add workspace, ordering, and precision tests.
- Out of scope: reading UI and replacement exceptions.

### PR 5.4 — Reading history and entry UI

- Add meter reading history, consumption display, and new-reading form.
- Highlight missing previous readings and suspicious values.
- Add focused E2E coverage for a real meter and two readings.
- Out of scope: rollover and replacement handling.

### PR 5.5 — Meter replacement and rollover

- Add explicit replacement, reset, and rollover events.
- Allow a lower reading only when linked to one of these events.
- Preserve continuity across old and new meters without rewriting history.
- Out of scope: contract handover links.

### PR 5.6 — Contract boundary readings

- Associate existing meter readings with move-in, move-out, contract start, or
  contract termination boundaries.
- Keep ownership of the reading on the meter; the contract link is contextual.
- Expose boundary readings on contract and unit detail.
- Out of scope: complete handover protocols.

## Phase 6 — Actual utility and service costs

### PR 6.1 — Actual cost records

- Add actual cost domain/schema for supplier invoices and manually entered
  service costs.
- Store service category, covered period, amount, source, and optional property,
  unit, or meter scope.
- Out of scope: document upload and allocation.

### PR 6.2 — Actual cost CRUD UI

- Add cost list, create, detail, edit-draft, and cancel flows.
- Filter by property, category, and covered period.
- Prevent destructive edits after a cost is used by a finalized settlement.
- Out of scope: allocation calculations.

### PR 6.3 — Direct and manual allocation

- Allocate a cost directly to one unit or through explicit manual unit amounts.
- Validate that allocated totals equal the source cost.
- Store reproducible allocation rows and reasons.
- Out of scope: calculated allocation methods.

### PR 6.4 — Calculated allocation methods

- Add equal split, floor-area, person-count, and measured-consumption methods.
- Store the inputs and method version used for each allocation.
- Preview results before confirming allocation.
- Out of scope: settlement generation.

## Phase 7 — Settlements

A settlement is anchored to a rental contract. All people on that contract are
recipients through contract parties; it is not owned by one selected tenant.

### PR 7.1 — Settlement record and lifecycle

- Add draft, calculated, finalized, and cancelled settlement states.
- Store contract, period, creation metadata, and lifecycle transitions.
- Enforce one active settlement for the same contract and period where needed.
- Out of scope: calculations and UI.

### PR 7.2 — Settlement input snapshot

- Build and persist a reproducible snapshot of advances, obligations, costs,
  allocations, meter readings, contract parties, and period boundaries.
- Return validation warnings for missing or inconsistent source data.
- Out of scope: category totals and frontend preview.

### PR 7.3 — Settlement calculation engine

- Calculate category-level advances, actual costs, differences, and final refund
  or additional amount due.
- Support annual periods and settlement to an arbitrary end date.
- Add deterministic calculation tests with multiple contracts and boundary
  readings.
- Out of scope: finalization and PDF.

### PR 7.4 — Draft settlement UI

- Add settlement creation wizard, missing-data warnings, category breakdown, and
  recalculation of drafts.
- Show all contract parties as recipients.
- Out of scope: immutable finalization and document generation.

### PR 7.5 — Finalization and correction

- Make finalized settlements immutable.
- Add explicit cancellation/replacement or correction flow.
- Optionally create a resulting obligation or credit through a clearly defined
  integration boundary.
- Out of scope: PDF rendering.

## Phase 8 — Document templates and PDF generation

Documents use Markdown for authoring and Typst for controlled PDF layout. Users
cannot execute raw HTML or raw Typst.

### PR 8.1 — Landlord and workspace document profile

- Add workspace profile fields needed in documents: landlord/person or company
  name, address, registration identifiers, contact data, bank account, default
  signing place, and optional logo reference.
- Add settings API and UI with workspace isolation.
- Out of scope: templates and file upload implementation.

### PR 8.2 — Smart-field registry

- Add a typed, versioned registry of stable smart-field keys, Czech labels,
  value types, formatters, and supported document contexts.
- Cover landlord, property, unit, contract, contract party, settlement, deposit,
  and system date/place fields.
- Define party-slot binding without storing concrete person UUIDs in reusable
  templates.
- Out of scope: editor UI and rendering.

### PR 8.3 — Template persistence and versioning

- Add system and workspace-owned template metadata and immutable versions.
- Support template type, title, Markdown source, status, and smart-field schema
  version.
- Never mutate a version already used to generate a document.
- Out of scope: editor UI and PDF generation.

### PR 8.4 — Basic Markdown template editor

- Add template list/create/edit pages with a simple Markdown editor.
- Add toolbar actions for headings, bold, italic, lists, tables, separators, and
  explicit page breaks.
- Store valid Markdown without smart-field chips yet.
- Out of scope: smart-field picker and PDF preview.

### PR 8.5 — Smart-field picker and chips

- Add categorized smart-field insertion.
- Render fields as readable atomic chips such as `<Jméno nájemníka>` while
  preserving stable keys such as `{{party.primary.full_name}}`.
- Chips are inserted and deleted as a whole and cannot be edited character by
  character.
- Out of scope: real-value resolution and PDF rendering.

### PR 8.6 — Template validation and sample preview

- Validate missing, unknown, duplicate-context, and unsupported smart fields.
- Resolve templates against fictional sample data.
- Add a read-only HTML preview of supported Markdown and chip values.
- Out of scope: Typst and real contract data.

### PR 8.7 — Safe Markdown intermediate representation

- Parse the supported Markdown subset into a controlled internal AST.
- Escape all text and resolved field values.
- Support headings, paragraphs, emphasis, lists, tables, links, separators, and
  page breaks.
- Reject raw HTML, raw Typst, unsupported nodes, and unsafe links.
- Out of scope: actual Typst compilation.

### PR 8.8 — Typst layout and compilation service

- Convert the controlled AST to system-controlled Typst content.
- Add one layout with fonts, margins, headers, footers, page numbers, signature
  blocks, tables, and page breaks.
- Compile a PDF from sample data in development and CI.
- Out of scope: storing generated documents and contract-specific generation.

### PR 8.9 — Generated document storage

- Add minimal storage abstraction and generated-document metadata before any
  real document workflow depends on it.
- Store immutable PDF bytes, template version, input snapshot, generation time,
  hash, and authorized workspace owner.
- Add secure download endpoint.
- Out of scope: arbitrary user uploads.

### PR 8.10 — Rental-contract PDF generation

- Resolve a selected contract, its unit, property, landlord profile, and bound
  contract parties into smart fields.
- Generate and store an immutable contract PDF.
- Add generation action and document history on contract detail.
- Out of scope: amendments and electronic signatures.

### PR 8.11 — Contract amendment PDF

- Add amendment-specific template context and generation flow.
- Preserve reference to the original contract and amendment purpose/date.
- Do not mutate original contract PDFs.
- Out of scope: changing contract parties automatically.

### PR 8.12 — Settlement and deposit PDFs

- Generate settlement PDFs from finalized snapshots.
- Generate deposit receipt/return confirmations from ledger transactions.
- Keep each generated file immutable and linked to its source record.
- Out of scope: handover protocol.

### PR 8.13 — Template management and activation

- Add copy, archive, activate, version history, and real-record preview.
- Prevent activation of invalid templates.
- Add compatibility handling when the smart-field schema changes.
- Out of scope: collaborative editing.

## Phase 9 — Uploaded files and attachments

### PR 9.1 — Safe file upload backend

- Extend the storage abstraction for uploaded files.
- Enforce workspace ownership, size limits, allowed types, generated filenames,
  content disposition, and secure download authorization.
- Out of scope: attachment UI and virus-scanning service integration.

### PR 9.2 — Generic attachment relationships

- Attach files to properties, units, people, contracts, payments, meter readings,
  costs, and settlements through explicit typed links.
- Prevent cross-workspace attachment references.
- Out of scope: handover-event attachments and entity-specific presentation
  polish.

### PR 9.3 — Attachment UI

- Add upload, list, download, rename-metadata, and archive actions to the first
  supported entity pages.
- Reuse one attachment component and add other entity placements incrementally.
- Out of scope: OCR and automatic invoice extraction.

## Phase 10 — Keys and handover

### PR 10.1 — Unit key registry

- Add key definitions per unit with label, quantity, status, and history.
- Add unit key management API and UI.
- Out of scope: assigning keys to contracts.

### PR 10.2 — Contract key handover ledger

- Record quantities handed over and returned for a contract.
- Prevent returning more keys than were handed over.
- Show outstanding keys on contract detail.
- Out of scope: complete handover event.

### PR 10.3 — Move-in and move-out events

- Add handover event lifecycle, date, present people, notes, and unit condition.
- Keep move-in and move-out as separate records.
- Out of scope: defects, photos, meter readings, attachments, and PDF.

### PR 10.4 — Handover details

- Add the typed, workspace-safe attachment relationship now that handover events
  exist, together with defects, selected meter boundary readings, and key ledger
  references.
- Add guided handover UI with attachment management for photos and supporting
  documents.
- Out of scope: PDF generation.

### PR 10.5 — Handover protocol PDF

- Add handover smart-field context and template type.
- Generate immutable move-in and move-out protocol PDFs through the existing
  Markdown/Typst pipeline.
- Out of scope: digital signatures.

## Phase 11 — Dashboard and reporting

### PR 11.1 — Occupancy dashboard

- Add real-data cards for active properties/units, occupied/vacant units,
  upcoming starts, and contracts ending soon.
- Add links to the filtered source views.
- Out of scope: financial metrics.

### PR 11.2 — Financial dashboard

- Add overdue obligations, unallocated payments, account balances, and incomplete
  deposits.
- Keep all calculations consistent with contract ledgers.
- Out of scope: utility operations.

### PR 11.3 — Utility and settlement dashboard

- Add missing meter readings, unallocated costs, and settlements awaiting data,
  calculation, or finalization.
- Out of scope: generic report builder.

### PR 11.4 — Filters and exports

- Add shared property/unit/person/contract/period filters to reporting views.
- Add CSV exports for selected tabular reports.
- Performance-test workspace-scoped reporting queries.
- Out of scope: scheduled reports.

## Phase 12 — Collaboration and controlled access

### PR 12.1 — Public test-access requests

- Replace the presentation-only public `/register` page with a real request
  form and API for controlled test access.
- Store request email, optional name/message, creation time, status, and review
  metadata without creating a user or workspace automatically.
- Add a workspace-owner or administrator review view with approve, reject, and
  duplicate-request handling.
- Approval must continue through an explicit invitation or provisioning flow;
  submitting a request never grants access by itself.
- Out of scope: public self-registration and role management.

### PR 12.2 — Workspace invitations

- Add owner-created email invitations with expiry, acceptance, and revocation.
- Allow an approved test-access request to seed an invitation without bypassing
  the ordinary invitation and membership invariants.
- Keep public self-registration disabled.
- Out of scope: roles beyond owner/member.

### PR 12.3 — Workspace membership management

- Add member list, removal, invitation status, and safe last-owner protection.
- Add workspace switching only when the user belongs to multiple workspaces.
- Out of scope: fine-grained permissions.

### PR 12.4 — Minimal role authorization

- Add only roles justified by real workflows, initially owner, manager,
  accountant, and read-only.
- Enforce permissions in backend policies before hiding UI actions.
- Add an endpoint-by-role authorization test matrix.
- Out of scope: tenant self-service accounts.

## Later / not yet scheduled

- Tenant self-service access to selected contracts, payments, settlements, and
  meter-reading submission.
- Notifications and reminders for payments, expiring contracts, readings, and
  settlement deadlines.
- External email delivery for generated documents and reminders.
- Direct bank integrations.
- OCR or automated extraction from supplier invoices.
- Address autocomplete, maps, or cadastral integrations.
- Mobile application.
- Public commercial onboarding and billing.
- Advanced audit trail and data-retention controls.

## Immediate execution order

1. PR 5.1 (Meter registry backend) was completed out of the previously
   documented order, by explicit user choice — Phases 3-4 were deliberately
   skipped ahead of, not because they became unnecessary. Phase 2 is now
   also fully done (PR 2.5, the obligation timeline and adjustments UI,
   landed independently), so nothing from the earlier skip remains pending.
2. Phase 3, PR 3.1 and PR 3.2 (manual payment records and UI) are now also
   done, combined into one PR by explicit user choice rather than shipping
   the backend alone first. PR 5.2 (the meter registry UI — list, create,
   detail, edit, remove, and archive flows for PR 5.1's backend) remains the
   other open item from the earlier out-of-order work; either PR 5.2 or
   resuming strict numeric order at PR 3.3 (payment allocation engine) is a
   legitimate next choice — noted rather than resolved so the next session
   doesn't have to rediscover the tradeoff.
3. Continue through the remaining numbered PRs in order unless priorities or
   domain assumptions change again.
4. Update this roadmap whenever an item is completed, combined with a tightly
   coupled neighbor, split further, or reprioritized.

Do not begin a later numbered PR inside an earlier one merely because it is
convenient. When a PR becomes substantially harder to review, reconsider its
boundaries. A larger coherent PR may still proceed when splitting would create
worse intermediate states; document that reasoning and guide reviewers through
the change.
