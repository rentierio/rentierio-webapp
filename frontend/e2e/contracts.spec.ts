import { expect, test } from "@playwright/test";
import type { Page } from "@playwright/test";

import { waitForMagicLinkUrl } from "./helpers/mailpit";
import { provisionUser } from "./helpers/provisionUser";
import { uniqueTestEmail } from "./helpers/testEmail";

/** See properties.spec.ts's identical helper for why `page.goto()` must
 * never be used after this instead of UI navigation/`page.reload()`. */
async function loginViaMagicLink(page: Page, email: string): Promise<void> {
  await page.goto("/login");
  await page.getByLabel("E-mail").fill(email);
  await page.getByRole("button", { name: "Odeslat přihlašovací odkaz" }).click();
  await page.getByRole("heading", { level: 1, name: "Zkontrolujte svůj e-mail" }).waitFor();

  const magicLinkUrl = await waitForMagicLinkUrl(email);
  await page.goto(magicLinkUrl);
  await page.getByRole("heading", { level: 1, name: "Přehled" }).waitFor();
}

/** Today's date as `YYYY-MM-DD`, for the one test that needs a contract to
 * be immediately active (not upcoming) — a hardcoded future date would
 * only ever show as "upcoming" until that date actually arrives. */
function todayIso(): string {
  const now = new Date();
  const year = now.getFullYear();
  const month = String(now.getMonth() + 1).padStart(2, "0");
  const day = String(now.getDate()).padStart(2, "0");
  return `${year}-${month}-${day}`;
}

/** A contract terminated as of *today* still occupies the unit today (see
 * `isCurrentlyOccupying`'s doc comment) — a test asserting vacancy right
 * after terminating needs a date strictly in the past instead. */
function yesterdayIso(): string {
  const yesterday = new Date();
  yesterday.setDate(yesterday.getDate() - 1);
  const year = yesterday.getFullYear();
  const month = String(yesterday.getMonth() + 1).padStart(2, "0");
  const day = String(yesterday.getDate()).padStart(2, "0");
  return `${year}-${month}-${day}`;
}

/** `days` from today as `YYYY-MM-DD` — used to construct a date that stays
 * genuinely within (or outside) a relative window like "ending soon"
 * regardless of what day the suite happens to run on. */
function daysFromTodayIso(days: number): string {
  const date = new Date();
  date.setDate(date.getDate() + days);
  const year = date.getFullYear();
  const month = String(date.getMonth() + 1).padStart(2, "0");
  const day = String(date.getDate()).padStart(2, "0");
  return `${year}-${month}-${day}`;
}

/** The start of the billing period right after the one starting today —
 * mirrors `lib/billingPeriods.ts`'s `nextPeriodStart` for a contract whose
 * own `startsOn` is today, duplicated here since e2e specs run outside the
 * app's own module graph (the same reason `todayIso`/`yesterdayIso` above
 * duplicate `lib/date.ts` rather than importing it). */
function nextPeriodStartIso(): string {
  const today = new Date();
  const day = today.getDate();
  const year = today.getFullYear();
  const month = today.getMonth();
  const nextMonth = month === 11 ? 0 : month + 1;
  const nextYear = month === 11 ? year + 1 : year;
  const daysInNextMonth = new Date(nextYear, nextMonth + 1, 0).getDate();
  const clampedDay = Math.min(day, daysInNextMonth);
  return `${nextYear}-${String(nextMonth + 1).padStart(2, "0")}-${String(clampedDay).padStart(2, "0")}`;
}

/** Formats a `YYYY-MM-DD` string as Czech "D. M. RRRR" — mirrors
 * `lib/date.ts`'s `formatIsoDate`, duplicated for the same reason as
 * `nextPeriodStartIso` above. */
function formatIsoDateCz(isoDate: string): string {
  const [year, month, day] = isoDate.split("-");
  return `${Number(day)}. ${Number(month)}. ${year}`;
}

/** The main nav lives in the always-visible desktop sidebar, but behind a
 * disclosure toggle on a mobile viewport — clicking it first only when
 * it's actually present lets every helper below work unmodified in both
 * `properties.spec.ts`/`contracts.spec.ts` desktop tests and this file's
 * own mobile-viewport test. Scoped to the "Navigace aplikace" landmark
 * (not a bare page-wide link query): a contract detail page has its own
 * same-named "Nájemníci" tab, which would otherwise make this ambiguous. */
async function clickNavLink(page: Page, label: string): Promise<void> {
  const mobileToggle = page.getByRole("button", { name: "Otevřít navigaci" });
  if (await mobileToggle.isVisible().catch(() => false)) {
    await mobileToggle.click();
  }
  await page.getByRole("navigation", { name: "Navigace aplikace" }).getByRole("link", { name: label }).click();
}

/** Clicks a tab on the contract detail page's tab bar (Přehled, Poplatky,
 * Kauce, Nájemníci, ...) — these sections used to all live on one page and
 * are now separate routes reached only through the tab bar. Scoped to the
 * tab bar's own "Záložky smlouvy" landmark: the main sidebar nav also has
 * a "Nájemníci" entry, which would otherwise make that tab ambiguous. */
async function openContractTab(page: Page, label: string): Promise<void> {
  await page
    .getByRole("navigation", { name: "Záložky smlouvy" })
    .getByRole("link", { name: label, exact: true })
    .click();
}

/** Creates a property with exactly one unit through the real wizard —
 * every test in this file needs at least one unit to sjednat a contract
 * against, and each test provisions its own fresh workspace, so this
 * always starts from the empty-properties state. */
async function createPropertyWithUnit(
  page: Page,
  propertyName: string,
  unitName: string,
): Promise<void> {
  await clickNavLink(page, "Nemovitosti");
  await page.getByRole("heading", { level: 1, name: "Nemovitosti" }).waitFor();
  await page.getByRole("link", { name: "Založit první nemovitost" }).click();

  await page.getByRole("heading", { name: "Základní informace" }).waitFor();
  await page.getByLabel("Interní název nemovitosti").fill(propertyName);
  await page.getByRole("button", { name: "Pokračovat" }).click();

  await page.getByRole("heading", { name: "Adresa" }).waitFor();
  await page.getByLabel("Ulice").fill("Testovací");
  await page.getByLabel("Číslo popisné").fill("1");
  await page.getByLabel("Město").fill("Praha");
  await page.getByLabel("PSČ").fill("110 00");
  await page.getByRole("button", { name: "Pokračovat" }).click();

  await page.getByRole("heading", { name: "Počet jednotek" }).waitFor();
  await page.getByLabel("Zadat počet jednotek").check();
  await page.getByRole("spinbutton", { name: "Počet jednotek" }).fill("1");
  await page.getByRole("button", { name: "Pokračovat" }).click();

  await page.getByRole("heading", { name: "Jednotky" }).waitFor();
  await page.locator('input[name="units.0.name"]').fill(unitName);
  await page.getByRole("button", { name: "Pokračovat" }).click();

  await page.getByRole("heading", { name: "Kontrola a uložení" }).waitFor();
  await page.getByRole("button", { name: "Uložit nemovitost" }).click();
  await page.getByRole("heading", { name: propertyName }).waitFor({ timeout: 10_000 });
}

