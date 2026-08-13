# Domain Overview

This describes the business domain as currently understood. `Property`
and `Unit` (Phase 1a) are implemented in `crates/domain/src/property.rs`
and `unit.rs`; `Person` and `RentalContract`/`ContractParty` (Phase 1b)
are implemented in `person.rs` and `rental_contract.rs`; `RecurringCharge`
(Phase 2, PR 2.1) is implemented in `recurring_charge.rs`, together with
the `recurring_charges` migration; the monthly obligation engine (Phase 2,
PR 2.4) is implemented in `monthly_obligation.rs`, together with the
`monthly_obligations` migration; one-off contract adjustments (Phase 2,
PR 2.5) are implemented in `adjustment.rs`, together with the
`adjustments` migration — see `.agents/roadmap.md`. Everything
else below is still just the shared vocabulary to design toward and the
first thing to translate into `domain` crate types when its phase starts.
Treat the unimplemented parts as a starting point to refine, not a locked
spec.

## Core entities

- **Property** — a building or plot the landlord owns. Has an address
  and may contain one or more rentable units. *Implemented.*
- **Rentable Unit** (implemented as `Unit`; earlier drafts of this doc
  called it "Apartment") — a rentable unit within a property: one of
  apartment/house/room/garage/commercial/other, with an optional floor
  and size, and (eventually) its own utility meters. Not every property
  necessarily has multiple units (a single-unit property is still a
  property with one unit). *Implemented — but never with a tenant
  reference; see the rule below.*
- **Person** (implemented as `Person`; earlier drafts of this doc called
  it "Tenant") — a standalone workspace contact: name, email, phone,
  date of birth, permanent address, note. Deliberately not a `Tenant`
  entity — a person only becomes a tenant by participating in a rental
  contract as a **Contract Party** (see below), and the same person can
  be a party on more than one contract over time (renewals) or even
  concurrently (unusual but not prevented). No identity verification is
  attempted (no national ID/birth number collected). *Implemented.*
- **Contract Party** (implemented as `ContractParty`) — the join between
  a `Person` and a `RentalContract`: the only place a person and a unit
  become connected, and the reason a unit never references a tenant
  directly. Every party has a role (currently always `tenant`) and an
  `is_primary_contact` flag; a contract needs at least one party and
  exactly one primary contact. *Implemented.*
- **Rental Contract** (implemented as `RentalContract`) — the agreement
  linking one or more contract parties to a single unit for a period:
  start date, optional end date (`None` means indefinite), monthly rent
  and required deposit (integer minor units, never floats), payment due
  day, currency, and an optional contract number/note. A contract has a
  small stored lifecycle (`confirmed`/`cancelled`/`terminated`) plus a
  temporal state (`upcoming`/`active`/`ended`/`terminated`/`cancelled`)
  that is always *derived* from the lifecycle plus dates and "today" —
  never stored, never kept in sync by a scheduled job. Two contracts on
  the same unit can never overlap (enforced by a PostgreSQL exclusion
  constraint, not just application code). Once `confirmed`, a contract's
  own `monthly_rent_amount_minor`/`ends_on`/`payment_due_day` can never be
  edited directly (there is no update endpoint) — each instead has a
  single-slot **pending change** that can be proposed, edited, or
  cancelled indefinitely while the contract stays `confirmed`, until a
  future amendment-generation feature applies it; cancelling or
  terminating the contract clears all three slots. *Implemented — deposit
  and rent are recorded as terms, not as payments actually made; see
  "Payment" below.*
