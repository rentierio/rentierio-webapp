# Handoff: Contract detail redesign (smlouvy)

## Overview

The contract detail page (`/app/contracts/:contractId`) currently renders every
section of a contract as one long stack of cards: a terms card, one full card per
recurring charge, five deposit cards, a deposit table, and the tenant list. With
four charges the page is already ~2500 px tall, and Phase 2.5 onwards (obligations,
payments, settlements, documents, handover) each add another block to the same
stack.

This redesign splits the page into tabs, compresses the sections that grow with
data into tables, and adds the contract-document lifecycle (generate → sign →
amend) plus a handover tab that produces the handover protocol.

Chosen direction: **3a → 4a/4b/4c → 5a** in the design file. Options 1a–2b are
earlier explorations kept for reference; 1c is a recreation of today's screen.

## About the design files

`Smlouva - redesign.dc.html` is a **design reference written in HTML** — a static
prototype of the intended look and behavior. It is not production code and must
not be copied into the app. Recreate the screens in the existing frontend stack
(React 19 + TypeScript + Tailwind CSS v4 + TanStack Router/Query, see
`frontend/`), reusing the existing primitives in `frontend/src/components/ui/`
(`Card`, `Button`/`buttonClasses`, `StatusBadge`, `Dialog`, `ConfirmDialog`,
`EmptyState`, `NavItem`, `PageHeading`) rather than re-implementing them.

Every value in the prototype was taken from the current source, so the recreation
should be a straight mapping back to Tailwind classes (see Design tokens below).

## Fidelity

**High fidelity.** Colors, typography, spacing and copy are final and match the
existing app. Only the PDF preview panel in the generation wizard is a
placeholder — the real document layout is a Typst concern (roadmap Phase 8).

## Scope

In scope for this handoff:

1. Contract detail restructured into tabs.
2. Main application navigation regrouped, with a primary "+ Nový nájem" action.
3. Contract documents: generation wizard, amendments, signed-state tracking.
4. Handover and keys as a contract tab that generates the handover protocol.

Items 3 and 4 depend on roadmap phases that are not implemented yet (Phase 8 —
documents/Typst, Phase 10 — keys and handover, Phase 5 — meters). They can be
built incrementally; the tab shell in item 1 is the prerequisite and can ship
alone.

## Screens / views

### 1. Application shell — main navigation (`AppSidebar`)

**Purpose:** reach the four real sections without the flat list of eight
entity names growing to twelve as the roadmap lands.

**Layout:** unchanged from today — `aside` `w-64`, white, `border-r
border-slate-200`, logo row `border-b px-6 py-4`, nav `flex flex-col gap-1 p-4`.

**Changes:**

- A primary action sits directly under the logo, above the nav:
  `+ Nový nájem`, full width, `bg-brand-600 text-white rounded-md px-3 py-[9px]
  text-sm font-medium`, in a `p-4 pb-2` container.
- Nav items are grouped under uppercase group labels
  (`text-[11px] font-medium uppercase tracking-[0.06em] text-slate-400`,
  `mt-3.5 mb-1 ml-3`):
  - (ungrouped) **Přehled** → `/app`
  - **MAJETEK**: Nemovitosti a jednotky → `/app/properties`; Měřidla a odečty
    (planned)
  - **NÁJMY**: Smlouvy → `/app/contracts`; Nájemníci → `/app/people`
  - **PENÍZE**: Platby (planned); Vyúčtování (planned)
  - **NASTAVENÍ**: Šablony dokumentů (planned)
- Removed from the main nav: **Dokumenty** and **Předání a klíče** — both are now
  tabs on a contract. Document *templates* stay in the main nav under Nastavení,
  because a template belongs to the workspace, not to one contract.
- The planned-item suffix changes from `Připravujeme` to `Brzy` to fit the
  narrower rail. Same styling as today (`text-xs text-slate-400`).

`APP_NAV_ITEMS` in `frontend/src/components/app/navItems.ts` becomes a list of
groups; `NavItem` itself does not change.

### 2. Contract detail — page header

