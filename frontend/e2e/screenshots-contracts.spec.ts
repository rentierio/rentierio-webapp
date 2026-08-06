import path from "node:path";

import { type Page, test } from "@playwright/test";

import { waitForMagicLinkUrl } from "./helpers/mailpit";
import { provisionUser } from "./helpers/provisionUser";
import { uniqueTestEmail } from "./helpers/testEmail";

// docs/screenshots/pr-6/ at the repository root, not frontend/ — this PR's
// (people and rental contracts) own screenshot set, kept separate from
// screenshots.spec.ts's pr-5 (properties/units) set.
const SCREENSHOT_DIR = path.resolve(import.meta.dirname, "../../docs/screenshots/pr-6");

function screenshotPath(filename: string): string {
  return path.join(SCREENSHOT_DIR, filename);
}

async function waitForFontsReady(page: Page): Promise<void> {
  await page.evaluate(() => document.fonts.ready);
}

async function loginViaMagicLink(page: Page, email: string): Promise<void> {
  await page.goto("/login");
  await page.getByLabel("E-mail").fill(email);
  await page.getByRole("button", { name: "Odeslat přihlašovací odkaz" }).click();
  await page.getByRole("heading", { level: 1, name: "Zkontrolujte svůj e-mail" }).waitFor();

  const magicLinkUrl = await waitForMagicLinkUrl(email);
  await page.goto(magicLinkUrl);
  await page.getByRole("heading", { level: 1, name: "Přehled" }).waitFor();
}

