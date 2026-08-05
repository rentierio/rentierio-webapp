# Roadmap

This roadmap describes the intended product order for Rentierio. Each phase
should land as one or more focused vertical pull requests covering domain,
database, API, frontend, tests, and documentation. Do not implement a later
phase inside an earlier phase merely because it appears convenient.

Update this file whenever priorities, domain assumptions, or completed phases
change. A stale roadmap is more harmful than no roadmap.

## Standing product and architecture rules

- All business data belongs to a workspace and every read or mutation must be
  explicitly scoped by the authenticated `workspace_id`.
- Cross-workspace resources must appear as not found.
- A rentable unit never directly references a current tenant. Occupancy is
  always derived from rental contracts and their parties.
- People are modeled as `Person`. A person becomes a tenant through a rental
  contract, not through a separate permanent `Tenant` entity.
- Historical business records are archived, cancelled, terminated, or closed;
  they are not physically deleted when they may be required for contracts,
  payments, settlements, or documents.
- Money is stored as integer minor units with an explicit currency code.
- Frontend validation is for user experience only. Rust domain validation and
  PostgreSQL constraints remain authoritative.
- Every phase includes its own UI. There is no separate late "build all UI"
  phase.

## Phase 0 — Foundation (done)

- Cargo workspace with `domain`, `db`, and `api` crates.
- CI, repository documentation, formatting, linting, tests, and repository
  conventions.
- No business logic, schema, authentication, or frontend.

## Phase 0.5 — Runtime and local development foundation (done)

- Typed and validated development, staging, and production configuration.
- `Taskfile.yml` as the standard workflow entry point.
- Local PostgreSQL and Mailpit through `compose.dev.yml`.
- Multi-stage Docker image.
- `/health`, `/ready`, structured logging, request IDs, and graceful shutdown.
- Staging and production defined only as a configuration contract; deployment
  remains in the infrastructure repository.

## Phase 0.75 — Frontend foundation (done)

- React, strict TypeScript, Vite, Tailwind CSS, TanStack Router, and TanStack
  Query under `frontend/`.
- Public landing page and separate `/app` application shell.
- Login and registration presentation placeholders.
- Vitest, React Testing Library, Playwright smoke tests, and screenshot
  generation.
- Development `/api` proxy to the Rust API.

## Phase 0.9 — Authentication and workspace boundary (done)

- Passwordless magic-link authentication.
- `users`, `workspaces`, `workspace_memberships`, `magic_link_tokens`, and
  revocable `sessions`.
- Short-lived access JWTs and rotating HttpOnly refresh sessions with replay
  detection.
- Manual user provisioning only; no public registration.
- Protected `/app` routes and complete React login flow.
- End-to-end authentication through real Mailpit email delivery.

## Phase 1 — Core rental domain

### Phase 1a — Properties and rentable units (done)

- Workspace-scoped `Property` and `Unit` domain models.
- Supported unit types: apartment, house, room, garage, commercial, and other.
- Property address, custom unit names, floors, disposition, and floor area.
- Atomic five-step property creation wizard:
  1. Basic information.
  2. Address.
  3. Unit count.
  4. Unit configuration.
  5. Review and save.
- Property and unit list, detail, edit, add, and archive flows.
- Composite database constraints preventing cross-workspace property/unit
  relationships.
- No person or tenant reference on a unit.

### Phase 1b — People and rental contracts (done)

#### People

- Workspace-scoped `Person` records (never a `Tenant` entity) with name,
  optional contact information, optional date of birth, optional permanent
  address, note, and active/archived state.
- No national identification numbers, identity document scans, or similarly
  sensitive data stored in this version.
- People list, create, detail, edit, and archive flows.
- Archived people remain visible in historical contracts but cannot be
  selected for new contracts.

#### Rental contracts

- `Person -> ContractParty -> RentalContract -> Unit` domain model — a
  person becomes a tenant only through a contract, never a direct unit
  reference.