Replaces the current `PageHeading` + button row.

**Structure (white, `border-b border-slate-200`):**

1. Breadcrumb, `px-6 pt-3.5`, `text-[13px] text-slate-500`:
   `Smlouvy · Klatovská 108 · Byt 1` — the property and unit are links
   (`text-brand-600`).
2. Title row, `px-6 pb-4 pt-2`, `flex items-end justify-between gap-6`:
   - Left: `h1` `text-2xl font-semibold tracking-tight text-slate-900` with the
     `StatusBadge` for the temporal state inline, plus a second badge when a
     draft amendment exists (`Nepodepsaný dodatek`, tone `warning`). Under it a
     `text-sm text-slate-500` summary line:
     `Potvrzená · 7. 8. 2026 – 7. 8. 2027 · splatnost 15. v měsíci · Martin Maxa`.
   - Right: the current monthly total, `text-2xl font-semibold text-slate-900`
     with a `text-sm text-slate-500` `/ měsíc` suffix, and under it
     `15 350,00 pevné · 2 500,00 zálohy` (`text-[13px] text-slate-500`); then the
     existing `Upravit` / `Ukončit` secondary buttons.

There is **no separate metrics strip** — that was explored (1a) and rejected; the
numbers live in the header.

### 3. Contract detail — tab bar

`flex gap-1 px-6` directly under the title row, inside the same white block.

Tabs (each `px-3.5 py-3 text-sm`):

| Tab | State | Notes |
| --- | --- | --- |
| Přehled | active by default | |
| Poplatky | count badge `5` | count = charge definitions |
| Kauce | | |
| Nájemníci | count badge `1` | |
| Dokumenty | amber dot when something awaits signature | |
| Předání a klíče | amber dot when the protocol is missing | |
| Předpisy a platby | planned | `text-slate-400`, not clickable |
| Vyúčtování | planned | `text-slate-400`, not clickable |

Active: `border-b-2 border-brand-600 font-semibold text-brand-700`.
Inactive: `border-b-2 border-transparent font-medium text-slate-700`.
Count badge: same size, `text-slate-400`.
Attention dot: `inline-flex h-[7px] w-[7px] rounded-full bg-amber-600`, `gap-1.5`.

Tabs should be routed (`/app/contracts/:id/poplatky` etc.) so a tab is
linkable and survives reload.

### 4. Tab: Přehled

Two columns, `grid grid-cols-[1.35fr_1fr] gap-6 items-start`, page padding `p-6`,
column gap between stacked cards `gap-6`.

**Change banner** (only when an effective charge differs from the signed
document), full width above the grid: `border border-amber-300 bg-amber-50
rounded-lg px-5 py-4`, `flex items-start justify-between gap-6`.
Title `text-sm font-semibold text-amber-800`:
`Změna oproti podepsané smlouvě`. Body `text-sm leading-relaxed text-amber-900`:
`Záloha na elektřinu se od 1. 10. 2026 mění z 2 000,00 Kč na 2 300,00 Kč.
Podepsaná smlouva ze 7. 8. 2026 tuto částku neobsahuje.`
Actions: primary `Vytvořit dodatek`, plus a text action `Nechat bez dodatku`
(records an acknowledgement so the banner stops appearing for that change).

**Left column**

1. `Podmínky smlouvy` card. Header row `px-6 py-4 border-b border-slate-200`
   with `h2 text-[15px] font-semibold` and an `Upravit` text link
   (`text-[13px] font-medium text-brand-600`). Body `grid grid-cols-2 gap-4
   gap-x-6 px-6 py-5`, each field `text-sm text-slate-500` label over
   `text-sm text-slate-900` value: Stav smlouvy, Doba nájmu, Smluvní měsíční
   nájemné, Vratná kauce (požadováno), Den splatnosti, Číslo smlouvy.