async function createPropertyWithUnit(
  page: Page,
  propertyName: string,
  unitName: string,
): Promise<void> {
  await page.getByRole("link", { name: "Nemovitosti" }).click();
  await page.getByRole("heading", { level: 1, name: "Nemovitosti" }).waitFor();
  await page.getByRole("link", { name: "Založit první nemovitost" }).click();

  await page.getByRole("heading", { name: "Základní informace" }).waitFor();
  await page.getByLabel("Interní název nemovitosti").fill(propertyName);
  await page.getByRole("button", { name: "Pokračovat" }).click();

  await page.getByRole("heading", { name: "Adresa" }).waitFor();
  await page.getByLabel("Ulice").fill("Křižíkova");
  await page.getByLabel("Číslo popisné").fill("18");
  await page.getByLabel("Město").fill("Praha");
  await page.getByLabel("PSČ").fill("186 00");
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

test.describe("PR-6 screenshots (people and rental contracts)", () => {
  test("people: empty state and list with an occupant — desktop", async ({ page }) => {
    await page.setViewportSize({ width: 1440, height: 900 });
    const email = uniqueTestEmail("shot-people-desktop");
    await provisionUser(email, "Screenshot Workspace");
    await loginViaMagicLink(page, email);

    await page.getByRole("link", { name: "Nájemníci" }).click();
    await page.getByRole("heading", { level: 1, name: "Nájemníci" }).waitFor();
    await page.getByText("Zatím žádné osoby").waitFor();
    await waitForFontsReady(page);
    await page.screenshot({ path: screenshotPath("people-empty-desktop.png") });

    await page.getByRole("link", { name: "Přidat první osobu" }).click();
    await page.getByRole("heading", { name: "Přidat osobu" }).waitFor();
    await page.getByLabel("Jméno").fill("Jana");
    await page.getByLabel("Příjmení").fill("Nováková");
    await page.getByLabel("E-mail (nepovinné)").fill("jana.novakova@example.test");
    await page.getByLabel("Telefon (nepovinné)").fill("+420 700 000 000");
    await page.getByRole("button", { name: "Přidat osobu" }).click();
    await page.getByRole("heading", { name: "Jana Nováková" }).waitFor({ timeout: 10_000 });
    await waitForFontsReady(page);
    await page.screenshot({ path: screenshotPath("person-detail-desktop.png") });

    await page.getByRole("link", { name: "Nájemníci" }).click();
    await page.getByRole("heading", { level: 1, name: "Nájemníci" }).waitFor();
    await page.getByText("Jana Nováková").waitFor();
    await waitForFontsReady(page);
    await page.screenshot({ path: screenshotPath("people-list-desktop.png") });
  });

  test("rental contract: wizard, unit occupancy, and contract detail — desktop", async ({
    page,
  }) => {
    await page.setViewportSize({ width: 1440, height: 900 });
    const email = uniqueTestEmail("shot-contract-desktop");
    await provisionUser(email, "Screenshot Workspace");
    await loginViaMagicLink(page, email);

    await createPropertyWithUnit(page, "Dům Křižíkova", "Byt 1");
    await page.getByRole("link", { name: "Byt 1", exact: true }).click();
    await page.getByRole("heading", { name: "Byt 1" }).waitFor();
    await page.getByText("Jednotka je volná").waitFor();
    await waitForFontsReady(page);
    await page.screenshot({ path: screenshotPath("unit-detail-vacant-desktop.png") });

    await page.getByRole("link", { name: "Sjednat smlouvu" }).click();
    await page.getByRole("heading", { name: "Nájemníci" }).waitFor();
    await page.getByLabel("Jméno").fill("Petr");
    await page.getByLabel("Příjmení").fill("Svoboda");
    await page.getByLabel("E-mail (nepovinné)").fill("petr.svoboda@example.test");
    await waitForFontsReady(page);
    await page.screenshot({
      path: screenshotPath("contract-wizard-tenants-desktop.png"),
      fullPage: true,
    });
    await page.getByRole("button", { name: "Pokračovat" }).click();

    await page.getByRole("heading", { name: "Doba nájmu" }).waitFor();
    const today = new Date();
    const startsOn = `${today.getFullYear()}-${String(today.getMonth() + 1).padStart(2, "0")}-${String(today.getDate()).padStart(2, "0")}`;
    await page.getByLabel("Datum zahájení").fill(startsOn);
    await page.getByLabel("Smlouva na dobu neurčitou").check();
    await page.getByRole("button", { name: "Pokračovat" }).click();

    await page.getByRole("heading", { name: "Finanční podmínky" }).waitFor();
    await page.getByLabel("Měsíční nájemné (Kč)").fill("14500");
    await page.getByLabel("Vratná kauce (Kč)").fill("29000");
    await page.getByLabel("Den splatnosti nájemného").fill("15");
    await page.getByRole("button", { name: "Pokračovat" }).click();

    await page.getByRole("heading", { name: "Kontrola a uložení" }).waitFor();
    await page.getByText("Petr Svoboda").waitFor();
    await waitForFontsReady(page);
    await page.screenshot({
      path: screenshotPath("contract-wizard-review-desktop.png"),
      fullPage: true,
    });

    await page.getByRole("button", { name: "Uložit smlouvu" }).click();
    await page.getByRole("heading", { name: "Dům Křižíkova · Byt 1" }).waitFor({ timeout: 10_000 });
    await waitForFontsReady(page);
    await page.screenshot({ path: screenshotPath("contract-detail-desktop.png") });

    await page.getByRole("link", { name: "Nemovitosti" }).click();
    await page.getByRole("link", { name: "Dům Křižíkova" }).click();
    await page.getByRole("link", { name: "Byt 1", exact: true }).click();
    await page.getByRole("heading", { name: "Byt 1" }).waitFor();
    await page.getByText("Petr Svoboda").waitFor();
    await waitForFontsReady(page);
    await page.screenshot({ path: screenshotPath("unit-detail-occupied-desktop.png") });

    await page.getByRole("link", { name: "Smlouvy" }).click();
    await page.getByRole("heading", { level: 1, name: "Nájemní smlouvy" }).waitFor();
    await page.getByText("Petr Svoboda").waitFor();
    await waitForFontsReady(page);
    await page.screenshot({ path: screenshotPath("contracts-list-desktop.png") });
  });

  test("rental contract wizard — mobile", async ({ page }) => {
    await page.setViewportSize({ width: 390, height: 844 });
    const email = uniqueTestEmail("shot-contract-mobile");
    await provisionUser(email, "Screenshot Workspace");
    await loginViaMagicLink(page, email);

    await page.getByRole("button", { name: "Otevřít navigaci" }).click();
    await createPropertyWithUnit(page, "Dům Křižíkova", "Byt 1");
    await page.getByRole("link", { name: "Byt 1", exact: true }).click();
    await page.getByRole("heading", { name: "Byt 1" }).waitFor();

    await page.getByRole("link", { name: "Sjednat smlouvu" }).click();
    await page.getByRole("heading", { name: "Nájemníci" }).waitFor();
    await page.getByLabel("Jméno").fill("Mobil");
    await page.getByLabel("Příjmení").fill("Testovací");
    await waitForFontsReady(page);
    await page.screenshot({
      path: screenshotPath("contract-wizard-tenants-mobile.png"),
      fullPage: true,
    });
  });
});
