# Backend spec: Dokumenty and Předání a klíče

**Status: specification only. Nothing in this file is implemented by the
contract-detail redesign PR that introduced it.** That PR ships the full
tabbed frontend (`README.md` in this folder) against today's real APIs, plus
placeholder tabs for Dokumenty and Předání a klíče — this document exists so
the *next*, separate PR(s) implementing those two tabs' real backend have a
concrete target instead of re-deriving one from the design mockups. It
translates `README.md`'s §5 (Dokumenty tab), §6 (document generation
wizard), and §7 (Předání a klíče tab) into request/response shapes and data
model notes, cross-referenced against `.agents/roadmap.md`'s Phase 8
(documents/Typst) and Phase 10 (keys/handover) — it adds the concrete shapes
the roadmap's own prose doesn't spell out yet, it does not re-derive what
that prose already says.

Confirmed before writing this (see the redesign PR's own research): zero
code exists anywhere in `crates/` for documents, templates, amendments,
handover, or keys. Phase 8 and Phase 10 are both 0% done. Per the roadmap's
own "Immediate execution order" note, neither is next in line (PR 5.2 or
PR 3.1 are) — this spec is preparation for whenever that changes, not a
claim that it's next.

## 1. Dokumenty tab and generation wizard → Phase 8

Maps to PRs 8.1–8.11. The wizard (`README.md` §6) is the first UI that
actually needs PRs 8.1–8.5 (profile, smart-field registry, template
persistence, editor, chip picker) to already exist — it's a consumer of all
of them at once, not a new slice of its own.

### 1.1 Article toggle/edit model (the wizard's left column)

A generated document's *instance* data — which template articles are
on/off, per-article overridden wording, and custom articles — must be
stored separately from the *template* it was generated from (PR 8.3's own
immutability rule: a template version already used to generate a document
is never mutated). Proposed shape, part of the draft a `POST
.../documents/drafts` call creates and `PATCH .../documents/drafts/:id`
updates:

```jsonc
{
  "templateVersionId": "uuid",
  "articles": [
    {
      "templateArticleId": "uuid",   // null for a custom article
      "enabled": true,
      "overriddenBody": null,        // markdown string once edited, else null (= use template wording)
      "position": 3                  // only meaningful for custom articles ("zařazen za článek VI.")
    }
  ],
  "attachments": [
    { "key": "evidencni_list_platby", "enabled": true },
    { "key": "domovni_rad", "enabled": false }
  ]
}
```

- `overriddenBody` uses the same smart-field chip syntax PR 8.5 defines
  (`{{party.primary.full_name}}`), resolved the same way at generation time
  as unedited template text — the frontend's chip rendering is presentation
  only, the stored source is always the stable-key Markdown.
- "Vrátit znění ze štítu" is purely a client-side action (discard
  `overriddenBody`, re-show the template's own text) — no dedicated
  endpoint needed.
- A draft is per-contract, not per-template — `GET
  .../rental-contracts/:id/documents/drafts` returns a single draft object
  (`null` if none open), never an array: at most one open draft per
  contract, mirroring `recurring_charges`' "one open version" shape.

### 1.2 "+ Nový dodatek" dialog's two paths

Both paths land in the same wizard (`README.md` §6), pre-filled
differently:

- **Ze změny podmínek**: the dialog needs to know the pending, unacknowledged
  charge change to prefill amount/date/article. This is the same computation
  the frontend's `resolveChargeGroupDisplay` (already shipped, pure
  client-side — see `chargeCategoryOptions.ts`) performs today for the
  amber "změna od"/"od" row treatment — the backend does **not** need a new
  endpoint for detecting the change itself. What it does need is somewhere
  to record `Nechat bez dodatku`'s acknowledgement (§1.3 below), since
  without it this option would never stop being offered for the same
  change.
- **Prázdný dodatek**: no prefill; the wizard opens with only the
  system-supplied header/footer articles (contract number, parties,
  signing date/place) and zero body articles.

### 1.3 Change acknowledgement ("Nechat bez dodatku")

Needs a small, append-only table — not a mutable flag on the charge —
mirroring this codebase's existing preference for immutable history over
in-place state (`domain::adjustment`'s own reasoning applies here nearly
verbatim):

```sql
-- Every other table that references recurring_charges from a workspace-
-- scoped row does so through a composite FK to (id, workspace_id), never a
-- bare `recurring_charge_id` — see recurring_charges' own FK to
-- rental_contracts for the pattern, and utility_meters' own added
-- `units_id_property_id_workspace_id_unique` for precedent on adding the
-- unique constraint a composite FK needs when the referenced table didn't
-- already have one. recurring_charges itself only has a plain PRIMARY KEY
-- on `id` today, so this migration must add that constraint first:
alter table recurring_charges
  add constraint recurring_charges_id_workspace_id_unique unique (id, workspace_id);

create table recurring_charge_change_acknowledgements (
  id uuid primary key default gen_random_uuid(),
  workspace_id uuid not null references workspaces (id) on delete cascade,
  recurring_charge_id uuid not null,
  created_at timestamptz not null default now(),
  constraint recurring_charge_change_acknowledgements_charge_id_workspace_id_fkey
    foreign key (recurring_charge_id, workspace_id)
    references recurring_charges (id, workspace_id)
);
```

The banner's suppression check is: does an acknowledgement exist for this
charge (`recurring_charge_id`)? A charge identity (`contract_id`/category/
`custom_label`) never changes across `supersede` calls, but the FK target
here is intentionally the specific *version* row — the same one whose
`valid_from` the pending-change UI is currently showing (`resolveChargeGroupDisplay`'s
`replacedVersion`'s `id`) — not the identity, so a later supersession
naturally means a different `recurring_charge_id` (the new version's own
row) with no acknowledgement yet, and the banner reappears for it correctly
without needing a separate `valid_from` column to distinguish versions:
the version row itself already does.

### 1.4 Draft save/resume and the immutability rule

- `Uložit jako koncept` is exactly the `PATCH .../documents/drafts/:id`
  above — draft state already round-trips through the normal save path, no
  separate "save" concept.
- Once `POST .../documents/drafts/:id/generate` succeeds (PR 8.10/8.11), the
  resulting `GeneratedDocument` row (PR 8.9's storage) is immutable and the
  draft it came from is consumed/closed — `Upravit koncept` is only ever
  offered while a document is still a draft, matching `README.md`'s own
  "signed documents never regenerate" rule. Marking a document
  `signed` (vs. staying in a `generated, awaiting signature` state) is a
  separate, explicit action — `POST .../documents/:id/mark-signed` — not
  inferred from anything else, since there's no e-signature integration
  (explicitly out of scope per PR 8.10/8.11) and someone has to say a wet
  signature actually happened.
- `Nahrát vlastní podepsaný sken` is a `GeneratedDocument` row with no
  `templateVersionId`/`inputSnapshot` (both nullable) and a `source: "upload"`
  discriminant instead of `"generated"` — sharing one table with generated
  PDFs (both are "the documents that exist for a contract," and the
  Dokumenty tab timeline renders them identically) rather than a parallel
  table.

## 2. Předání a klíče tab → Phase 10

Maps to PRs 10.1–10.5.

### 2.1 Key ledger (PR 10.1 + 10.2)

`README.md`'s Klíče table (Klíč / Předáno / Vráceno / U nájemníka) needs:

```jsonc
// GET /units/:unitId/keys -> unit-level key definitions (PR 10.1)
{ "keys": [{ "id": "uuid", "label": "Vstupní dveře bytu", "status": "active" }] }

// GET /rental-contracts/:contractId/key-movements (PR 10.2)
{
  "movements": [
    { "id": "uuid", "keyId": "uuid", "direction": "handed_over", "quantity": 2, "occurredOn": "2026-08-07" }
  ]
}
```
"U nájemníka" (`outstanding`) is derived, never stored — `sum(handed_over) -
sum(returned)` per `keyId`, the same on-demand-derivation philosophy
`domain::monthly_obligation`/`derive_temporal_state` already use elsewhere
in this codebase. `POST .../key-movements` with `direction: "returned"`
must reject a quantity that would take any key's outstanding count below
zero (PR 10.2's own "prevent returning more than handed over" rule) —
same shape as the deposit ledger's "must never go negative" check
(`domain::deposit`), checked inside a contract-row-locked transaction for
the same concurrency reason.

### 2.2 Handover event and boundary data (PR 10.3 + 10.4)

One `handover_events` row per move-in/move-out (kept separate per PR 10.3):

```jsonc
{
  "id": "uuid",
  "contractId": "uuid",
  "kind": "move_in",              // | "move_out"
  "occurredOn": "2026-08-07",
  "presentPeople": "Jan Novák, pronajímatel",
  "unitCondition": "Vyklizený, uklizený",
  "defects": [{ "id": "uuid", "description": "Odřený parket v obývacím pokoji u okna." }],
  "meterReadingIds": ["uuid"],     // PR 10.4's link to PR 5.3's readings, once that exists
  "attachmentIds": ["uuid"]        // PR 9.2's generic attachment relationship
}
```
`README.md`'s "Zapsat odečet" action inside the handover card and the
"chybí odečet" state are entirely a **Phase 5 dependency**, not Phase 10's
own concern: `handover_events.meterReadingIds` only ever references
readings that already exist (PR 5.3 — meter reading backend, itself not yet
built). This tab's boundary-readings section cannot show real data until
Phase 5 goes past PR 5.1 (registry only, done) into PR 5.3/5.6 (readings,
contract boundary readings). Sequence this explicitly: **PR 10.4 depends on
PR 9.2 (attachments) and PR 5.3/5.6 (readings), not just on 10.1–10.3.**

"Vrácení bytu při skončení nájmu" (the dashed move-out placeholder) is the
same `handover_events` table with `kind: "move_out"`, created once the
contract has an effective end date — no separate table.

### 2.3 Protocol generation (PR 10.5)

`POST .../handover-events/:id/generate-protocol` resolves the event's own
fields (occurredOn, presentPeople, defects, key movements as of that date,
resolved meter readings) into smart fields under a new `handover` template
context (PR 10.5's own scope) and produces a `GeneratedDocument` row
through the **same** Phase 8 pipeline/table §1.4 describes — a handover
protocol is not a separate document concept, just a different
`templateType`. The amber inline warning ("Chybí odečet teplé vody... Bez
něj protokol vygenerovat lze, ale položka zůstane prázdná") means
generation must never hard-fail on a missing optional field — only on
missing data the template context defines as required (occurredOn,
presentPeople at minimum).

## 3. Sequencing summary

Per `.agents/roadmap.md`'s own stated order (not re-litigated here):

- Phase 8 (PRs 8.1 → 8.11, in that order) is a strict prerequisite for
  §1 of this document and for §2.3 (protocol generation reuses its
  storage/rendering pipeline).
- §2.1 (keys) only needs PRs 10.1–10.2 — it has no Phase 8 or Phase 5
  dependency and could land before either.
- §2.2 (handover event core: date, people, condition, defects) needs only
  PR 10.3. Its meter-reading and attachment fields need PR 5.3/5.6 and PR
  9.2 respectively **in addition to** PR 10.4 — do not treat "PR 10.4 done"
  as sufficient on its own without checking those two also landed.
- The change-acknowledgement table (§1.3) is the one piece of state this
  spec introduces that Phase 8 itself doesn't already call for — flag it
  explicitly when scoping PR 8.10/8.11 or the "Změna oproti podepsané
  smlouvě" banner will have no way to ever stop reappearing for an
  intentionally-skipped amendment.

## Out of scope (here and in the phases above)

Electronic signatures (PR 8.10/8.11/10.5 all say so explicitly), OCR/
automatic invoice extraction (PR 9.3), virus scanning (PR 9.1), and
anything from Phase 3/6/7 (payments, actual costs, settlements) that isn't
already a stated dependency above.