2. `Poplatky` card — a **table**, not one card per charge. Columns: name
   (+ `text-xs text-slate-500` qualifier such as `ze smlouvy` for the contractual
   rent fallback), type (`Pevná platba` / `Záloha`), amount right-aligned.
   Rows `px-6 py-2.5`, `border-b border-slate-100`. A changed row is tinted
   `bg-amber-50` with the old amount `line-through text-slate-400` before the new
   one, and the qualifier `změna od 1. 10. 2026` in `text-amber-800`.
   Footer `border-t border-slate-200 bg-slate-50 px-6 py-3 text-sm font-semibold`:
   `Celkem měsíčně` / total (label becomes `Celkem měsíčně od 1. 10. 2026` when a
   future change exists). Header link: `Otevřít záložku`.
   Historical versions are **not** shown here — they live in the Poplatky tab
   behind `Zobrazit historii`.
3. `Kauce` — deliberately quiet: one card, `px-6 py-4`,
   `flex items-center justify-between`. `Kauce` (`text-sm font-medium`) over
   `Drženo 30 000,00 Kč z 30 000,00 Kč · bez srážek` (`text-[13px]
   text-slate-500`), and an `Otevřít` link. No progress bar, no five metric
   cards, no accent background — that treatment was explicitly rejected.

**Right column**

1. `Dokumenty` card: header with `Otevřít záložku` link; rows for each document —
   title `text-sm font-medium`, subtitle `text-[13px] text-slate-500`
   (`Podepsáno 7. 8. 2026 · PDF`), and a `StatusBadge`
   (`Podepsáno` = positive, `Čeká na podpis` = warning).
2. `Nájemníci` card: unchanged content (person link `font-medium text-brand-700`
   + `Hlavní kontakt` badge), now inside a card with a header row.
3. `Předání a klíče` summary card, same quiet pattern as Kauce:
   `Předáno 7. 8. 2026 · 3 klíče · protokol chybí` + `Otevřít`.

### 5. Tab: Dokumenty

**Header row:** `h2 Smluvní dokumenty` (`text-base font-semibold`) with
subtitle `Podepsané dokumenty se nikdy nemění. Změna podmínek vzniká vždy jako
nový dodatek.`; actions `Nahrát sken` (secondary) and `+ Nový dodatek` (primary).

**Timeline:** `grid grid-cols-[150px_1fr] gap-5` per entry. Left column is the
date, right-aligned, `text-[13px] font-medium text-slate-900` over a state word
(`podepsáno` slate-500 / `čeká na podpis` amber-800). Right column has a
`border-l-2 border-slate-200 pl-6 pb-6` rail with a 12 px dot at `top-[22px]`,
`left-[-7px]`, `border-2 border-white` — emerald-600 for signed, amber-600 for
pending.

Entry card contents:

- Signed contract: title `Nájemní smlouva 2026/01` + positive badge; actions
  `Stáhnout PDF`, `Náhled`; meta row (`text-[13px] text-slate-500` with values in
  slate-900): Šablona, Nájemné, Zálohy, Kauce, Přílohy.
- Amendment: `border-amber-300`; title `Dodatek č. 1` + warning badge; actions
  `Stáhnout PDF`, `Upravit koncept`, and a primary `Označit jako podepsané`;
  body has a `Co dodatek mění` table with columns Položka / Původně (line-through,
  slate-400) / Nově (font-medium) / Účinnost.

**Empty state** (nothing generated yet): dashed `border-slate-300 rounded-lg`
block, `py-9 text-center`. Title `Zatím žádný dokument`, body
`Podmínky nájmu jsou vyplněné. Vygenerujte z nich nájemní smlouvu — v průvodci si
vyberete, které články a přílohy dokument obsahuje.`, primary button
`Vygenerovat smlouvu`, and below it the text link
`Nebo nahrát vlastní podepsané PDF`.

**"+ Nový dodatek" dialog** — use the existing `Dialog` component
(`max-w-md`, `rounded-lg border border-slate-200 bg-white p-6 shadow-lg`,
`backdrop:bg-slate-900/50`). Title `Nový dodatek ke smlouvě 2026/01`. Two radio
options as bordered rows (`rounded-lg p-4`, selected =
`border-brand-600 bg-brand-50`):