/** Same wizard flow as `createPropertyWithUnit`, but starting from "Přidat
 * nemovitost" instead of "Založit první nemovitost" — the trigger link the
 * properties list shows once at least one property already exists. */
async function createAdditionalPropertyWithUnit(
  page: Page,
  propertyName: string,
  unitName: string,
): Promise<void> {
  await clickNavLink(page, "Nemovitosti");
  await page.getByRole("heading", { level: 1, name: "Nemovitosti" }).waitFor();
  await page.getByRole("link", { name: "Přidat nemovitost" }).click();

  await page.getByRole("heading", { name: "Základní informace" }).waitFor();
  await page.getByLabel("Interní název nemovitosti").fill(propertyName);
  await page.getByRole("button", { name: "Pokračovat" }).click();

  await page.getByRole("heading", { name: "Adresa" }).waitFor();
  await page.getByLabel("Ulice").fill("Testovací");
  await page.getByLabel("Číslo popisné").fill("2");
  await page.getByLabel("Město").fill("Praha");
  await page.getByLabel("PSČ").fill("110 00");
  await page.getByRole("button", { name: "Pokračovat" }).click();

  await page.getByRole("heading", { name: "Počet jednotek" }).waitFor();
  await page.getByLabel("Zadat počet jednotek").check();
  await page.getByRole("spinbutton", { name: "Počet jednotek" }).fill("1");
  await page.getByRole("button", { name: "Pokračovat" }).click();

  await page.getByRole("heading", { name: "Jednotky" }).waitFor();
  await page.locator('input[name="units.0.name"]').fill(unitName);
  await page.getByRole("button", { name: "Pokračovat" }).click();

  await page.getByRole("heading", { name: "Kontrola a uložení" }).waitFor();
  await page.getByRole("button", { name: "Uložit nemovitost" }).click();
  await page.getByRole("heading", { name: propertyName }).waitFor({ timeout: 10_000 });
}

/** Sjednává a contract for the unit whose detail page is already open,
 * starting today with no end date — the minimum needed for it to show up
 * as an "Aktuální" contract in the contracts list. */
async function createIndefiniteContract(
  page: Page,
  firstName: string,
  lastName: string,
  monthlyRent: string,
): Promise<void> {
  await page.getByRole("link", { name: "Sjednat smlouvu" }).click();
  await fillNewTenantStep(page, firstName, lastName);
  await fillPeriodStep(page, todayIso(), { indefinite: true });
  await fillFinancialStepAndReview(page, monthlyRent);
  await page.getByRole("button", { name: "Uložit smlouvu" }).click();
}

async function openUnitDetail(page: Page, unitName: string): Promise<void> {
  await page.getByRole("link", { name: unitName, exact: true }).click();
  await page.getByRole("heading", { name: unitName }).waitFor();
}

/** Fills and submits the wizard's tenant step with one brand-new person,
 * assuming the wizard is already showing that step (true both for the
 * unit-prescoped and standalone entry points, once the unit is chosen). */
async function fillNewTenantStep(page: Page, firstName: string, lastName: string): Promise<void> {
  await page.getByRole("heading", { name: "Nájemníci" }).waitFor();
  await page.getByLabel("Jméno").fill(firstName);
  await page.getByLabel("Příjmení").fill(lastName);
  await page.getByRole("button", { name: "Pokračovat" }).click();
}

async function fillPeriodStep(
  page: Page,
  startsOn: string,
  options: { indefinite: true } | { endsOn: string },
): Promise<void> {
  await page.getByRole("heading", { name: "Doba nájmu" }).waitFor();
  await page.getByLabel("Datum zahájení").fill(startsOn);
  if ("indefinite" in options) {
    await page.getByLabel("Smlouva na dobu neurčitou").check();
  } else {
    await page.getByLabel("Datum ukončení").fill(options.endsOn);
  }
  await page.getByRole("button", { name: "Pokračovat" }).click();
}

async function fillFinancialStepAndReview(
  page: Page,
  monthlyRent: string,
  paymentDueDay = "15",
  requiredDeposit = "0",
): Promise<void> {
  await page.getByRole("heading", { name: "Finanční podmínky" }).waitFor();
  await page.getByLabel("Měsíční nájemné (Kč)").fill(monthlyRent);
  await page.getByLabel("Vratná kauce (Kč)").fill(requiredDeposit);
  await page.getByLabel("Den splatnosti nájemného").fill(paymentDueDay);
  await page.getByRole("button", { name: "Pokračovat" }).click();
  await page.getByRole("heading", { name: "Kontrola a uložení" }).waitFor();
}