- Multiple tenants on one contract, exactly one primary contact.
- Contract number, inclusive start/end dates, indefinite-term contracts,
  base monthly rent, currency, payment due day, required deposit amount,
  and note. Money stored as integer minor units, never floats.
- Lifecycle state (confirmed/cancelled/terminated) stored separately from
  the derived, date-based display state (upcoming/active/ended/cancelled/
  terminated) — see `domain::rental_contract::derive_temporal_state`.
- Non-overlapping occupancy-producing contracts enforced per unit at the
  PostgreSQL level (`rental_contracts_no_overlapping_occupancy` GiST
  exclusion constraint), including under concurrent creation.
- A unit or property with a current-or-future contract cannot be archived.
- REST endpoints under `/people` and `/rental-contracts` (full CRUD plus
  cancel/terminate lifecycle actions), with atomic transactional contract
  creation covering brand-new and existing people in one request.

#### Contract wizard

- Guided contract creation flow:
  1. Select or confirm the unit.
  2. Select existing people or create new people inline.
  3. Enter the rental period.
  4. Enter base financial terms.
  5. Review and save atomically.
- Inline people, the contract, and contract parties are persisted only after
  the final confirmation.
- Contract list, detail, edit, cancel, and terminate flows.
- Unit detail page showing current, future, and historical occupancy.

#### Explicitly deferred

- Service advances.
- Payment schedules and payment records.
- Actual deposit receipts and returns.
- Contract PDF generation.
- Amendments and signatures.

## Phase 2 — Recurring charges and payment obligations

Goal: define what should be paid for every contract and billing period before
recording what was actually paid.

### Phase 2a — Charge definitions

- Add versioned recurring charge definitions linked to a rental contract.
- Supported charge categories should include at least:
  - base rent,
  - water advance,
  - electricity advance,
  - gas advance,
  - heating advance,
  - waste collection,
  - cleaning,
  - common-area electricity,
  - internet or other service,
  - custom charge.
- Allow each contract to enable only the charges that apply.
- Store amount, currency, valid-from date, optional valid-to date, due-day rule,
  and settlement behavior.
- Distinguish charges that are settled against actual costs from fixed charges
  that are not reconciled.
- Preserve historical versions when amounts change.

### Phase 2b — Monthly obligations

- Generate or derive monthly obligations from active charge definitions.
- Define behavior for partial first and last months.
- Define due-date behavior when the selected day does not exist in a month.
- Show a contract-level monthly breakdown and total expected amount.
- Support manual one-off adjustments with a reason and audit-friendly history.
- Do not generate annual utility settlements yet.

## Phase 3 — Payments, allocation, and arrears

Goal: record incoming money and explain clearly which obligations it covers.

### Phase 3a — Payment records

- Add workspace-scoped payment records linked to a rental contract.
- Store received date, amount, currency, payment method, reference, note, and
  source.
- Allow manual entry first.
- Preserve corrections through explicit reversal or adjustment rather than
  destructive edits where practical.

### Phase 3b — Payment allocation

- Allocate a payment across one or more obligations.
- Support automatic oldest-first allocation and manual correction.
- Track unallocated overpayments and partial payments.
- Compute expected, paid, overdue, and prepaid amounts for a contract as of a
  selected date.
- Add contract payment history, payment detail, and arrears views.

### Phase 3c — Bank import (later within Phase 3)

- Import structured bank statement data, initially through a simple supported
  file format.
- Match payments using account, amount, variable symbol/reference, and date.
- Require user confirmation for uncertain matches.
- Do not build direct bank integrations before manual entry and import are
  stable.

## Phase 4 — Security deposits

Goal: distinguish the contractual deposit requirement from actual money held.

- Add deposit transactions linked to a rental contract.
- Support receipt, increase, partial return, final return, deduction, and manual
  correction.
- Store amount, date, reason, note, and resulting held balance.
- Show required deposit, actually received amount, deductions, returned amount,
  and current held balance separately.
- Preserve deposit history after the contract ends.
- Later document generation may use deposit transactions for settlement or
  handover documents.

## Phase 5 — Utility meters, readings, and energy data