1. **Ze změny podmínek** — `Předvyplní se tím, co se v nájmu změnilo — částka,
   datum účinnosti a dotčený článek.` plus the concrete pending change in
   `text-amber-800`: `Záloha na elektřinu 2 000 → 2 300 Kč od 1. 10. 2026`.
   Disabled when there is no unrecorded change.
2. **Prázdný dodatek — vlastní text** — `Systém dodá jen hlavičku se smluvními
   stranami a odkazem na smlouvu a patičku s datem a podpisy. Obsah napíšete
   sami.`

Footer `mt-6 flex justify-end gap-3`: `Zrušit` (secondary), `Pokračovat`
(primary). Both paths continue into the same wizard as section 6.

### 6. Document generation wizard

A full-page/route-level wizard (not a modal — it is too tall), reusing the
existing `Stepper` component. Steps: **Šablona → Obsah smlouvy → Doplňující
údaje → Náhled a vygenerování**. Screen shown in the design is step 2.

**Header:** `Vygenerovat nájemní smlouvu` (`text-lg font-semibold`) with
`Klatovská 108 · Byt 1 · Martin Maxa` beneath; `Zavřít` on the right.

**Body:** `grid grid-cols-[1fr_420px]`, left `p-6 pr-7 border-r border-slate-200`,
right `bg-slate-50 p-6`.

Left — a list of article rows. Each row: `flex items-start gap-3 rounded-lg
border p-3.5`; a toggle (`h-5 w-[34px] rounded-full`, on = `bg-brand-600` with a
16 px white knob to the right, off = `bg-slate-200` knob left), the article title
(`text-sm font-medium`) and a `text-[13px] text-slate-500` description, then an
`Upravit znění` link. Enabled rows use `border-brand-200`, disabled rows
`border-slate-200`. **No article is locked** — everything can be switched off.

Articles in the default template: Smluvní strany a předmět nájmu, Doba nájmu,
Nájemné a poplatky, Kauce, Stav měřidel při předání, Domácí zvířata (off),
Podnájem třetí osobě (off), Ukončení a výpovědní doba, Zpracování osobních údajů.

Expanded row (editing the wording): under the row, `pl-[60px] pr-3.5 pb-3.5`, a
`border border-slate-300 rounded-md bg-white` editor:

- toolbar `px-2.5 py-2 border-b border-slate-100` with `Znění článku`, the smart
  fields present in the text as chips (`rounded px-[7px] py-0.5 font-mono
  text-xs bg-brand-50 text-brand-700`, e.g. `<Nájemník>`,
  `<Datum konce nájmu>`), and a right-aligned `Vložit údaj` action;
- the editable text, `p-3 text-sm leading-[1.7] text-slate-900`, with inline
  chips rendered atomically (insert/delete as a unit, never character-by-character
  — matches roadmap PR 8.5);
- footer `px-3 py-2 border-t border-slate-100 bg-slate-50` with
  `Uloží se jen k této smlouvě, šablona zůstane beze změny.` and
  `Vrátit znění ze šablony`.

An edited article carries a `Upraveno` warning badge in its row.

**Vlastní články** section below the template articles: heading with
`+ Přidat vlastní článek`. A custom article has a title, free text, the same
smart-field chips, a position (`zařazen za článek VI.`) and an `Odebrat` action.
Custom articles are stored with the document, not with the template.

**Přílohy** section: toggles for `Evidenční list — rozpis plateb` (on) and
`Domovní řád` (off). The handover protocol is **not** an attachment here — see
section 7.

Right — preview panel: `Náhled` label with `4 strany · A4` on the right, and the
rendered document preview filling the rest. In the prototype this is a striped
placeholder; in the app it is the real Typst-rendered PDF preview.

**Footer:** `Zpět` on the left; `Uložit jako koncept` and primary `Pokračovat`
on the right.

The amendment wizard is the same component with the change pre-filled (or empty
for a blank amendment) and header/footer articles supplied by the system.

### 7. Tab: Předání a klíče