test.describe("rental contracts", () => {
  test("full flow: sjednat smlouvu with a new tenant, verify occupancy, people list, and reload persistence", async ({
    page,
  }) => {
    const errors: string[] = [];
    page.on("pageerror", (error) => errors.push(String(error)));

    const email = uniqueTestEmail("contracts-flow");
    await provisionUser(email, "E2E Contracts Workspace");
    await loginViaMagicLink(page, email);

    await createPropertyWithUnit(page, "Dům Testovací", "Byt 1");
    await openUnitDetail(page, "Byt 1");
    await expect(page.getByText("Jednotka je volná")).toBeVisible();

    await page.getByRole("link", { name: "Sjednat smlouvu" }).click();
    await fillNewTenantStep(page, "Jan", "Novák");
    // Starts today (not a fixed future date) so the contract is
    // immediately "active" — only an active contract counts as current
    // occupancy on the unit detail page and the people list.
    await fillPeriodStep(page, todayIso(), { indefinite: true });
    await fillFinancialStepAndReview(page, "15000");
    await expect(page.getByText("Jan Novák")).toBeVisible();
    await expect(page.getByText(/– neurčito/)).toBeVisible();

    await page.getByRole("button", { name: "Uložit smlouvu" }).click();

    // Redirected to the new contract's own detail page (Přehled tab).
    await page.getByRole("heading", { name: "Dům Testovací · Byt 1" }).waitFor({ timeout: 10_000 });
    // Scoped to the "Smluvní měsíční nájemné" field specifically: with no
    // recurring charges yet, the Poplatky summary card's own total also
    // shows this same 15 000,00 Kč, as the contractual-rent fallback.
    await expect(
      page.getByText("Smluvní měsíční nájemné", { exact: true }).locator("xpath=following-sibling::p[1]"),
    ).toHaveText("15 000,00 Kč");
    await expect(page.getByRole("link", { name: "Jan Novák" })).toBeVisible();
    await expect(page.getByText("Hlavní kontakt")).toBeVisible();

    // The unit detail page now derives the tenant as current occupant —
    // never stored on the unit itself.
    await clickNavLink(page, "Nemovitosti");
    await page.getByRole("link", { name: "Dům Testovací" }).click();
    await openUnitDetail(page, "Byt 1");
    await expect(page.getByText("Jan Novák")).toBeVisible();
    await expect(page.getByText("Jednotka je volná")).not.toBeVisible();

    // The people list shows the new person and their current unit.
    await clickNavLink(page, "Nájemníci");
    await page.getByRole("heading", { level: 1, name: "Nájemníci" }).waitFor();
    await expect(page.getByText("Jan Novák")).toBeVisible();
    await expect(page.getByText("Dům Testovací · Byt 1")).toBeVisible();

    // Reload and verify persistence.
    await page.reload();
    await expect(page.getByText("Jan Novák")).toBeVisible();
    await expect(page.getByText("Dům Testovací · Byt 1")).toBeVisible();

    expect(errors).toEqual([]);
  });

  test("creates an indefinite contract, shown as such on its detail page", async ({ page }) => {
    const email = uniqueTestEmail("contracts-indefinite");
    await provisionUser(email, "E2E Indefinite Contract Workspace");
    await loginViaMagicLink(page, email);

    await createPropertyWithUnit(page, "Dům Neurčito", "Byt 1");
    await openUnitDetail(page, "Byt 1");
    await page.getByRole("link", { name: "Sjednat smlouvu" }).click();
    await fillNewTenantStep(page, "Eva", "Svobodová");
    await fillPeriodStep(page, "2027-01-01", { indefinite: true });
    await fillFinancialStepAndReview(page, "12000");
    await expect(page.getByText("1. 1. 2027 – neurčito")).toBeVisible();

    await page.getByRole("button", { name: "Uložit smlouvu" }).click();
    await page.getByRole("heading", { name: "Dům Neurčito · Byt 1" }).waitFor({ timeout: 10_000 });
    // Shown twice by design — the header's summary line and the terms
    // card's own "Doba nájmu" field — `.first()` just confirms it renders
    // at all, not which of the two intentionally-duplicated spots.
    await expect(page.getByText("1. 1. 2027 – neurčito").first()).toBeVisible();
  });

  test("proposes, edits, and cancels pending doba nájmu / nájemné / den splatnosti changes on a signed contract", async ({
    page,
  }) => {
    const email = uniqueTestEmail("contracts-pending-terms");
    await provisionUser(email, "E2E Pending Terms Workspace");
    await loginViaMagicLink(page, email);

    await createPropertyWithUnit(page, "Dům Dodatky", "Byt 1");
    await openUnitDetail(page, "Byt 1");
    await createIndefiniteContract(page, "Karel", "Novotný", "12000");
    await page.getByRole("heading", { name: "Dům Dodatky · Byt 1" }).waitFor({ timeout: 10_000 });

    // A signed contract can no longer be edited at all — there is no
    // "Upravit smlouvu" link/route anymore (see CLAUDE.md's "People and
    // rental contracts" section). Propose extending the lease term
    // instead — the card's header carries a single "Navrhnout změnu"
    // link, never one glued under whichever field renders last; with all
    // three conditions still open, clicking it opens a small picker.
    const termsCard = page.locator("h2", { hasText: "Podmínky smlouvy" }).locator("xpath=../..");
    await termsCard.getByRole("button", { name: "Navrhnout změnu" }).click();
    await termsCard.getByRole("button", { name: "Doba nájmu" }).click();
    const endsOnDialog = page.getByRole("dialog", { name: "Navrhnout změnu doby nájmu" });
    await endsOnDialog.waitFor();
    await endsOnDialog.getByLabel("Na dobu neurčitou").uncheck();
    await endsOnDialog.getByLabel("Nové datum ukončení").fill("2028-12-31");
    await endsOnDialog.getByRole("button", { name: "Navrhnout změnu" }).click();
    await endsOnDialog.waitFor({ state: "hidden" });
    await expect(page.getByText("Návrh do 31. 12. 2028 · změna doby nájmu")).toBeVisible();
    // The contract's own real "Doba nájmu" stays indefinite, still shown
    // in full — untouched by the proposal, which isn't real until a
    // future amendment applies it. Shown twice by design (the header's own
    // summary line and the terms card's "Doba nájmu" field — see the
    // indefinite-contract test above), so `.first()` just confirms it
    // still renders at all, not which of the two spots.
    await expect(page.getByText("– neurčito").first()).toBeVisible();
    // The picker no longer offers a fresh "Doba nájmu" proposal while one
    // is already pending, and this card has no "Vytvořit dodatek" button
    // of its own — only a link out to Dokumenty (checked below).
    await termsCard.getByRole("button", { name: "Navrhnout změnu" }).click();
    await expect(termsCard.getByRole("button", { name: "Doba nájmu" })).toHaveCount(0);
    await expect(termsCard.getByRole("button", { name: "Vytvořit dodatek" })).toHaveCount(0);
    await page.keyboard.press("Escape");
    await expect(termsCard.getByText(/^1 navržená změna ·/)).toBeVisible();
    await expect(
      termsCard.getByRole("link", { name: "Vytvořit dodatek v Dokumentech" }),
    ).toBeVisible();

    // Propose a new monthly rent amount too — independent of the `rent`
    // recurring charge that actually prices what's billed.
    await termsCard.getByRole("button", { name: "Navrhnout změnu" }).click();
    await termsCard.getByRole("button", { name: "Nájemné" }).click();
    const rentDialog = page.getByRole("dialog", { name: "Navrhnout změnu nájemného" });
    await rentDialog.waitFor();
    await rentDialog.getByLabel(/Nové měsíční nájemné/).fill("13500");
    await rentDialog.getByRole("button", { name: "Navrhnout změnu" }).click();
    await rentDialog.waitFor({ state: "hidden" });
    await expect(page.getByText("Návrh 13 500,00 Kč · navýšení nájemného")).toBeVisible();

    // Propose a new payment due day too — only one condition is left open,
    // so the header link now opens its dialog directly with no picker.
    await termsCard.getByRole("button", { name: "Navrhnout změnu" }).click();
    const dueDayDialog = page.getByRole("dialog", { name: "Navrhnout změnu dne splatnosti" });
    await dueDayDialog.waitFor();
    await dueDayDialog.getByLabel("Nový den splatnosti").fill("20");
    await dueDayDialog.getByRole("button", { name: "Navrhnout změnu" }).click();
    await dueDayDialog.waitFor({ state: "hidden" });
    await expect(page.getByText("Návrh 20. den v měsíci · změna dne splatnosti")).toBeVisible();

    // Reload and verify all three proposals persisted, with the footer's
    // plural form and no leftover propose link.
    await page.reload();
    await page.getByRole("heading", { name: "Dům Dodatky · Byt 1" }).waitFor({ timeout: 10_000 });
    await expect(page.getByText("Návrh do 31. 12. 2028 · změna doby nájmu")).toBeVisible();
    await expect(page.getByText("Návrh 13 500,00 Kč · navýšení nájemného")).toBeVisible();
    await expect(page.getByText("Návrh 20. den v měsíci · změna dne splatnosti")).toBeVisible();
    await expect(termsCard.getByText(/^3 navržené změny ·/)).toBeVisible();
    await expect(termsCard.getByRole("button", { name: "Navrhnout změnu" })).toHaveCount(0);

    // Cancel the doba nájmu proposal via its own aria-labeled "Zrušit"
    // action — no need to walk the DOM to disambiguate it from the other
    // two proposals' own Zrušit buttons.
    await termsCard.getByRole("button", { name: "Zrušit navrženou změnu doby nájmu" }).click();
    const cancelDialog = page.getByRole("dialog", { name: "Zrušit navrženou změnu doby nájmu?" });
    await cancelDialog.waitFor();
    await cancelDialog.getByRole("button", { name: "Zrušit návrh" }).click();
    await cancelDialog.waitFor({ state: "hidden" });
    await expect(page.getByText("Návrh do 31. 12. 2028 · změna doby nájmu")).not.toBeVisible();
    // The other, independent proposals are unaffected, and the header
    // link comes back once "doby nájmu" has no pending change again.
    await expect(page.getByText("Návrh 13 500,00 Kč · navýšení nájemného")).toBeVisible();
    await expect(page.getByText("Návrh 20. den v měsíci · změna dne splatnosti")).toBeVisible();
    await expect(termsCard.getByText(/^2 navržené změny ·/)).toBeVisible();
    await expect(termsCard.getByRole("button", { name: "Navrhnout změnu" })).toBeVisible();
  });

  test("records and reverses a deposit movement through the real ledger API", async ({ page }) => {
    const email = uniqueTestEmail("contracts-deposit-ledger");
    await provisionUser(email, "E2E Deposit Ledger Workspace");
    await loginViaMagicLink(page, email);

    await createPropertyWithUnit(page, "Dům Kauce", "Byt 1");
    await openUnitDetail(page, "Byt 1");
    await page.getByRole("link", { name: "Sjednat smlouvu" }).click();
    await fillNewTenantStep(page, "Karel", "Kauční");
    await fillPeriodStep(page, todayIso(), { indefinite: true });
    await fillFinancialStepAndReview(page, "12000", "15", "29000");
    await page.getByRole("button", { name: "Uložit smlouvu" }).click();
    await page.getByRole("heading", { name: "Dům Kauce · Byt 1" }).waitFor({ timeout: 10_000 });

    await openContractTab(page, "Kauce");
    await page.getByRole("heading", { name: "Kauce", exact: true }).waitFor();
    await page.getByRole("button", { name: "Zapsat pohyb" }).click();
    const entryDialog = page.getByRole("dialog", { name: "Zapsat pohyb kauce" });
    await entryDialog.getByLabel("Částka").fill("29000");
    await entryDialog.getByRole("button", { name: "Uložit pohyb" }).click();
    await entryDialog.waitFor({ state: "hidden" });

    const heldAmount = page
      .getByText("Aktuálně drženo", { exact: true })
      .locator("xpath=following-sibling::p[1]");
    await expect(heldAmount).toHaveText("29 000,00 Kč");

    await page.getByRole("button", { name: /Stornovat přijetí/u }).click();
    const reversalDialog = page.getByRole("dialog", { name: "Stornovat pohyb kauce?" });
    await reversalDialog.getByLabel("Důvod storna (povinný)").fill("Duplicitní platba");
    await reversalDialog.getByRole("button", { name: "Potvrdit storno" }).click();
    await reversalDialog.waitFor({ state: "hidden" });

    await expect(heldAmount).toHaveText("0,00 Kč");
    await expect(page.getByText("(stornováno)")).toBeVisible();
  });

  test("rejects an overlapping contract on the same unit but accepts an adjacent one", async ({
    page,
  }) => {
    const email = uniqueTestEmail("contracts-overlap");
    await provisionUser(email, "E2E Overlap Workspace");
    await loginViaMagicLink(page, email);

    await createPropertyWithUnit(page, "Dům Překryv", "Byt 1");
    await openUnitDetail(page, "Byt 1");
    await page.getByRole("link", { name: "Sjednat smlouvu" }).click();
    await fillNewTenantStep(page, "První", "Nájemník");
    await fillPeriodStep(page, "2027-01-01", { endsOn: "2027-06-30" });
    await fillFinancialStepAndReview(page, "10000");
    await page.getByRole("button", { name: "Uložit smlouvu" }).click();
    await page.getByRole("heading", { name: "Dům Překryv · Byt 1" }).waitFor({ timeout: 10_000 });

    // An overlapping period on the same unit must be rejected.
    await clickNavLink(page, "Nemovitosti");
    await page.getByRole("link", { name: "Dům Překryv" }).click();
    await openUnitDetail(page, "Byt 1");
    await page.getByRole("link", { name: "Sjednat smlouvu" }).click();
    await fillNewTenantStep(page, "Druhý", "Nájemník");
    await fillPeriodStep(page, "2027-03-01", { endsOn: "2027-09-30" });
    await fillFinancialStepAndReview(page, "10000");
    await page.getByRole("button", { name: "Uložit smlouvu" }).click();
    await expect(
      page.getByText("Zvolené období se překrývá s jinou smlouvou na této jednotce."),
    ).toBeVisible();
    // Rejected on the period step, with the tenant already entered still there.
    await expect(page.getByRole("heading", { name: "Doba nájmu" })).toBeVisible();

    // An adjacent period (starting the day after the first contract ends)
    // must be accepted.
    await page.getByLabel("Datum zahájení").fill("2027-07-01");
    await page.getByLabel("Datum ukončení").fill("2027-12-31");
    await page.getByRole("button", { name: "Pokračovat" }).click();
    await fillFinancialStepAndReview(page, "10000");
    await page.getByRole("button", { name: "Uložit smlouvu" }).click();
    await page.getByRole("heading", { name: "Dům Překryv · Byt 1" }).waitFor({ timeout: 10_000 });
  });

  test("cancels a future contract", async ({ page }) => {
    const email = uniqueTestEmail("contracts-cancel");
    await provisionUser(email, "E2E Cancel Workspace");
    await loginViaMagicLink(page, email);

    await createPropertyWithUnit(page, "Dům Zrušení", "Byt 1");
    await openUnitDetail(page, "Byt 1");
    await page.getByRole("link", { name: "Sjednat smlouvu" }).click();
    await fillNewTenantStep(page, "Petr", "Dvořák");
    await fillPeriodStep(page, "2099-01-01", { endsOn: "2099-12-31" });
    await fillFinancialStepAndReview(page, "10000");
    await page.getByRole("button", { name: "Uložit smlouvu" }).click();
    await page.getByRole("heading", { name: "Dům Zrušení · Byt 1" }).waitFor({ timeout: 10_000 });

    await page.getByRole("button", { name: "Zrušit smlouvu" }).click();
    const cancelDialog = page.getByRole("dialog", { name: "Zrušit smlouvu?" });
    await cancelDialog.waitFor();
    await cancelDialog.getByRole("button", { name: "Zrušit smlouvu" }).click();
    // "Zrušená" shows up twice — the temporal-state badge and the
    // "Stav smlouvy" field both say so, since a cancelled contract's
    // stored status and derived temporal state happen to share this
    // Czech label.
    await expect(page.getByText("Zrušená", { exact: true }).first()).toBeVisible();
  });

  test("terminates an active contract ahead of its planned end", async ({ page }) => {
    const email = uniqueTestEmail("contracts-terminate");
    await provisionUser(email, "E2E Terminate Workspace");
    await loginViaMagicLink(page, email);

    await createPropertyWithUnit(page, "Dům Ukončení", "Byt 1");
    await openUnitDetail(page, "Byt 1");
    await page.getByRole("link", { name: "Sjednat smlouvu" }).click();
    await fillNewTenantStep(page, "Karel", "Malý");
    await fillPeriodStep(page, "2020-01-01", { indefinite: true });
    await fillFinancialStepAndReview(page, "10000");
    await page.getByRole("button", { name: "Uložit smlouvu" }).click();
    await page.getByRole("heading", { name: "Dům Ukončení · Byt 1" }).waitFor({ timeout: 10_000 });

    await page.getByRole("button", { name: "Ukončit" }).click();
    await page.getByRole("heading", { name: "Ukončit smlouvu?" }).waitFor();
    // A contract terminated as of today still occupies the unit today (the
    // tenant hasn't moved out yet) — set the date to yesterday so the
    // "vacant again" assertion below reflects an actually-past move-out.
    await page.getByLabel("Datum ukončení nájmu").fill(yesterdayIso());
    await page.getByRole("button", { name: "Ukončit smlouvu" }).click();
    await expect(page.getByText("Předčasně ukončená")).toBeVisible();

    // The unit is vacant again once its only contract has been terminated
    // in the past.
    await clickNavLink(page, "Nemovitosti");
    await page.getByRole("link", { name: "Dům Ukončení" }).click();
    await openUnitDetail(page, "Byt 1");
    await expect(page.getByText("Jednotka je volná")).toBeVisible();
  });

  test("closes a terminated contract's deposit with a reasoned deduction", async ({ page }) => {
    const email = uniqueTestEmail("contracts-deposit-close");
    await provisionUser(email, "E2E Deposit Closing Workspace");
    await loginViaMagicLink(page, email);

    await createPropertyWithUnit(page, "Dům Uzavření kauce", "Byt 1");
    await openUnitDetail(page, "Byt 1");
    await page.getByRole("link", { name: "Sjednat smlouvu" }).click();
    await fillNewTenantStep(page, "Pavla", "Kauční");
    await fillPeriodStep(page, "2020-01-01", { indefinite: true });
    await fillFinancialStepAndReview(page, "12000", "15", "29000");
    await page.getByRole("button", { name: "Uložit smlouvu" }).click();
    await page.getByRole("heading", { name: "Dům Uzavření kauce · Byt 1" }).waitFor({ timeout: 10_000 });

    await openContractTab(page, "Kauce");
    await page.getByRole("button", { name: "Zapsat pohyb" }).click();
    const entryDialog = page.getByRole("dialog", { name: "Zapsat pohyb kauce" });
    await entryDialog.getByLabel("Částka").fill("29000");
    await entryDialog.getByRole("button", { name: "Uložit pohyb" }).click();
    await entryDialog.waitFor({ state: "hidden" });

    await page.getByRole("button", { name: "Ukončit" }).click();
    const terminateDialog = page.getByRole("dialog", { name: "Ukončit smlouvu?" });
    await terminateDialog.getByLabel("Datum ukončení nájmu").fill(yesterdayIso());
    await terminateDialog.getByRole("button", { name: "Ukončit smlouvu" }).click();
    await expect(page.getByRole("button", { name: "Uzavřít kauci" })).toBeVisible();

    await page.getByRole("button", { name: "Uzavřít kauci" }).click();
    const closingDialog = page.getByRole("dialog", { name: "Uzavřít kauci" });
    await closingDialog.getByRole("button", { name: "Přidat srážku" }).click();
    await closingDialog.getByLabel("Částka srážky 1").fill("500");
    await closingDialog.getByLabel("Důvod srážky 1").fill("Poškozený zámek");
    await closingDialog.getByRole("button", { name: "Potvrdit uzavření" }).click();
    await closingDialog.waitFor({ state: "hidden" });

    const heldAmount = page
      .getByText("Aktuálně drženo", { exact: true })
      .locator("xpath=following-sibling::p[1]");
    await expect(heldAmount).toHaveText("0,00 Kč");
    await expect(page.getByText("Poškozený zámek")).toBeVisible();
    await expect(page.getByText("Součást uzavření kauce").first()).toBeVisible();
  });

  test("a contract terminated ahead of a future date still shows as current occupancy", async ({
    page,
  }) => {
    const email = uniqueTestEmail("contracts-terminate-future");
    await provisionUser(email, "E2E Terminate Future Workspace");
    await loginViaMagicLink(page, email);

    await createPropertyWithUnit(page, "Dům Výpověď", "Byt 1");
    await openUnitDetail(page, "Byt 1");
    await page.getByRole("link", { name: "Sjednat smlouvu" }).click();
    await fillNewTenantStep(page, "Alena", "Veselá");
    await fillPeriodStep(page, "2020-01-01", { indefinite: true });
    await fillFinancialStepAndReview(page, "10000");
    await page.getByRole("button", { name: "Uložit smlouvu" }).click();
    await page.getByRole("heading", { name: "Dům Výpověď · Byt 1" }).waitFor({ timeout: 10_000 });

    // Notice given today, effective at a clearly future date — the tenant
    // is still living there for now.
    await page.getByRole("button", { name: "Ukončit" }).click();
    const terminateDialog = page.getByRole("dialog", { name: "Ukončit smlouvu?" });
    await terminateDialog.waitFor();
    await terminateDialog.getByLabel("Datum ukončení nájmu").fill("2099-12-31");
    await terminateDialog.getByRole("button", { name: "Ukončit smlouvu" }).click();
    await expect(page.getByText("Předčasně ukončená")).toBeVisible();

    await clickNavLink(page, "Nemovitosti");
    await page.getByRole("link", { name: "Dům Výpověď" }).click();
    await openUnitDetail(page, "Byt 1");
    await expect(page.getByText("Alena Veselá")).toBeVisible();
    await expect(page.getByText("Jednotka je volná")).not.toBeVisible();

    // The people list must agree: this person's current unit still shows.
    await clickNavLink(page, "Nájemníci");
    await page.getByRole("heading", { level: 1, name: "Nájemníci" }).waitFor();
    await expect(page.getByText("Dům Výpověď · Byt 1")).toBeVisible();
  });

  test("an archived person is excluded from the existing-tenant selector", async ({ page }) => {
    const email = uniqueTestEmail("contracts-archived-person");
    await provisionUser(email, "E2E Archived Person Workspace");
    await loginViaMagicLink(page, email);

    // Create and immediately archive a person.
    await clickNavLink(page, "Nájemníci");
    await page.getByRole("heading", { level: 1, name: "Nájemníci" }).waitFor();
    await page.getByRole("link", { name: "Přidat první osobu" }).click();
    await page.getByLabel("Jméno").fill("Archivovaný");
    await page.getByLabel("Příjmení").fill("Nájemník");
    await page.getByRole("button", { name: "Přidat osobu" }).click();
    await page.getByRole("heading", { name: "Archivovaný Nájemník" }).waitFor({ timeout: 10_000 });
    await page.getByRole("button", { name: "Archivovat osobu Archivovaný Nájemník" }).click();
    await page.getByRole("heading", { name: "Archivovat osobu?" }).waitFor();
    await page.getByRole("button", { name: "Archivovat", exact: true }).click();
    await expect(page.getByText("Archivováno")).toBeVisible();

    await createPropertyWithUnit(page, "Dům Archivace", "Byt 1");
    await openUnitDetail(page, "Byt 1");
    await page.getByRole("link", { name: "Sjednat smlouvu" }).click();
    await page.getByRole("heading", { name: "Nájemníci" }).waitFor();
    await page.getByLabel("Existující osoba").check();
    await expect(
      page.getByRole("option", { name: "Archivovaný Nájemník" }),
    ).toHaveCount(0);
  });

  test("the wizard is usable on a mobile viewport", async ({ page }) => {
    await page.setViewportSize({ width: 390, height: 844 });

    const email = uniqueTestEmail("contracts-mobile");
    await provisionUser(email, "E2E Mobile Contract Workspace");
    await loginViaMagicLink(page, email);

    await createPropertyWithUnit(page, "Dům Mobilní", "Byt 1");
    await openUnitDetail(page, "Byt 1");

    await page.getByRole("link", { name: "Sjednat smlouvu" }).click();
    await fillNewTenantStep(page, "Mobil", "Testovací");
    await fillPeriodStep(page, "2027-01-01", { indefinite: true });
    await fillFinancialStepAndReview(page, "9000");
    await page.getByRole("button", { name: "Uložit smlouvu" }).click();
    await page.getByRole("heading", { name: "Dům Mobilní · Byt 1" }).waitFor({ timeout: 10_000 });
  });

  test("visiting /app/contracts while unauthenticated redirects to /login", async ({ page }) => {
    await page.goto("/app/contracts");
    await expect(page).toHaveURL(/\/login$/);
  });

  test("adds a recurring charge, changes it from the next period, and ends another with no replacement", async ({
    page,
  }) => {
    const email = uniqueTestEmail("contracts-recurring-charges");
    await provisionUser(email, "E2E Recurring Charges Workspace");
    await loginViaMagicLink(page, email);

    await createPropertyWithUnit(page, "Dům Poplatky", "Byt 1");
    await openUnitDetail(page, "Byt 1");
    await page.getByRole("link", { name: "Sjednat smlouvu" }).click();
    await fillNewTenantStep(page, "Petra", "Malá");
    // Starts today so both charges below are immediately effective —
    // otherwise the "currently effective" totals would show zero until
    // that future date arrives. This also makes today the contract's own
    // billing-period anchor day, so both dialogs' period `<select>`s
    // default sensibly without needing an explicit selection below.
    await fillPeriodStep(page, todayIso(), { indefinite: true });
    await fillFinancialStepAndReview(page, "10000");
    await page.getByRole("button", { name: "Uložit smlouvu" }).click();
    await page.getByRole("heading", { name: "Dům Poplatky · Byt 1" }).waitFor({ timeout: 10_000 });

    await openContractTab(page, "Poplatky");
    await page.getByRole("heading", { name: "Poplatky", exact: true }).waitFor();
    await expect(page.getByText("Zatím žádné poplatky")).toBeVisible();

    // A settleable charge (water, participates in settlement). "Platí od"
    // already defaults to the current (inception) period — no selection
    // needed.
    await page.getByRole("button", { name: "Přidat poplatek" }).click();
    const createWaterDialog = page.getByRole("dialog", { name: "Přidat poplatek" });
    await createWaterDialog.waitFor();
    await createWaterDialog.getByLabel("Kategorie poplatku").selectOption("water");
    await createWaterDialog.getByLabel("Částka (Kč)").fill("650");
    await createWaterDialog.getByLabel(/zálohou/).check();
    await createWaterDialog.getByRole("button", { name: "Přidat poplatek" }).click();
    await createWaterDialog.waitFor({ state: "hidden" });

    // A fixed charge (waste, not settled).
    await page.getByRole("button", { name: "Přidat poplatek" }).click();
    const createWasteDialog = page.getByRole("dialog", { name: "Přidat poplatek" });
    await createWasteDialog.waitFor();
    await createWasteDialog.getByLabel("Kategorie poplatku").selectOption("waste");
    await createWasteDialog.getByLabel("Částka (Kč)").fill("300");
    await createWasteDialog.getByRole("button", { name: "Přidat poplatek" }).click();
    await createWasteDialog.waitFor({ state: "hidden" });

    // The contract has no `rent`-category charge, so its own 10 000 Kč
    // monthly rent (see fillFinancialStepAndReview above) is the
    // contractual-rent fallback, alongside waste (300) and water (650):
    // 10 000 + 300 + 650 = 10 950. The header caption and the table's own
    // footer must agree, since nothing scheduled is pending yet.
    await expect(page.getByText(/^Platné od .+ · 10 950,00 Kč měsíčně$/)).toBeVisible();
    const footerRow = page.getByText("Celkem měsíčně", { exact: true }).locator("xpath=ancestor::*[@role='row']");
    await expect(footerRow.getByRole("cell").nth(2)).toHaveText("10 950,00 Kč");
    await expect(page.getByText("Zahájení nájmu · 2 poplatky")).toBeVisible();

    // Change the water charge, effective from the next period — "Platí od"
    // already defaults to "the nearest period that hasn't started yet".
    // Scoped to the current-charges table specifically: "Historie změn"'s
    // own rows share the same `role="row"` and also mention "Vodné a
    // stočné" (its transition line embeds both the old and new amount),
    // so an unscoped page-wide lookup would ambiguously match both tables.
    const currentChargesTable = page.getByRole("table", { name: "Aktuální poplatky" });
    const waterRow = currentChargesTable.getByRole("row", { name: /Vodné a stočné/ });
    await waterRow.getByRole("button", { name: "Změnit" }).click();
    const supersedeDialog = page.getByRole("dialog", { name: "Upravit poplatek: Vodné a stočné" });
    await supersedeDialog.waitFor();
    await supersedeDialog.getByLabel("Částka (Kč)").fill("700");
    await supersedeDialog.getByRole("button", { name: "Uložit změny" }).click();
    await supersedeDialog.waitFor({ state: "hidden" });

    // The current-charges table keeps showing the *old* amount: the new
    // version hasn't taken effect yet, so it must not appear here — only
    // the change log below carries a not-yet-effective change.
    await expect(waterRow.getByText("650,00 Kč")).toBeVisible();
    await expect(waterRow.getByText("700,00 Kč")).not.toBeVisible();

    // The change log records the transition, dated to the next period,
    // with both the old and new amount.
    const changeLog = page.getByRole("table", { name: "Historie změn" });
    const nextPeriod = formatIsoDateCz(nextPeriodStartIso());
    await expect(changeLog.getByText(`od ${nextPeriod}`)).toBeVisible();
    await expect(changeLog.getByText(/Vodné a stočné \(záloha\) 650,00 → 700,00 Kč/)).toBeVisible();

    // The scheduled change hasn't started yet, so its own log row is above
    // the "Dnes" divider with a "Naplánováno" badge and its own
    // Upravit/Zrušit actions — the narrow "edit/delete a planned change"
    // exception (see CLAUDE.md's "Recurring charges" section).
    const plannedRow = changeLog.getByText(`od ${nextPeriod}`).locator("xpath=ancestor::*[@role='row']");
    await expect(plannedRow.getByText("Naplánováno")).toBeVisible();
    await expect(changeLog.getByText(/^Dnes /)).toBeVisible();

    // Correcting a mistake in the scheduled amount: edit it in place rather
    // than superseding it again — the log must still show exactly one
    // entry for this change afterward, now with the corrected value.
    await plannedRow.getByRole("button", { name: "Upravit" }).click();
    const editPlannedDialog = page.getByRole("dialog", { name: "Upravit naplánovanou změnu" });
    await editPlannedDialog.waitFor();
    await expect(editPlannedDialog.getByText("Vodné a stočné · zatím nezačala platit")).toBeVisible();
    await editPlannedDialog.getByLabel("Nová částka").fill("720");
    await editPlannedDialog.getByRole("button", { name: "Uložit změnu" }).click();
    await editPlannedDialog.waitFor({ state: "hidden" });

    // Still not effective yet, so the table is unaffected by the edit too.
    await expect(waterRow.getByText("650,00 Kč")).toBeVisible({ timeout: 10_000 });
    await expect(changeLog.getByText(/Vodné a stočné \(záloha\) 650,00 → 720,00 Kč/)).toBeVisible();
    await expect(changeLog.getByText(/650,00 → 700,00 Kč/)).not.toBeVisible();
    await expect(changeLog.getByText(`od ${nextPeriod}`)).toHaveCount(1);

    // Cancelling it altogether reverts to whatever was already running —
    // the entry disappears from the log entirely, with no trace left. The
    // table was never affected by the scheduled change in the first place.
    await plannedRow.getByRole("button", { name: "Zrušit" }).click();
    const cancelPlannedDialog = page.getByRole("dialog", { name: "Zrušit naplánovanou změnu?" });
    await cancelPlannedDialog.waitFor();
    await cancelPlannedDialog.getByRole("button", { name: "Zrušit změnu" }).click();
    await cancelPlannedDialog.waitFor({ state: "hidden" });

    await expect(waterRow.getByText("650,00 Kč")).toBeVisible({ timeout: 10_000 });
    await expect(changeLog.getByText(`od ${nextPeriod}`)).not.toBeVisible();
    await expect(changeLog.getByText(/650,00 → 720,00 Kč/)).not.toBeVisible();

    // End the fixed (waste) charge with no replacement — "Platí do"
    // already defaults to the end of the currently active period. Scoped
    // to the current-charges table for the same reason `waterRow` is above.
    const wasteRow = currentChargesTable.getByRole("row", { name: /Odpad/ });
    await wasteRow.getByRole("button", { name: "Ukončit" }).click();
    const endDialog = page.getByRole("dialog", { name: "Ukončit poplatek: Odpad?" });
    await endDialog.waitFor();
    await endDialog.getByRole("button", { name: "Ukončit poplatek" }).click();
    await endDialog.waitFor({ state: "hidden" });

    await expect(wasteRow.getByRole("button", { name: "Změnit" })).not.toBeVisible();
    await expect(wasteRow.getByRole("button", { name: "Ukončit" })).not.toBeVisible();
    await expect(changeLog.getByText(/Odpad \(pevná platba\) ukončeno/)).toBeVisible();

    // Reload and verify persistence — the scheduled change was cancelled
    // above, so the water charge is still just its original 650,00 Kč.
    await page.reload();
    await page.getByRole("heading", { name: "Poplatky", exact: true }).waitFor();
    await expect(waterRow.getByText("650,00 Kč")).toBeVisible();
    await expect(wasteRow.getByRole("button", { name: "Změnit" })).not.toBeVisible();
  });

  test("records one-off debit and credit adjustments merged into the change log, edits and cancels a planned one, preserving history across reload", async ({
    page,
  }) => {
    const email = uniqueTestEmail("contracts-adjustments");
    await provisionUser(email, "E2E Adjustments Workspace");
    await loginViaMagicLink(page, email);

    await createPropertyWithUnit(page, "Dům Úpravy", "Byt 1");
    await openUnitDetail(page, "Byt 1");
    await page.getByRole("link", { name: "Sjednat smlouvu" }).click();
    await fillNewTenantStep(page, "Tomáš", "Poplatkový");
    await fillPeriodStep(page, "2020-01-01", { indefinite: true });
    await fillFinancialStepAndReview(page, "10000");
    await page.getByRole("button", { name: "Uložit smlouvu" }).click();
    await page.getByRole("heading", { name: "Dům Úpravy · Byt 1" }).waitFor({ timeout: 10_000 });

    await openContractTab(page, "Poplatky");
    const changeLog = page.getByRole("table", { name: "Historie změn" });
    await changeLog.waitFor();

    // A debit scheduled several periods out via the last (furthest-future)
    // option — still "planned", so editable and cancelable right away.
    await page.getByRole("button", { name: "Přidat úpravu" }).click();
    const debitDialog = page.getByRole("dialog", { name: "Přidat jednorázovou úpravu" });
    await debitDialog.waitFor();
    await debitDialog.getByLabel("Typ úpravy").selectOption("debit");
    await debitDialog.getByLabel("Částka").fill("500");
    const debitOptions = await debitDialog.getByLabel("Datum účinnosti").locator("option").allTextContents();
    await debitDialog.getByLabel("Datum účinnosti").selectOption({ label: debitOptions[debitOptions.length - 1] });
    await debitDialog.getByLabel("Důvod (povinný)").fill("Pokuta za pozdní platbu");
    await debitDialog.getByRole("button", { name: "Uložit úpravu" }).click();
    await debitDialog.waitFor({ state: "hidden" });
    await expect(
      changeLog.getByText(/Jednorázová úprava \(debet\): Pokuta za pozdní platbu \+500,00 Kč/),
    ).toBeVisible();

    // A credit for something that already happened — the dialog's own
    // default period (containing today) is already effective, so it must
    // show read-only in the log, with no Upravit/Zrušit actions.
    await page.getByRole("button", { name: "Přidat úpravu" }).click();
    const creditDialog = page.getByRole("dialog", { name: "Přidat jednorázovou úpravu" });
    await creditDialog.waitFor();
    await creditDialog.getByLabel("Typ úpravy").selectOption("credit");
    await creditDialog.getByLabel("Částka").fill("200");
    await creditDialog.getByLabel("Důvod (povinný)").fill("Dobropis za hluk");
    await creditDialog.getByRole("button", { name: "Uložit úpravu" }).click();
    await creditDialog.waitFor({ state: "hidden" });
    const creditLine = changeLog.getByText(/Jednorázová úprava \(kredit\): Dobropis za hluk −200,00 Kč/);
    await expect(creditLine).toBeVisible();
    const creditRow = creditLine.locator("xpath=ancestor::*[@role='row']");
    await expect(creditRow.getByText("Naplánováno")).not.toBeVisible();
    await expect(creditRow.getByRole("button", { name: "Upravit" })).not.toBeVisible();

    // Edit the planned debit through the log row's own Upravit link.
    const debitLine = changeLog.getByText(/Jednorázová úprava \(debet\): Pokuta za pozdní platbu/);
    const debitRow = debitLine.locator("xpath=ancestor::*[@role='row']");
    await debitRow.getByRole("button", { name: "Upravit" }).click();
    const editDialog = page.getByRole("dialog", { name: "Upravit naplánovanou úpravu" });
    await editDialog.waitFor();
    await editDialog.getByLabel("Částka").fill("600");
    await editDialog.getByRole("button", { name: "Uložit úpravu" }).click();
    await editDialog.waitFor({ state: "hidden" });
    await expect(
      changeLog.getByText(/Jednorázová úprava \(debet\): Pokuta za pozdní platbu \+600,00 Kč/),
    ).toBeVisible();

    // Cancel it outright via the confirm dialog reachable from the same row.
    await debitRow.getByRole("button", { name: "Zrušit" }).click();
    const cancelDialog = page.getByRole("dialog", { name: "Zrušit naplánovanou úpravu?" });
    await cancelDialog.waitFor();
    await cancelDialog.getByRole("button", { name: "Zrušit úpravu" }).click();
    await cancelDialog.waitFor({ state: "hidden" });
    await expect(changeLog.getByText(/Pokuta za pozdní platbu/)).not.toBeVisible();

    // Reload and verify the never-cancelled credit survives, and the
    // cancelled debit really is gone for good.
    await page.reload();
    await changeLog.waitFor();
    await expect(changeLog.getByText(/Dobropis za hluk/)).toBeVisible();
    await expect(changeLog.getByText(/Pokuta za pozdní platbu/)).not.toBeVisible();
  });

  test("filters the contracts list by property, combines with state, and persists across reload", async ({
    page,
  }) => {
    const email = uniqueTestEmail("contracts-list-filters");
    await provisionUser(email, "E2E Contracts List Workspace");
    await loginViaMagicLink(page, email);

    await createPropertyWithUnit(page, "Klatovská 108", "Byt 1");
    await openUnitDetail(page, "Byt 1");
    await createIndefiniteContract(page, "Petra", "Malá", "12000");
    await page.getByRole("heading", { name: "Klatovská 108 · Byt 1" }).waitFor({ timeout: 10_000 });

    await createAdditionalPropertyWithUnit(page, "Vinohradská 12", "Byt 2");
    await openUnitDetail(page, "Byt 2");
    await createIndefiniteContract(page, "Petr", "Malý", "15000");
    await page.getByRole("heading", { name: "Vinohradská 12 · Byt 2" }).waitFor({ timeout: 10_000 });

    await clickNavLink(page, "Smlouvy");
    await page.getByRole("heading", { level: 1, name: "Nájemní smlouvy" }).waitFor();
    await expect(page.getByText("2 z 2 nájmů")).toBeVisible();

    // Narrow to one property. Clicking the <label> itself (not the
    // checkbox role directly): the real input is visually hidden via
    // Tailwind's sr-only (absolute + clip-rect, collapsed to ~0 visible
    // area), so Playwright's own point-based actionability check can never
    // find a valid click target on the input itself — a real mouse user
    // clicking anywhere on the label still toggles it natively regardless,
    // since that's ordinary <label>/<input> association, unrelated to
    // Playwright's stricter geometry requirement.
    await page.getByRole("button", { name: "Všechny nemovitosti" }).click();
    await page.locator("label").filter({ hasText: "Klatovská 108" }).click();
    await expect(page.getByText("1 z 2 nájmů")).toBeVisible();
    await expect(page.getByRole("button", { name: "Klatovská 108" })).toBeVisible();
    await expect(page.getByText("Byt 1")).toBeVisible();
    await expect(page.getByText("Byt 2")).not.toBeVisible();
    await expect(page).toHaveURL(/properties=.*Klatovsk/);

    // Reload: the filter survives from the URL alone.
    await page.reload();
    await page.getByRole("heading", { level: 1, name: "Nájemní smlouvy" }).waitFor();
    await expect(page.getByText("1 z 2 nájmů")).toBeVisible();
    await expect(page.getByRole("button", { name: "Klatovská 108" })).toBeVisible();

    // Combine with a state filter that can't match anything left.
    await page.getByRole("button", { name: "Všechny stavy" }).click();
    await page.locator("label").filter({ hasText: "Zrušené" }).click();
    await expect(page.getByText("Žádné smlouvy v tomto filtru")).toBeVisible();
    await expect(page.getByText("Zkuste jinou nemovitost nebo stav.")).toBeVisible();

    // Clearing filters restores the full list.
    await page.getByRole("button", { name: "Zrušit filtry" }).click();
    await expect(page.getByText("2 z 2 nájmů")).toBeVisible();
    await expect(page.getByText("Byt 1")).toBeVisible();
    await expect(page.getByText("Byt 2")).toBeVisible();
  });

  test("the ending-soon banner's Otevřít link opens the correct contract", async ({ page }) => {
    const email = uniqueTestEmail("contracts-ending-soon");
    await provisionUser(email, "E2E Ending Soon Workspace");
    await loginViaMagicLink(page, email);

    await createPropertyWithUnit(page, "Dům Brzy Končí", "Byt 5");
    await openUnitDetail(page, "Byt 5");
    await page.getByRole("link", { name: "Sjednat smlouvu" }).click();
    await fillNewTenantStep(page, "Eva", "Krátká");
    // Starts today, ends well within the 30-day "ending soon" window.
    await fillPeriodStep(page, todayIso(), { endsOn: daysFromTodayIso(15) });
    await fillFinancialStepAndReview(page, "9000");
    await page.getByRole("button", { name: "Uložit smlouvu" }).click();
    await page.getByRole("heading", { name: "Dům Brzy Končí · Byt 5" }).waitFor({ timeout: 10_000 });

    await clickNavLink(page, "Smlouvy");
    await page.getByRole("heading", { level: 1, name: "Nájemní smlouvy" }).waitFor();

    await expect(page.getByText(/Dům Brzy Končí · Byt 5: nájem končí za/)).toBeVisible();
    await page.getByRole("link", { name: "Otevřít" }).click();
    await page.getByRole("heading", { name: "Dům Brzy Končí · Byt 5" }).waitFor({ timeout: 10_000 });
  });
});
