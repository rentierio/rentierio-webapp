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

/** `days` from today as `YYYY-MM-DD` — used by the obligations/adjustments
 * test to pick an "as of" date safely after both the rent obligation's due
 * day (the 15th of the current month) and the adjustments' own effective
 * date (today), regardless of what day of the month the suite happens to
 * run on. */
function daysFromTodayIso(days: number): string {
  const date = new Date();
  date.setDate(date.getDate() + days);
  const year = date.getFullYear();
  const month = String(date.getMonth() + 1).padStart(2, "0");
  const day = String(date.getDate()).padStart(2, "0");
  return `${year}-${month}-${day}`;
}

/** A recurring charge's supersession requires the new version's validFrom
 * to be strictly after the version it replaces (see
 * `domain::recurring_charge::validate_supersession`) — a test that creates
 * a charge effective from today and then edits it needs a date strictly
 * later than today for that edit. */
function tomorrowIso(): string {
  const tomorrow = new Date();
  tomorrow.setDate(tomorrow.getDate() + 1);
  const year = tomorrow.getFullYear();
  const month = String(tomorrow.getMonth() + 1).padStart(2, "0");
  const day = String(tomorrow.getDate()).padStart(2, "0");
  return `${year}-${month}-${day}`;
}

/** The main nav lives in the always-visible desktop sidebar, but behind a
 * disclosure toggle on a mobile viewport — clicking it first only when
 * it's actually present lets every helper below work unmodified in both
 * `properties.spec.ts`/`contracts.spec.ts` desktop tests and this file's
 * own mobile-viewport test. */