**Prompt banner** (same amber pattern as section 4), shown once the contract is
signed and no handover protocol exists:
`Smlouva je podepsaná — chybí předávací protokol` /
`Nájem začíná 7. 8. 2026. Zapište stav měřidel, předané klíče a případné závady;
z nich se protokol vygeneruje.` Actions: primary `Zapsat předání bytu`, text
action `Připomenout později`.

**Left column**

1. `Předání bytu nájemníkovi` card with a `Rozepsáno` warning badge and `Upravit`:
   - fields grid (Datum předání, Přítomni, Stav bytu, Fotodokumentace);
   - `Stavy měřidel k datu předání` table (Měřidlo / Číslo / Stav right-aligned)
     with a `Zapsat odečet` action; a missing reading shows `chybí odečet` in
     `text-amber-800`;
   - `Závady a poznámky` with `Přidat závadu`.
2. `Klíče` table: Klíč / Předáno / Vráceno / U nájemníka (right-aligned, the last
   column `font-medium`), header `Zapsat pohyb`. Returning more keys than were
   handed over must be rejected (roadmap PR 10.2).
3. Dashed placeholder for `Vrácení bytu při skončení nájmu` with the planned date
   on the right — created at the end of the tenancy and linked to deposit closing.

**Right column**

1. `Předávací protokol` card: explanation
   `Zatím nevygenerován. Protokol vezme datum předání, přítomné osoby, stavy
   měřidel, klíče a závady a složí z nich dokument k podpisu.`, an amber inline
   warning when data is missing
   (`Chybí odečet teplé vody. Bez něj protokol vygenerovat lze, ale položka
   zůstane prázdná.`), a full-width primary `Vygenerovat protokol`, and
   `Nahrát vlastní podepsaný sken`.
2. Quiet `Smluvní dokumenty` summary card linking to the Dokumenty tab.

## Interactions & behavior

- **Tabs** are routes; the default is Přehled. Counts and attention dots come from
  the same queries the tabs render, so they must be loaded at the shell level (or
  the shell renders the dot only after its query resolves — never a flash).
- **Change detection → amendment.** When a recurring-charge version becomes
  effective (or is superseded) with terms that differ from the latest signed
  document's snapshot, the contract shows the change banner and the Dokumenty tab
  gets a dot. `Nechat bez dodatku` records an acknowledgement for that specific
  change so it stops appearing. This requires storing, per generated document, the
  financial snapshot it was generated from (roadmap PR 8.9 already stores an input
  snapshot — compare against it).
- **Immutability.** A signed document is never regenerated or edited. `Upravit
  koncept` is available only while a document is a draft; once marked signed, only
  `Stáhnout PDF` and `Náhled` remain.
- **Article edits** are stored with the document instance, not with the template;
  `Vrátit znění ze šablony` restores the template text for that article.
- **Empty/loading/error states** keep today's patterns: `EmptyState` for empty
  sections, `text-sm text-slate-500` inline loading lines
  (`Načítáme poplatky…`), `Alert tone="warning"` with a `Zkusit znovu` button on
  failures.
- **Responsive.** Below `md` the sidebar collapses into the existing
  `AppHeader` disclosure; the tab bar becomes horizontally scrollable
  (`overflow-x-auto`, no wrapping); the two-column grid collapses to one column;
  tables get `overflow-x-auto` as the deposit table already does.
- **Focus and keyboard.** Tabs are links, so normal tab order applies. The
  amendment dialog uses the native `<dialog>`-backed `Dialog` component and keeps
  its focus trap and Escape handling.

## State management

Server state stays in TanStack Query, one hook per resource, mirroring the
existing `useRecurringCharges` / `useDepositLedger` shape:

- `useContractDocuments(contractId)` — list of generated documents and drafts.
- `useCreateDocument(contractId)` / `useUpdateDocumentDraft` /
  `useMarkDocumentSigned` / `useUploadDocumentScan`.
- `useHandover(contractId)` — handover event, keys ledger, boundary readings.
- `useGenerateHandoverProtocol(contractId)`.