- **Recurring Charge** (implemented as `RecurringCharge`) — a versioned,
  effective-dated charge term linked to a `RentalContract`: category
  (rent, water, electricity, gas, heating, waste, cleaning, common-area
  electricity, internet, or a free-form custom category with its own
  label), amount and currency (integer minor units, never floats),
  inclusive `valid_from`/optional `valid_to`, a due day of the month,
  and whether the charge participates in annual settlement (Phase 7).
  Rent changes over a contract's life are expressed as a new `rent`
  charge version, not by rewriting the contract's own rent field or an
  already-closed version — see "Resolved questions" below for the
  single-source-of-truth decision this implies. A charge version is
  never overwritten in place: changing one going forward closes the
  currently open version and inserts a new one with the same identity
  (`RentalContract` + category + custom label), and non-overlapping
  effective periods per identity are enforced by a PostgreSQL exclusion
  constraint. *Implemented, including the repository, HTTP API, and React
  UI (`.agents/roadmap.md`'s PRs 2.2-2.3).*
- **Monthly Obligation** (implemented as a `db::monthly_obligations` row,
  computed by `domain::monthly_obligation::generate_obligations_for_period`)
  — a materialized, billable row: for one contract, one calendar month,
  and one charge definition (or the contract's own rent, as a fallback for
  a gap no `rent`-category charge covers), the amount owed and the date
  it's due. Generation is on-demand (`POST .../obligations/generate`), not
  automatic, and always replaces whatever was previously stored for that
  exact `(contract, month)` pair rather than accumulating duplicates — see
  "Resolved questions" below for the calendar rules (partial-month
  proration, due-day clamping, per-gap rent fallback) this computation
  applies. *Implemented, including the obligation timeline UI (PR 2.5);
  payment allocation and settlements are later, focused PRs (Phase 3
  onward).*
- **Adjustment** (implemented as `Adjustment`) — a manual, one-time debit
  (tenant owes more) or credit (tenant owes less) against a contract's
  expected totals, outside the recurring-charge/obligation machinery
  entirely — e.g. a one-off late fee, or a goodwill credit. Unlike the
  security-deposit ledger, has no reversal/correction kind: it is
  immutable and append-only, and a mistake is corrected by recording a
  new, opposite adjustment with a reason explaining the correction. Every
  adjustment requires a reason (unlike `DepositTransaction.reason`, which
  is only required for a subset of kinds), an `effective_on` date used
  for "expected totals by month"/"as of a date" purposes, and a currency
  that must match its contract's. *Implemented, including the repository,
  HTTP API, and React UI (`.agents/roadmap.md`'s PR 2.5).*
- **Payment** (implemented as `Payment`) — a manual record of money
  received against a contract: amount, currency, received date, method
  (bank transfer, cash, card, other), an optional bank reference/variable
  symbol, source (currently always `manual`), and an optional note. Lives
  entirely outside the recurring-charge/monthly-obligation/adjustment
  machinery — it records that money arrived, not what it's for. Like the
  security-deposit ledger, a mistaken receipt is never edited or deleted:
  it is reversed by a second row with the exact opposite amount, linked
  back via `reverses_payment_id`. Cancelling a contract is blocked while
  it has a non-zero net recorded amount, mirroring the held-deposit
  cancellation guard. What a payment's amount actually covers is a
  separate concept, `PaymentAllocation` (below) — a `Payment` itself only
  ever records the fact that money arrived. *Implemented, including the
  repository, HTTP API, and React UI (`.agents/roadmap.md`'s PR 3.1/3.2).
  Whether a deposit was actually received or returned remains a later,
  focused PR.*
- **PaymentAllocation** (implemented as `payment_allocations`, no
  frontend concept of its own) — the many-to-many link between a
  `Payment` and the calendar-month period(s) its amount covers: a
  `period_start`, and a signed `amount_minor` (positive for a receipt's
  contribution, negative for a reversal's, so summing nets out a reversed
  contribution automatically). A schedule confirmation
  (see "Payment schedule" below) always writes exactly one allocation row
  for the specific period it targets; an ad-hoc payment is automatically
  spread across a contract's outstanding periods oldest-due-date-first,
  partially covering one and spilling into the next if it overpays —
  `domain::payment_allocation::allocate_oldest_due_first`. Any amount
  beyond what the contract's already-generated periods can absorb is
  simply left unallocated, derivable as a payment's own `amountMinor`
  minus the sum of its allocations, never stored separately. Reversing a
  payment mirrors every one of its allocation rows onto the reversal,
  negated. *Implemented (`.agents/roadmap.md`'s PR 3.3); the manual
  review/reallocation UI landed in PR 3.4, see `PaymentReallocation`
  below.*
- **PaymentReallocation** (implemented as `payment_reallocations`/
  `payment_reallocation_entries`) — the audit trail for a manual
  correction to a receipt's `PaymentAllocation` rows: a `reason`, plus a
  before/after snapshot of exactly which periods and amounts changed.
  Deliberately a separate pair of tables from `PaymentAllocation` itself,
  which stays current-state-only (its rows are silently deleted wherever
  invalidated, never preserved as history) — see CLAUDE.md's "Payment
  allocation review and correction" section. A reallocation replaces a
  receipt's entire current allocation in one call, scoped to that one
  payment's own money; only an unreversed receipt is eligible, only
  periods the contract has generated obligations for are valid targets,
  and a no-op proposal is rejected. *Implemented, including the
  repository, HTTP API, and React UI (`.agents/roadmap.md`'s PR 3.4).*
- **Payment schedule** (not a stored entity — a derived, per-contract,
  per-month view over `MonthlyObligation` and `PaymentAllocation`) — for
  each calendar month, the sum of that month's `monthly_obligations` rows
  is "expected", the sum of `payment_allocations` rows for that month is
  "paid", and a `Paid`/`Overdue`/`Upcoming` status is derived fresh from
  those two totals plus the month's due date and today — never stored. A
  landlord confirms a month as paid with one click ("arrived today") or a
  chosen date; confirming just inserts an ordinary `Payment` receipt for
  the outstanding difference with one allocation targeting that month —
  reversing it (the existing `Payment` reversal action, unchanged) makes
  the month unpaid again with no separate "unconfirm" mechanism needed.
  `MonthlyObligation` rows for the current and next calendar month are
  generated on demand, either by a daily background sweep or by viewing
  the schedule page, so a landlord always sees what's due without ever
  clicking "Vygenerovat" themselves. *Implemented (`.agents/roadmap.md`'s
  PR 3.2.5) as a workspace-wide "Platby" page, deliberately separate from
  the unchanged contract-detail payment ledger tab.*
- **BankStatementImport** (implemented as `bank_statement_imports`) — one
  uploaded bank statement file (ABO/GPC or Fio banka CSV), workspace-
  scoped, not contract-nested: a landlord's bank account collects rent
  from every tenant at once, and matching a candidate to a specific
  contract is a separate, later concern (see `StagedPaymentCandidate`
  below). Records the format, file name, and how many recognized lines
  were newly staged, already-staged (duplicate), or deliberately skipped
  (an outgoing/debit line). *Implemented (`.agents/roadmap.md`'s PR 3.6)
  as a workspace-wide "Bankovní výpisy" page.*
- **StagedPaymentCandidate** (implemented as `staged_payment_candidates`)
  — one recognized incoming transaction from a `BankStatementImport`:
  amount, currency, received date, counterparty account/bank code, the
  three Czech payment symbols (variable/constant/specific), an optional
  description, and a `source_identifier` stable across re-uploads (Fio's
  own globally-unique "ID pohybu" for `fio_csv`; a composite of every
  identifying field, including the record's own item-identification
  number, for `abo`) that a database uniqueness constraint
  uses to reject re-staging the same real-world transaction twice. Never
  linked to a `RentalContract` or converted into a `Payment` by this
  slice — matching a candidate to a contract, and creating the resulting
  `Payment`, is PR 3.7's job. *Implemented (`.agents/roadmap.md`'s PR
  3.6).*
- **Utility Meter** (implemented as `UtilityMeter`) — a physical meter
  attached to a property (a "main meter") or, optionally, one of that
  property's units (a "sub-meter") — never directly to a tenant. Has a
  type (electricity, cold water, hot water, gas, heat, or custom), name,
  optional serial number, measurement unit, decimal precision, installation
  date, optional removal date, and status (active/archived). Scope
  (property, and optionally unit) is fixed at creation. *Implemented — a
  registry only; readings and consumption are PR 5.3 onward.*
- **Meter Reading** — a value recorded for a meter at a point in time.
  Used to track consumption between readings. *Not implemented.*
- **Annual Settlement** — a yearly reconciliation per tenant/contract:
  compares advance utility payments collected against actual costs
  (derived from meter readings and/or invoices), producing a balance
  (refund owed to tenant, or additional amount owed by tenant). *Not
  implemented.*
- **Document** — a file (contract PDF, handover protocol, invoice,
  amendment, photo, ...) attached to a property, unit, tenant, contract,
  or settlement. Needs at minimum: what it's attached to, an uploader, a
  timestamp, and storage location/reference. *Not implemented.*

A rentable unit must never directly reference a current tenant. A person
connects to a unit through Person → Contract Party → Rental Contract →
Unit — never a foreign key on the unit itself — so a unit's "current
tenant" is always derived by querying active contracts, not stored on
the unit. See `CLAUDE.md`'s "Properties and units" section.

## Relationships (Phase 1b onward reflects what's actually implemented)

```
Property 1───* Unit
Property 1───* UtilityMeter
Unit 1───* UtilityMeter
UtilityMeter 1───* MeterReading
Unit 1───* RentalContract *───* Person   (through ContractParty)
RentalContract 1───* RecurringCharge
RentalContract 1───* MonthlyObligation   (RecurringCharge 0..1───* MonthlyObligation)
RentalContract 1───* Adjustment
RentalContract 1───* Payment 1───* PaymentAllocation   (each targeting one calendar-month period)
Payment 1───* PaymentReallocation 1───* PaymentReallocationEntry   (a before/after snapshot per event)
RentalContract 1───* AnnualSettlement
(Property | Unit | Person | RentalContract | AnnualSettlement) 1───* Document
BankStatementImport 1───* StagedPaymentCandidate
```

`RentalContract *───* Person` (via `ContractParty`) was resolved as a
many-to-many, not the one-tenant-per-contract hypothesis this section
used to show — see "Resolved questions" below.

`BankStatementImport`/`StagedPaymentCandidate` are deliberately not
linked to any node above — both are workspace-scoped only, never
attached to a `Property`/`Unit`/`RentalContract`. Drawing a link from
`StagedPaymentCandidate` to `RentalContract`/`Payment` is exactly what
PR 3.7's matching workflow will add; until then, no such edge exists.

## Domain rules to capture (examples, not exhaustive)

- A contract's end date, if set, must not precede its start date.
  *Implemented.*
- Two contracts should not overlap for the same unit (`starts_on..=
  ends_on`, with an indefinite contract's `ends_on` treated as unbounded).
  *Implemented as a PostgreSQL exclusion constraint, not just an
  application-level check.*
- A payment should be attributable to a specific contract and period, so
  arrears can be computed (expected rent so far vs. paid so far).
  *Implemented for "specific contract" (PR 3.1); attribution to a
  specific period is the later payment-allocation PR (3.3).*
- A meter reading's value should not be lower than the previous reading
  for the same meter (absent a meter replacement, which needs its own
  handling).
- An annual settlement is scoped to a contract and a calendar year (or
  the portion of the year the contract was active).
- A recurring charge version's `valid_to`, if set, must not precede its
  `valid_from`. *Implemented.*
- Only a `custom`-category recurring charge carries a free-text label;
  every other category is already a stable, named concept and must not
  carry one. *Implemented.*

## Resolved questions (Phase 1b)

- **Can a single rental contract cover multiple units, or is it always
  one contract per unit per tenant?** Resolved: one contract always
  belongs to exactly one unit, but a contract can have *multiple*
  parties (e.g. a couple renting together) — the many-to-many direction
  is contract-to-person, not contract-to-unit.
- **Do former tenants and ended contracts need to remain queryable
  indefinitely?** Resolved: yes. Contracts are never deleted, only
  transitioned to `cancelled`/`terminated`; archiving a person never
  touches their contract history.

## Resolved questions (Phase 2, PR 2.1)

- **Once recurring charges exist, is a contract's own
  `monthly_rent_amount_minor` or a `rent`-category recurring charge the
  single source of truth for base rent?** Resolved: `RentalContract
  .monthly_rent_amount_minor` stays the contractual rent as agreed at
  signing — a historical term, never rewritten when rent later changes,
  the same treatment as `required_deposit_amount_minor`. The
  `rent`-category `RecurringCharge` version effective on a given date
  (`domain::recurring_charge::is_effective_on`) is the source of truth
  for what rent is actually due on that date; code falls back to the
  contract's own field whenever no `rent` charge is effective on that
  specific date (none yet, a first version starting later, or a gap
  between versions). A rent change is always a new `rent` charge
  version, never a mutation of the contract row or an already-closed
  version. See `CLAUDE.md`'s "Recurring charges" section for the
  durable rule this implies for every later PR that needs "the current
  monthly rent".

## Resolved questions (Phase 2, PR 2.4)

- **How does a charge's effective period interact with the end of a
  tenancy, when a charge's own `validTo` is left deliberately unbounded
  past the contract?** Resolved: bounded by the contract's own effective
  occupied window when generating obligations — `starts_on..=
  terminated_on` once terminated, `starts_on..=ends_on` otherwise
  (unbounded above when `ends_on` is `None`) — the same window
  `rental_contracts_no_overlapping_occupancy`'s `CASE` expression already
  uses. A charge's stored `validTo` itself stays unbounded; only
  obligation *generation* clips to the contract's window.
- **What is partial first/last month behavior, and due-day behavior for
  short months?** Resolved: partial months are prorated by calendar days
  relative to the *full* month's day count (round-half-up, integer minor
  units, never a float) — a charge version covering the whole requested
  month is billed at its exact amount, never a drifted "31/31 proration".
  A `due_day` of 29-31 clamps to a shorter month's actual last day (a
  due day of 31 in April resolves to April 30th), not a rollover into the
  next month or a skipped charge.
- **Does the contractual-rent fallback (deferred since PR 2.1) apply per
  month, or per uncovered gap within a month?** Resolved: per gap. A month
  with a `rent`-category charge covering only part of it (started or
  ended mid-month, or two versions leave a gap between them) still owes
  the contract's own `monthly_rent_amount_minor` for exactly the
  uncovered days — never the whole month just because *a* rent charge
  existed somewhere in it, and never omitted just because *some* rent
  charge did too.
- **How is generation made idempotent and safe under concurrent
  execution?** Resolved: `generate_for_period` locks the parent contract
  row `FOR UPDATE`, then deletes and reinserts every obligation row for
  that exact `(contract_id, period_start)` in one transaction. The
  exclusive lock serializes concurrent calls for the same contract (so
  their delete-then-insert pairs can never interleave) and also blocks
  any concurrent recurring-charge create/supersede/end on it (each of
  those takes only a `FOR SHARE` lock on the contract first), so the
  charges read during generation are a consistent snapshot. Verified with
  a real-PostgreSQL test running two `generate_for_period` calls
  concurrently and asserting no duplicate rows.
- **What happens to obligations already generated for a contract that is
  then cancelled?** Resolved: `rental_contracts::cancel` deletes them, in
  the same transaction as the status change. Generation itself already
  refuses a cancelled contract outright, so without this, obligations
  generated ahead of time for a future contract (cancellation is only
  ever allowed before a contract's `startsOn`) would survive its
  cancellation with no way to clear them again — a cancelled tenancy
  never started, so it must never still appear to owe one.
- **What happens to obligations already generated when a contract is
  terminated or edited instead?** Resolved the same way: since
  generation never refreshes a row on its own, the write path that makes
  the row's terms wrong is what clears it. `terminate` deletes every
  obligation from the termination month onward (that month needs
  re-proration to the now-shorter window; every later month no longer
  exists at all). `update` deletes every obligation for the contract
  whenever a field the calculation reads (`startsOn`, `endsOn`,
  `monthlyRentAmountMinor`, `currencyCode`, `paymentDueDay`) actually
  changes — never on a metadata-only edit, which would defeat the point
  of on-demand generation being sticky until something relevant changes.
- **The same question, for a recurring charge's own coverage changing
  instead of the contract's terms.** Resolved identically:
  `db::recurring_charges::create`/`supersede`/`end` each delete every
  obligation for the contract from the earliest month their change could
  affect — `create`/`supersede` from the new/superseding version's
  `validFrom` month onward (an earlier month's terms are unchanged),
  `end` from `endingValidTo`'s month onward. A Codex review on PR #74
  caught the gap for `end` specifically; the identical fix was applied to
  `create`/`supersede` for the same underlying reason rather than leaving
  them with the same unaddressed hole.

## Resolved questions (Phase 2, PR 2.5)

- **Should an adjustment support a reversal/correction kind like the
  security-deposit ledger's `DepositTransactionKind::Reversal`/
  `Correction`?** Resolved: no — deliberately simpler. An adjustment is
  immutable, append-only history; a mistake is corrected by recording a
  new, opposite adjustment with a reason explaining the correction, not a
  dedicated reversal action. Nothing in the roadmap's acceptance criteria
  asked for one, and the deposit ledger's reversal machinery exists to
  solve a problem (an auditable link back to a specific voided
  transaction, held-balance recalculation) an adjustment doesn't have.
- **Where should "expected totals by month" and "as of a selected date"
  be computed — a new backend aggregation endpoint, or client-side?**
  Originally resolved as entirely client-side (`obligationTotals.ts`,
  combining the monthly-obligations and adjustments lists), but the UI
  built on top of it required a manual "Vygenerovat" action to populate
  monthly obligations in the first place — rejected as broken UX in the
  contract-detail redesign and removed outright (see CLAUDE.md's "One-off
  adjustments" section). Re-resolved, for good, by Phase 3, PR 3.5's
  `domain::account_summary`/`db::account_summary`: a real backend
  aggregation endpoint, computed on demand from whatever obligations
  already exist (no manual generation button, and no automatic
  generation triggered by this endpoint either — see "Resolved questions
  (Phase 3, PR 3.5)" below) rather than a client-side combination of two
  already-fetched lists.
- **Should an adjustment's `effectiveOn` be bounded above by the
  contract's `endsOn`/`terminatedOn`, the way a monthly obligation's
  charge period is?** Resolved: no, deliberately left unbounded — a late
  fee or goodwill credit for the tenancy's final days is still meaningful
  to record shortly after it ends, and (unlike a monthly obligation) an
  adjustment isn't priced against a coverage window that could
  double-count or omit days. Only the lower bound (not before the
  contract's own `startsOn`) is enforced, mirroring
  `domain::recurring_charge::validate_new_charge_starts_on_or_after_
  contract`'s reasoning for a charge's `validFrom`.
- **What happens to adjustments already recorded against a contract that
  is then cancelled** — the same question PR 2.4 resolved for monthly
  obligations? Resolved the same way: `rental_contracts::cancel` deletes
  them too, in the same transaction as the status change. Because an
  adjustment's `effectiveOn` has no upper bound check against "today"
  (only the lower bound above), one can already exist against a
  still-upcoming contract before it is ever cancelled — without this fix
  (caught by a Codex review on PR #77), a cancelled tenancy that never
  started would still appear to owe one. `terminate`/`update` do not get
  the same treatment: a terminated or edited contract's tenancy did
  actually happen, so its existing adjustments remain valid history.

## Resolved questions (Phase 3, PR 3.2.5)

- **Should a landlord confirm payment per charge line, or one aggregate
  figure per month?** Resolved: aggregate per month — the schedule sums
  every `monthly_obligations` row for a `(contract, period)` into one
  expected figure, and confirming pays that whole figure at once. A
  landlord thinks "did August's rent come in", not "did the parking fee
  line item come in separately from the rent line item".
- **Should the schedule/confirm UI live inside the contract detail
  (alongside the existing payment ledger tab), or as its own page?**
  Resolved, after a correction mid-implementation, as its own page — the
  sidebar's "Platby" item, previously a placeholder, now routes to a
  workspace-wide schedule across every current contract. The
  contract-detail "Předpisy a platby" tab keeps exactly what it already
  had (the payment list and reversal action) and gained no schedule UI of
  its own.
- **Does confirming a scheduled month need a new domain concept, or can
  it reuse `Payment`?** Resolved: reuse `Payment` outright. Confirming
  inserts an ordinary receipt for the outstanding amount with
  `coversPeriodStart` set to that month; the existing reversal action
  (unchanged) is what "undo a confirmation" turns out to already mean,
  once the reversal row copies `coversPeriodStart` from the payment it
  reverses (without that copy, a reversed scheduled payment would still
  count as paid — caught during implementation, not left as a bug).
- **How does `MonthlyObligation` generation happen without a landlord
  ever clicking "Vygenerovat" — the exact manual step PR 2.5 removed as
  broken UX?** Resolved with this codebase's first background job: a
  daily sweep (`api::scheduler`) generates the current and next month for
  every confirmed/terminated contract regardless of who's looking, and
  viewing the Platby page generates the same window for its own
  workspace's contracts too, so a schedule is always populated whether or
  not the sweep has run yet that day.

## Resolved questions (Phase 3, PR 3.3)

- **Does `payments.covers_period_start` (PR 3.2.5's single nullable
  column) still work once a payment's amount needs to be split across
  more than one period?** Resolved: no — replaced outright with a proper
  many-to-many `payment_allocations` table (`payment_id`, `period_start`,
  `amount_minor`), backfilled from every existing `covers_period_start`
  value before the column was dropped. A single column could only ever
  represent "this whole payment covers this one period"; PR 3.3's own
  requirement (an ad-hoc receipt overpaying one period and spilling into
  the next) needs a row per period, not per payment.
- **Does an ad-hoc receipt's automatic allocation need a general "spread
  this across periods" mode for `confirm_scheduled` too, or is that
  entry point exempt?** Resolved: exempt, permanently, not just for now.
  A schedule confirmation already targets one specific period and its
  amount is always defined as exactly that period's own remainder, so it
  can never overpay it — the oldest-due-first algorithm
  (`domain::payment_allocation::allocate_oldest_due_first`) only ever
  runs for the ad-hoc entry point (`db::payments::create`), which has no
  period attached at all.
- **What happens to an ad-hoc payment's amount beyond what every
  already-generated period can absorb?** Resolved: left unallocated,
  derivable as the payment's own `amountMinor` minus the sum of its
  allocations — not because this slice chose to leave it unapplied, but
  because the payment schedule (PR 3.2.5) only ever generates "this
  month" and "next month" ahead of time; there is nothing further to
  allocate to until a later sweep or page view generates the next
  period. No new "unallocated" field was added anywhere.

## Resolved questions (Phase 3, PR 3.4)

- **Does a manual reallocation need its own audit trail, or does
  `payment_allocations` itself become the history once a landlord starts
  editing it?** Resolved: a separate, dedicated audit trail
  (`payment_reallocations`/`payment_reallocation_entries`), not a redesign
  of `payment_allocations` into immutable history. That table's rows
  already get silently deleted at several existing sites whenever the
  obligations they were computed from become invalid (see "Payment
  allocation" in CLAUDE.md) — turning it into permanent history would have
  meant reworking every one of those sites for a table that was never
  designed to be permanent. The audit trail lives entirely in its own
  before/after snapshot instead, written in the same transaction as the
  live `payment_allocations` delete-and-reinsert.
- **Can a reallocation move money between two different payments, or only
  redistribute one payment's own amount across periods?** Resolved: the
  latter only. The roadmap's "within the same contract" wording could read
  either way; scoping it to one payment at a time is simpler, keeps every
  validation bounded by that payment's own `amountMinor`, and matches how
  the automatic algorithm (PR 3.3) already treats each payment
  independently. A landlord who wants to move money between two payments
  reallocates each one separately.
- **Is the "sum can't exceed the payment's amount" check pure domain
  validation, like the rest of a reallocation's shape?** Resolved: no —
  it depends on the payment row's own `amountMinor`, which only the
  database has, so it's a separate function
  (`validate_reallocation_total_within_payment_amount`) that `db::
  payments::reallocate` calls against the row it has already locked,
  mirroring the exact split `domain::payment::
  validate_payment_currency_matches_contract` already uses for a payment's
  currency check.
- **Can a reversal, or an already-reversed receipt, be reallocated?**
  Resolved: no, neither. A reversal only ever mirrors its own target's
  allocations, so it has nothing of its own to redistribute; reallocating
  an already-reversed receipt would desync from the reversal's own
  already-mirrored rows, since `reverse` only mirrors a payment's
  allocations at the moment it's reversed, not continuously.

## Resolved questions (Phase 3, PR 3.5)

- **Does an arrears/account-balance view need a new stored entity —
  a "statement" or "balance" row?** Resolved: no. Every figure it reports
  (expected, paid, overdue, prepaid, unallocated) is derivable, on
  demand, from rows four earlier slices already write
  (`monthly_obligations`, `payment_allocations`, `payments`,
  `adjustments`) — the same "derive on demand, never store a
  background-maintained cache" rule `rental_contract::
  derive_temporal_state` and `payment_schedule::derive_schedule_status`
  already established. Storing a "balance" row would need its own
  invalidation logic duplicating every existing site that already
  invalidates `monthly_obligations`/`payment_allocations`, for a value
  that costs nothing to recompute.
- **Can `payment_schedule::list_for_contract` just be reused directly for
  a historical "as of" report, since its own doc comment already
  anticipated this?** Resolved: no, not directly — that query answers
  "what's true right now", with no date parameter at all. A genuinely
  historical snapshot needs one more filter `payment_schedule` never
  needed: `payment_allocations` must be restricted to allocations whose
  own payment was received on or before the selected date, or a payment
  recorded *after* that date would incorrectly appear to have already
  been received "as of" an earlier one. `db::account_summary::
  period_ledger` is therefore its own query, structurally close to
  `list_for_contract` but not the same one.
- **Should a period's `overdue`/`prepaid` bucketing use its own
  `ScheduleStatus`, since that's already computed for the display
  badge?** Resolved: no. `ScheduleStatus::Paid` wins over the due-date
  check regardless of whether the period was paid before or after its
  due date (`derive_schedule_status`'s own "paid regardless of due date"
  rule) — so a period paid weeks ahead of schedule reports `Paid`, not
  `Upcoming`. Bucketing by status would silently misclassify that
  prepayment as `expected`/settled rather than `prepaid`. The account
  summary compares `dueOn` to `asOf` directly for its own five figures,
  and only uses `ScheduleStatus` for the period ledger's own display
  badge, where "Paid" is exactly the right thing to show regardless of
  timing.
- **Do adjustments get their own "overdue" treatment once effective?**
  Resolved: no — an adjustment has no due-date concept at all (see
  "Resolved questions (Phase 2, PR 2.5)" above), so there is no calendar
  moment at which an already-effective adjustment could "become"
  overdue the way an unpaid recurring-charge period does. It folds into
  `expected` the moment `effectiveOn` passes, and `overdue` stays a
  purely period-based figure, never touched by adjustments.

## Resolved questions (Phase 3, PR 3.6)

- **The roadmap originally called for one documented format — why two?**
  Resolved: expanded to ABO/GPC *and* Fio banka CSV at the landlord's
  explicit request, since either could plausibly be what their own
  bank's internet banking actually exports, and picking only one risked
  building a feature nobody could use. Both share the same domain result
  type (`ParsedStatement`/`ParsedCandidate`) and the same staging tables,
  so adding the second format cost a second parser function, not a
  second pipeline.
- **Does a staged import need its own new table, or can it reuse
  `payments`?** Resolved: a new, workspace-scoped pair of tables
  (`bank_statement_imports`/`staged_payment_candidates`), never
  `payments`. A staged candidate is explicitly *not yet* a payment — it
  hasn't been matched to a contract, and might never be (e.g. it belongs
  to a tenant not yet in the system, or turns out to be a duplicate/
  misread line). Writing it into `payments` first and "fixing it later"
  would mean a landlord's real ledger briefly contains unverified,
  unmatched rows; staying in a separate staging table means the ledger
  itself is never at risk. This mirrors what `payments.source`'s own
  migration comment had already anticipated for this exact PR.
- **How is "the same transaction, re-uploaded" detected exactly, rather
  than heuristically?** Resolved: a `source_identifier` stable across
  re-parsing the same input, enforced unique per workspace by a database
  constraint (`staged_payment_candidates_source_identifier_unique`), not
  an application-level check. For `fio_csv`, this is Fio's own
  bank-assigned "ID pohybu" — already globally unique, so deduplication
  is exact. ABO's `source_identifier` is instead a composite of every
  field that together identifies one real-world transaction (account,
  the record's own item-identification number, amount, currency,
  references, date) — this composite is what makes two transactions
  differing in any of those fields collide-free, but it is *not* backed
  by any primary-source-verified guarantee that the item-identification
  number itself is globally unique the way Fio's own field explicitly
  is (see the verification-source caveat in
  `domain::bank_statement_import`'s own doc comment) — a real ABO export
  should still be tested before trusting this in production.
- **Does an outgoing (debit) or correction (storno) line get staged as a
  candidate too?** Resolved: no — only a plain incoming credit becomes a
  `StagedPaymentCandidate`; a debit or storno line is recognized (so it
  still counts toward `parsedLineCount`/`skippedCount`) but deliberately
  not staged. Reconciling a correction against a candidate that might
  already have been matched to a contract needs PR 3.7's matching
  infrastructure, which doesn't exist yet — staging a debit/storno line
  now would just create a row nothing could safely act on.
- **How was correctness verified without access to either bank's own
  format specification?** Resolved, and documented as a known caveat
  rather than hidden: this codebase's own development sandbox couldn't
  reach either bank's official PDF, so the ABO field layout is
  cross-checked against a real, published open-source parser's source
  instead, and the Fio CSV column list against multiple independently-
  converging secondary descriptions. Both parsers are deliberately
  strict — an unexpected field aborts the whole import with a specific,
  line-numbered error rather than silently guessing — so a real-world
  mismatch surfaces as an obvious rejection, not quietly wrong financial
  data. See `domain::bank_statement_import`'s module doc comment.
- **ABO is a single-byte-per-character (Windows-1250) format — does that
  matter once the file is decoded into a Rust `String`?** Resolved: yes,
  critically. A Czech diacritic is multi-byte in UTF-8 but was exactly
  one byte/character in the original encoding, so byte-slicing a decoded
  `String` at the spec's own character offsets would silently misalign
  every field after the first diacritic. `parse_abo` slices by
  `Vec<char>` position instead, verified by a dedicated test with a
  diacritic in an earlier field.
- **Fio's CSV export lets a user choose which columns to include — does
  the parser assume a fixed column order the way ABO assumes fixed
  character positions?** Resolved: no. `parse_fio_csv` reads the header
  row and looks up each column it needs by name, so a column's position
  in the file (or a column's absence entirely, for an optional field)
  never matters — only the three columns the algorithm actually can't
  proceed without (`ID pohybu`, `Datum`, `Objem`) are required at all.

## Resolved questions (Phase 5, PR 5.1)

- **A meter can belong to a property or one of its units — how is that
  represented, and how is the property/unit pair kept consistent?**
  Resolved: `property_id` is always set; `unit_id` is set only for a
  sub-meter. A composite foreign key,
  `utility_meters(unit_id, property_id, workspace_id) -> units(id,
  property_id, workspace_id)`, guarantees a sub-meter's unit really
  belongs to the exact property/workspace stored on the same row —
  Postgres's standard `MATCH SIMPLE` behavior skips this check entirely
  when `unit_id IS NULL`. This required adding
  `units_id_property_id_workspace_id_unique` to `units` so the composite
  foreign key has something to reference.
- **Does a meter's registry status (active/archived) also track whether
  it's been physically removed/replaced?** Resolved: no, they're
  independent. `status` is the same archived-never-deleted
  registry-visibility lifecycle every other entity has; `removed_on` is a
  separate physical fact that can be set without archiving the row, so a
  removed-but-not-yet-archived meter's history stays visible in the
  default list.
- **Does a `custom` meter type need its own free-text label, the way
  `RecurringCharge::Custom` does?** Resolved: no — a meter already has a
  required `name` field for every type, so a second free-text column would
  be redundant.
- **Is `serial_number` required, given the roadmap only calls out removal
  date as explicitly optional?** Resolved: nullable. A landlord often
  doesn't have an old meter's serial number on hand when first registering
  it in the system, and requiring it would block that common case.
- **Are `measurement_unit` and `decimal_places` editable after creation,
  like name/serial number/dates, or fixed like `meter_type`?** Resolved:
  fixed. Both describe the physical device just as much as `meter_type`
  does; once meter readings exist (a later phase), silently changing
  either would reinterpret or truncate every historical reading computed
  from them. A mis-registered meter is corrected by archiving it and
  creating a new one, not by editing it in place.
- **Does an archived meter still appear in the "meters for this property/
  unit" list, and does archiving a property or unit do anything to its
  meters?** Resolved, as one consistent answer to both halves: an archived
  meter drops out of `list_active_for_property_and_workspace`/
  `list_active_for_unit_and_workspace` (mirroring
  `units::list_active_for_property`'s "active" naming and filter), and
  `properties::archive`/`units::archive` archive every meter belonging to
  the property/unit being archived, in the same transaction. Without the
  second half, an archived property could strand an active meter whose
  serial number then stays reserved workspace-wide with no discoverable
  owner in any UI list built against the first half.
- **Can a new meter be created under an already-archived property/unit?**
  Resolved: no — `create_for_property`/`create_for_unit` reject an
  archived parent exactly like `units::create` already rejects an archived
  property, keeping the previous bullet's cascade meaningful: a parent
  never re-gains an active meter once archiving has cleared them all away.

## Deliberately open questions

These still need answers (from the landlord/user, not invented) before
they're worth encoding in the schema:

- How are utility costs actually billed to the landlord (per-property
  invoices to allocate, or direct per-unit metering)?

Resolve these with the user before building the schema; don't guess and
bake in an assumption that's expensive to unwind later.