Goal: attach physical meters and consumption history to properties or units,
not directly to people.

### Phase 5a — Meter registry

- Add `UtilityMeter` linked to either a property or a rentable unit.
- Initial meter types:
  - electricity,
  - cold water,
  - hot water,
  - gas,
  - heat,
  - custom.
- Store user-facing name, meter identifier/serial number, unit of measure,
  decimal precision, installation date, optional removal date, and status.
- Support main property meters and sub-meters on individual units.
- Preserve removed/replaced meters for history.

### Phase 5b — Meter readings

- Add timestamped or date-based readings linked to a meter.
- Store value, reading date, source, note, and optional evidence document/photo
  reference later.
- Prevent decreasing readings unless a meter replacement, rollover, or explicit
  correction explains the change.
- Calculate consumption between readings.
- Add meter detail, reading history, and new-reading UI.

### Phase 5c — Handover readings

- Allow readings to be associated with contract start, contract termination, or
  unit handover events.
- Use these boundaries later when splitting consumption between consecutive
  contracts.
- A reading remains owned by the meter/unit; the contract association only
  explains the relevant boundary.

## Phase 6 — Actual utility and service costs

Goal: record what the landlord was actually charged so advances can be
reconciled.

- Add actual cost records scoped to a property, unit, meter, supplier invoice,
  or allocation period as appropriate.
- Support costs originating from:
  - meter-based supplier invoices,
  - property-level invoices allocated across units,
  - fixed building services,
  - waste and cleaning costs,
  - custom service costs.
- Store service category, covered period, total amount, tax-inclusive amount as
  needed, allocation method, and source document reference.
- Initial allocation methods may include:
  - direct assignment to one unit,
  - measured consumption,
  - floor area,
  - number of persons,
  - equal split,
  - manual allocation.
- Allocation rules must remain explicit and reproducible.
- Do not silently recalculate finalized historical settlements after source data
  changes.

## Phase 7 — Settlements

Goal: reconcile advances against actual allocated costs for a contract and a
selected period.

### Phase 7a — Settlement calculation

- Add `Settlement` anchored to a rental contract and therefore indirectly to
  its unit and contract parties.
- A settlement is not linked directly to only one person; all tenants on the
  contract are recipients through contract parties.
- Support annual settlement and settlement to an arbitrary end date, including
  tenant move-out.
- Include:
  - settlement period,
  - advances charged or paid,
  - actual allocated costs,
  - consumption and relevant meter readings,
  - category-level differences,
  - total refund or additional amount due.
- Split property or meter consumption between contracts using explicit boundary
  readings and documented allocation rules.
- Preserve the complete calculation input snapshot.

### Phase 7b — Settlement workflow

- States should include draft, calculated, finalized, and cancelled.
- Draft settlements may be recalculated.
- Finalized settlements become immutable except through an explicit correction
  or replacement flow.
- Add settlement preview, validation warnings, finalization, and history.
- Later payment phases may create an obligation or credit from the finalized
  balance.

## Phase 8 — Document templates and PDF generation

Goal: generate consistent contracts, amendments, settlements, and protocols
straight to PDF using Typst.

### Phase 8a — Template model

- Add versioned document templates scoped either system-wide or to a workspace.
- Initial template types:
  - rental contract,
  - contract amendment,
  - settlement,
  - handover protocol,
  - deposit confirmation,
  - custom document.
- Start with system-provided templates that users may copy into workspace-owned
  variants.
- Never mutate a template version already used for a generated document.

### Phase 8b — Markdown editor with smart fields

- Build a deliberately simple Markdown-based editor rather than a full word
  processor.
- Provide toolbar actions for headings, bold, italic, lists, tables, separator,
  page break, and smart-field insertion.
- Smart fields are stored using stable keys, for example:
  - `{{property.full_address}}`,
  - `{{unit.name}}`,
  - `{{contract.starts_on}}`,
  - `{{contract.monthly_rent}}`.