Local component state: active tab (from the route), wizard step and draft
(article toggles, per-article overridden text, custom articles, attachment
toggles), dialog open/selection state. The wizard draft should be persisted
server-side as a document draft so `Uložit jako koncept` survives a reload.

## Design tokens

Taken from `frontend/src/styles/index.css` and Tailwind's default slate scale —
no new tokens are introduced.

| Token | Value | Use |
| --- | --- | --- |
| brand-50 | `#eff6ff` | active nav item, selected dialog option, chips |
| brand-100 | `#dbeafe` | avatar background |
| brand-200 | `#bfdbfe` | enabled article row border |
| brand-500 | `#2563eb` | — |
| brand-600 | `#1d4ed8` | primary buttons, links, active tab underline, toggles |
| brand-700 | `#1e40af` | primary hover, active nav text, chip text |
| slate-50 | `#f8fafc` | page background, table headers, card footers |
| slate-100 | `#f1f5f9` | inner row dividers, neutral badge background |
| slate-200 | `#e2e8f0` | all card/section borders, off-state toggle |
| slate-300 | `#cbd5e1` | secondary button border, dashed placeholders |
| slate-400 | `#94a3b8` | planned items, counts, group labels |
| slate-500 | `#64748b` | secondary text, field labels |
| slate-600 | `#475569` | table header text, dialog body text |
| slate-700 | `#334155` | nav item text, inactive tab text |
| slate-900 | `#0f172a` | headings and values |
| emerald-100 / 800 | `#d1fae5` / `#065f46` | positive `StatusBadge` |
| amber-50 / 100 / 300 / 600 / 800 / 900 | `#fffbeb` / `#fef3c7` / `#fcd34d` / `#d97706` / `#92400e` / `#78350f` | change banner, warning badge, attention dot |

Typography: system UI stack (Tailwind default). Sizes used: 24 px semibold
(page title and headline amount), 18 px semibold (dialog/wizard title), 16 px
semibold (section heading), 15 px semibold (card heading), 14 px (body and
buttons), 13 px (secondary lines, table meta), 12 px (badges, group labels),
11 px uppercase `tracking-[0.06em]` (nav group labels).

Spacing: 24 px page and card padding, 24 px grid gap, 16 px card header padding,
12 px small gaps, 8 px between list rows. Radii: 8 px cards/dialog
(`rounded-lg`), 6 px buttons/inputs (`rounded-md`), 9999 px badges and toggles.
Shadows: cards `shadow-sm`, dialog `shadow-lg`.

Column split for the two-column tabs: `1.35fr / 1fr`. Wizard split:
`1fr / 420px`. Sidebar: 256 px.

## Assets

None. The logo is the existing `LogoMark` component; there are no icons in the
design beyond the disclosure triangles and the toggle knobs, which are CSS. The
PDF preview panel is a placeholder for the Typst output.

## Files

- `Smlouva - redesign.dc.html` — all design options. Option ids are visible
  badges in the file:
  - `1c` — recreation of the current screen (before)
  - `1a`, `1b` — first structural options (tabs vs. anchor rail)
  - `2a`, `2b` — reworked header/summary treatments
  - `3a`, `3b` — main-navigation options (**3a chosen**)
  - `4a` — final contract detail, Přehled tab
  - `4b` — Dokumenty tab, timeline, amendment dialog, empty state
  - `4c` — document generation wizard, step 2
  - `5a` — Předání a klíče tab
- `github.md` in the project root records the repository association and which
  source files each screen was recreated from.

Source files the design was derived from:
`frontend/src/routes/contracts/ContractDetailPage.tsx`,
`frontend/src/components/recurringCharges/RecurringChargesSection.tsx`,
`frontend/src/components/contracts/DepositLedgerSection.tsx`,
`frontend/src/layouts/AppLayout.tsx`,
`frontend/src/components/app/AppHeader.tsx`,
`frontend/src/components/app/AppSidebar.tsx`,
`frontend/src/components/app/navItems.ts`,
`frontend/src/components/ui/*`,
`frontend/src/styles/index.css`,
`.agents/roadmap.md`.