async function clickNavLink(page: Page, label: string): Promise<void> {
  const mobileToggle = page.getByRole("button", { name: "Otevřít navigaci" });
  if (await mobileToggle.isVisible().catch(() => false)) {
    await mobileToggle.click();
  }
  await page.getByRole("link", { name: label }).click();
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

    // Redirected to the new contract's own detail page.
    await page.getByRole("heading", { name: "Dům Testovací · Byt 1" }).waitFor({ timeout: 10_000 });
    // Scoped to the "Měsíční nájemné" field specifically: with no
    // recurring charges yet, the Poplatky section's own totals now show
    // this same 15 000,00 Kč too, as the contractual-rent fallback.
    await expect(
      page.getByText("Měsíční nájemné", { exact: true }).locator("xpath=following-sibling::p[1]"),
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
    await expect(page.getByText("1. 1. 2027 – neurčito")).toBeVisible();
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

  test("adds, edits, and ends recurring charges, preserving history and totals", async ({ page }) => {
    const email = uniqueTestEmail("contracts-recurring-charges");
    await provisionUser(email, "E2E Recurring Charges Workspace");
    await loginViaMagicLink(page, email);

    await createPropertyWithUnit(page, "Dům Poplatky", "Byt 1");
    await openUnitDetail(page, "Byt 1");
    await page.getByRole("link", { name: "Sjednat smlouvu" }).click();
    await fillNewTenantStep(page, "Petra", "Malá");
    // Starts today so both charges below are immediately effective —
    // otherwise the "currently effective" totals would show zero until
    // that future date arrives.
    await fillPeriodStep(page, todayIso(), { indefinite: true });
    await fillFinancialStepAndReview(page, "10000");
    await page.getByRole("button", { name: "Uložit smlouvu" }).click();
    await page.getByRole("heading", { name: "Dům Poplatky · Byt 1" }).waitFor({ timeout: 10_000 });

    await page.getByRole("heading", { name: "Poplatky", exact: true }).waitFor();
    await expect(page.getByText("Zatím žádné poplatky")).toBeVisible();

    // A settleable charge (water, participates in settlement).
    await page.getByRole("button", { name: "Přidat poplatek" }).click();
    const createWaterDialog = page.getByRole("dialog", { name: "Přidat poplatek" });
    await createWaterDialog.waitFor();
    await createWaterDialog.getByLabel("Kategorie poplatku").selectOption("water");
    await createWaterDialog.getByLabel("Částka (Kč)").fill("650");
    await createWaterDialog.getByLabel("Platí od").fill(todayIso());
    await createWaterDialog.getByLabel(/zálohou/).check();
    await createWaterDialog.getByRole("button", { name: "Přidat poplatek" }).click();
    await createWaterDialog.waitFor({ state: "hidden" });

    // A fixed charge (waste, not settled).
    await page.getByRole("button", { name: "Přidat poplatek" }).click();
    const createWasteDialog = page.getByRole("dialog", { name: "Přidat poplatek" });
    await createWasteDialog.waitFor();
    await createWasteDialog.getByLabel("Kategorie poplatku").selectOption("waste");
    await createWasteDialog.getByLabel("Částka (Kč)").fill("300");
    await createWasteDialog.getByLabel("Platí od").fill(todayIso());
    await createWasteDialog.getByRole("button", { name: "Přidat poplatek" }).click();
    await createWasteDialog.waitFor({ state: "hidden" });

    // Each label is immediately followed by its own amount in the same
    // <div> — scoping this way (with an exact match, since Playwright's
    // text matcher is substring by default) means a fixed/settleable
    // swap actually fails the assertion instead of just relocating a
    // string that would still be present, just under the other label.
    // The contract has no `rent`-category charge, so its own 10 000 Kč
    // monthly rent (see fillFinancialStepAndReview below) is the fixed
    // total's contractual-rent fallback, alongside the 300 Kč waste
    // charge: fixed 10 300 Kč, settleable 650 Kč, total 10 950 Kč.
    const fixedAmount = page
      .getByText("Pevné poplatky", { exact: true })
      .locator("xpath=following-sibling::p[1]");
    const settleableAmount = page
      .getByText("Zálohy k vyúčtování", { exact: true })
      .locator("xpath=following-sibling::p[1]");
    const totalAmount = page
      .getByText("Aktuálně celkem měsíčně", { exact: true })
      .locator("xpath=following-sibling::p[1]");
    await expect(fixedAmount).toHaveText("10 300,00 Kč");
    await expect(settleableAmount).toHaveText("650,00 Kč");
    await expect(totalAmount).toHaveText("10 950,00 Kč");

    // Edit (supersede) the water charge going forward.
    const waterCard = page.locator("li", { hasText: "Vodné a stočné" });
    await waterCard.getByRole("button", { name: "Upravit" }).click();
    const supersedeDialog = page.getByRole("dialog", { name: "Upravit poplatek: Vodné a stočné" });
    await supersedeDialog.waitFor();
    await supersedeDialog.getByLabel("Částka (Kč)").fill("700");
    await supersedeDialog.getByLabel("Platí od").fill(tomorrowIso());
    await supersedeDialog.getByRole("button", { name: "Uložit změny" }).click();
    await supersedeDialog.waitFor({ state: "hidden" });

    // The old version stays visible in history; the new one is scheduled
    // to start tomorrow, so it isn't "Aktuální" yet.
    await expect(waterCard.getByText(/650,00 Kč ·/)).toBeVisible();
    await expect(waterCard.getByText(/700,00 Kč ·/)).toBeVisible();
    await expect(waterCard.getByText("Historie")).toBeVisible();

    // End the fixed (waste) charge with no replacement.
    const wasteCard = page.locator("li", { hasText: "Odpad" });
    await wasteCard.getByRole("button", { name: "Ukončit" }).click();
    const endDialog = page.getByRole("dialog", { name: "Ukončit poplatek: Odpad?" });
    await endDialog.waitFor();
    await endDialog.getByLabel("Platí do").fill(todayIso());
    await endDialog.getByRole("button", { name: "Ukončit poplatek" }).click();
    await endDialog.waitFor({ state: "hidden" });

    await expect(wasteCard.getByRole("button", { name: "Upravit" })).not.toBeVisible();
    await expect(wasteCard.getByRole("button", { name: "Ukončit" })).not.toBeVisible();

    // Reload and verify persistence.
    await page.reload();
    await page.getByRole("heading", { name: "Poplatky", exact: true }).waitFor();
    await expect(waterCard.getByText("Historie")).toBeVisible();
    await expect(wasteCard.getByRole("button", { name: "Upravit" })).not.toBeVisible();
  });

  test("generates a monthly obligation breakdown and combines it with adjustments in expected totals", async ({
    page,
  }) => {
    const email = uniqueTestEmail("contracts-obligations");
    await provisionUser(email, "E2E Obligations Workspace");
    await loginViaMagicLink(page, email);

    await createPropertyWithUnit(page, "Dům Obligace", "Byt 1");
    await openUnitDetail(page, "Byt 1");
    await page.getByRole("link", { name: "Sjednat smlouvu" }).click();
    await fillNewTenantStep(page, "Tomáš", "Poplatkový");
    // A fixed past start (not today) so the current month is always fully
    // within the contract's occupied window — otherwise, whenever the
    // suite happens to run on a day other than the 1st, the rent
    // fallback would be prorated to a different amount each run.
    await fillPeriodStep(page, "2020-01-01", { indefinite: true });
    await fillFinancialStepAndReview(page, "10000");
    await page.getByRole("button", { name: "Uložit smlouvu" }).click();
    await page.getByRole("heading", { name: "Dům Obligace · Byt 1" }).waitFor({ timeout: 10_000 });

    await page.getByRole("heading", { name: "Časová osa poplatků" }).waitFor();
    await expect(page.getByText("Zatím žádné úpravy")).toBeVisible();

    // No recurring charges exist yet, so generating the current month must
    // produce exactly the contractual-rent fallback row, unprorated (the
    // contract has occupied the whole month since 2020).
    const currentMonth = todayIso().slice(0, 7);
    await page.getByLabel("Měsíc").fill(currentMonth);
    await page.getByRole("button", { name: "Vygenerovat" }).click();
    const rentRow = page.locator("li", { hasText: "Smluvní nájemné" });
    await expect(rentRow).toBeVisible({ timeout: 10_000 });
    await expect(rentRow).toContainText("10 000,00 Kč");
    await expect(rentRow.getByText("Poměrná část")).not.toBeVisible();

    // Regenerating the same month must replace, not accumulate, rows.
    await page.getByRole("button", { name: "Vygenerovat" }).click();
    await expect(page.locator("li", { hasText: "Smluvní nájemné" })).toHaveCount(1);

    // A debit and a credit adjustment, both effective today, combine with
    // the rent fallback into this month's expected total.
    await page.getByRole("button", { name: "Přidat úpravu" }).click();
    const debitDialog = page.getByRole("dialog", { name: "Přidat jednorázovou úpravu" });
    await debitDialog.waitFor();
    await debitDialog.getByLabel("Typ úpravy").selectOption("debit");
    await debitDialog.getByLabel("Částka").fill("500");
    await debitDialog.getByLabel("Datum účinnosti").fill(todayIso());
    await debitDialog.getByLabel("Důvod (povinný)").fill("Pokuta za pozdní platbu");
    await debitDialog.getByRole("button", { name: "Uložit úpravu" }).click();
    await debitDialog.waitFor({ state: "hidden" });
    // The "Přidat úpravu" dialog stays mounted (just closed) with its
    // textarea still holding the typed reason, so this is scoped to a
    // <p> — the rendered row, not the hidden dialog's form field.
    await expect(page.locator("p", { hasText: "Pokuta za pozdní platbu" })).toBeVisible();

    await page.getByRole("button", { name: "Přidat úpravu" }).click();
    const creditDialog = page.getByRole("dialog", { name: "Přidat jednorázovou úpravu" });
    await creditDialog.waitFor();
    await creditDialog.getByLabel("Typ úpravy").selectOption("credit");
    await creditDialog.getByLabel("Částka").fill("200");
    await creditDialog.getByLabel("Datum účinnosti").fill(todayIso());
    await creditDialog.getByLabel("Důvod (povinný)").fill("Dobropis za hluk");
    await creditDialog.getByRole("button", { name: "Uložit úpravu" }).click();
    await creditDialog.waitFor({ state: "hidden" });
    await expect(page.locator("p", { hasText: "Dobropis za hluk" })).toBeVisible();

    // The monthly-totals table always includes the rent fallback (grouped
    // by its own period, independent of "as of" date):
    // 10 000 (rent fallback) + 500 (debit) - 200 (credit) = 10 300 Kč.
    await expect(page.getByRole("cell", { name: "10 300,00 Kč" })).toBeVisible();

    // "As of" totals only count what's actually due/effective by that
    // date — the rent fallback isn't due until the 15th, so an "as of"
    // date safely past both that due day and the adjustments' own
    // effective date (today) is needed to include all three.
    const asOfTotal = page
      .getByText("Očekáváno celkem ke zvolenému dni", { exact: true })
      .locator("xpath=following-sibling::p[1]");
    await page.getByLabel("Stav ke dni").fill(daysFromTodayIso(45));
    await expect(asOfTotal).toHaveText("10 300,00 Kč");

    // Reload and verify persistence. The "as of" date input resets to
    // today on a fresh mount, so it's set again before re-checking.
    await page.reload();
    await page.getByRole("heading", { name: "Časová osa poplatků" }).waitFor();
    await expect(page.locator("p", { hasText: "Pokuta za pozdní platbu" })).toBeVisible();
    await expect(page.locator("p", { hasText: "Dobropis za hluk" })).toBeVisible();
    await page.getByLabel("Stav ke dni").fill(daysFromTodayIso(45));
    await expect(asOfTotal).toHaveText("10 300,00 Kč");
  });
});