- In the editor, render smart fields as readable non-editable chips such as:
  - `<Adresa nemovitosti>`,
  - `<Název jednotky>`,
  - `<Měsíční nájem>`.
- Chips may be inserted from a categorized picker and removed as a whole, but
  not edited character by character.
- For contract-party fields, allow binding a chip to a selected party slot or
  concrete contract party when generating a document. Do not store a concrete
  person UUID inside a reusable generic template.
- Provide preview values and validation for missing or unsupported fields.
- Do not allow raw HTML or raw Typst in user-authored Markdown.

### Phase 8c — Markdown to Typst to PDF pipeline

- Parse supported Markdown into a controlled intermediate representation.
- Convert the supported structure safely into Typst content.
- Insert it into a system-controlled Typst layout responsible for typography,
  margins, headers, footers, page numbers, signature blocks, and page breaks.
- Render PDF directly through Typst.
- Support at least headings, paragraphs, bold, italic, lists, tables, links,
  separators, and explicit page breaks.
- Store generated PDF, template version, rendering input snapshot, generation
  timestamp, and document metadata.
- Previously generated PDFs never change when a template or business record is
  edited later.

### Phase 8d — Template management

- List, preview, copy, edit, archive, and version workspace templates.
- Validate templates before activation.
- Provide a PDF preview against fictional sample data and against a selected
  real contract where authorized.
- Add migration or compatibility handling when smart-field schemas evolve.

## Phase 9 — File documents and attachments

Goal: manage uploaded and generated files consistently.

- Add document metadata and storage abstraction.
- Start with a simple storage implementation suitable for the selected hosting
  model; move to object storage only when justified.
- Attach files to properties, units, people, contracts, payments, meter
  readings, settlements, and handover events.
- Distinguish uploaded files from generated immutable PDFs.
- Enforce workspace isolation and safe download authorization.
- Add file-size, type, and content-disposition controls.

## Phase 10 — Keys, handover, and unit state

Goal: support the practical start and end of a tenancy.

- Add key definitions per unit, including custom labels and quantities.
- Record keys handed over and returned for a contract.
- Add handover events for move-in and move-out.
- Capture:
  - event date,
  - people present,
  - unit condition notes,
  - defects,
  - meter readings,
  - handed-over keys,
  - optional photos/documents.
- Generate a handover protocol through the document-template and Typst pipeline.
- Preserve separate move-in and move-out records.

## Phase 11 — Dashboard, reporting, and operational workflows

Goal: turn the accumulated domain data into a useful daily overview.

- Dashboard cards based only on real data:
  - active properties and units,
  - occupied and vacant units,
  - upcoming contract starts,
  - contracts ending soon,
  - overdue obligations,
  - unallocated payments,
  - missing meter readings,
  - settlements awaiting completion,
  - deposits not fully received or returned.
- Add filters by property, unit, person, contract, and period.
- Add exportable tables where useful.
- Keep reporting queries workspace-scoped and performance-tested.

## Phase 12 — Test access, roles, and collaboration

Goal: move beyond one manually provisioned landlord while preserving isolation.

- Replace the current registration placeholder with a controlled test-access
  request or invitation workflow.
- Support additional workspace members.
- Introduce minimal roles only when required by real workflows, for example:
  owner, manager, accountant, or read-only.
- Add workspace switching only when a user can actually belong to multiple
  workspaces.
- Review authorization at endpoint and UI-action level.
- Do not create tenant self-service accounts as part of landlord collaboration.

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

## Recommended immediate order

Phase 1b is done (see above). Next up:

1. Phase 2 — Recurring charges and obligations.
2. Phase 3 — Payments and arrears.
3. Phase 4 — Security deposits.
4. Phase 5 — Meters and readings.
5. Phase 6 — Actual utility and service costs.
6. Phase 7 — Settlements.
7. Phase 8 — Markdown/Typst document templates and PDF generation.
8. Phase 9 — File documents and attachments.
9. Phase 10 — Keys and handover protocols.
10. Phase 11 — Dashboard and reporting.
11. Phase 12 — Collaboration and controlled test access.
