import { expect, test } from "@playwright/test";
import type { Page } from "@playwright/test";

import { waitForMagicLinkUrl } from "./helpers/mailpit";
import { provisionUser } from "./helpers/provisionUser";
import { uniqueTestEmail } from "./helpers/testEmail";

/**
 * Logs in through the real magic-link flow and lands on the authenticated
 * dashboard. Every navigation after this must go through UI interactions
 * (link/button clicks) or `page.reload()` rather than `page.goto("/some
 * /path")`: the magic link's host (`PUBLIC_APP_URL`, "localhost") differs
 * from Playwright's `baseURL` ("127.0.0.1"), so a `page.goto()` with a
 * relative path would resolve against a different origin than the one the
 * session cookie was set on and silently look unauthenticated.
 */
async function loginViaMagicLink(page: Page, email: string): Promise<void> {
  await page.goto("/login");
  await page.getByLabel("E-mail").fill(email);
  await page.getByRole("button", { name: "Odeslat přihlašovací odkaz" }).click();
  await page.getByRole("heading", { level: 1, name: "Zkontrolujte svůj e-mail" }).waitFor();

  const magicLinkUrl = await waitForMagicLinkUrl(email);
  await page.goto(magicLinkUrl);
  await page.getByRole("heading", { level: 1, name: "Přehled" }).waitFor();
}

async function openProperties(page: Page): Promise<void> {
  await page.getByRole("link", { name: "Nemovitosti" }).click();
  await page.getByRole("heading", { level: 1, name: "Nemovitosti" }).waitFor();
}

test.describe("property and unit management", () => {
  test("full wizard flow: create, view, edit, add, reload, and archive", async ({ page }) => {
    const errors: string[] = [];
    page.on("pageerror", (error) => errors.push(String(error)));

    const email = uniqueTestEmail("properties-flow");
    await provisionUser(email, "E2E Properties Workspace");
    await loginViaMagicLink(page, email);

    await openProperties(page);
    await expect(page.getByText("Zatím žádné nemovitosti")).toBeVisible();

    await page.getByRole("link", { name: "Založit první nemovitost" }).click();
    await expect(page.getByRole("heading", { name: "Základní informace" })).toBeVisible();

    // Step 1: basic information.
    await page.getByLabel("Interní název nemovitosti").fill("Testovací dům");
    await page.getByLabel("Poznámka (nepovinné)").fill("Klíče jsou u sousedů v čísle 20.");
    await page.getByRole("button", { name: "Pokračovat" }).click();

    // Step 2: address.
    await expect(page.getByRole("heading", { name: "Adresa" })).toBeVisible();
    await page.getByLabel("Ulice").fill("Ukázková");
    await page.getByLabel("Číslo popisné").fill("12");
    await page.getByLabel("Město").fill("Praha");
    await page.getByLabel("PSČ").fill("110 00");
    await page.getByRole("button", { name: "Pokračovat" }).click();

    // Step 3: unit count.
    await expect(page.getByRole("heading", { name: "Počet jednotek" })).toBeVisible();
    await page.getByLabel("Zadat počet jednotek").check();
    const countInput = page.getByRole("spinbutton", { name: "Počet jednotek" });
    await countInput.fill("2");
    await page.getByRole("button", { name: "Pokračovat" }).click();

    // Step 4: configure each unit, on different floors — one via a floor
    // shortcut button, one by typing the floor directly.
    await expect(page.getByRole("heading", { name: "Jednotky" })).toBeVisible();
    const firstUnitName = page.locator('input[name="units.0.name"]');
    await firstUnitName.fill("Byt v suterénu");
    const firstUnitCard = page.locator("li").filter({ has: firstUnitName });
    await firstUnitCard.getByRole("button", { name: "Suterén" }).click();

    const secondUnitName = page.locator('input[name="units.1.name"]');
    await secondUnitName.fill("Byt v přízemí");
    const secondUnitFloorNumber = page.locator('input[name="units.1.floorNumber"]');
    await secondUnitFloorNumber.fill("0");
    const secondUnitFloorLabel = page.locator('input[name="units.1.floorLabel"]');
    await secondUnitFloorLabel.fill("Přízemí");

    // Back/forward through the wizard must not lose what was just entered.
    await page.getByRole("button", { name: "Zpět" }).click();
    await expect(page.getByRole("heading", { name: "Počet jednotek" })).toBeVisible();
    await page.getByRole("button", { name: "Pokračovat" }).click();
    await expect(page.getByRole("heading", { name: "Jednotky" })).toBeVisible();
    await expect(page.locator('input[name="units.0.name"]')).toHaveValue("Byt v suterénu");
    await expect(page.locator('input[name="units.1.name"]')).toHaveValue("Byt v přízemí");

    await page.getByRole("button", { name: "Pokračovat" }).click();

    // Step 5: review and save.
    await expect(page.getByRole("heading", { name: "Kontrola a uložení" })).toBeVisible();
    await expect(page.getByText("Testovací dům")).toBeVisible();
    await expect(page.getByText("Ukázková 12, 110 00 Praha")).toBeVisible();
    await expect(page.getByText("Byt v suterénu")).toBeVisible();
    await expect(page.getByText("Byt v přízemí")).toBeVisible();
    await page.getByRole("button", { name: "Uložit nemovitost" }).click();

    // Redirect to the new property's detail page, with both units shown.
    await expect(page.getByRole("heading", { name: "Testovací dům" })).toBeVisible({
      timeout: 10_000,
    });
    await expect(page.getByText("Nemovitost byla úspěšně vytvořena.")).toBeVisible();
    await expect(page.getByText("Byt v suterénu")).toBeVisible();
    await expect(page.getByText("Byt v přízemí")).toBeVisible();

    // Edit one unit.
    await page.getByRole("link", { name: "Upravit jednotku Byt v suterénu" }).click();
    await expect(page.getByRole("heading", { name: "Upravit jednotku" })).toBeVisible();
    await page.getByLabel("Název jednotky").fill("Byt v suterénu (skladovací)");
    await page.getByRole("button", { name: "Uložit změny" }).click();
    await expect(page.getByText("Byt v suterénu (skladovací)")).toBeVisible({ timeout: 10_000 });

    // Add another unit.
    await page.getByRole("link", { name: "Přidat jednotku" }).click();
    await expect(page.getByRole("heading", { name: "Přidat jednotku" })).toBeVisible();
    await page.getByLabel("Název jednotky").fill("Garáž");
    await page.getByRole("button", { name: "Přidat jednotku" }).click();
    await expect(page.getByText("Garáž")).toBeVisible({ timeout: 10_000 });

    // Reload and verify everything persisted.
    await page.reload();
    await expect(page.getByRole("heading", { name: "Testovací dům" })).toBeVisible();
    await expect(page.getByText("Byt v suterénu (skladovací)")).toBeVisible();
    await expect(page.getByText("Byt v přízemí")).toBeVisible();
    await expect(page.getByText("Garáž")).toBeVisible();

    // Archive the added unit and confirm it disappears from the active list.
    await page.getByRole("button", { name: "Archivovat jednotku Garáž" }).click();
    await expect(page.getByRole("heading", { name: "Archivovat jednotku?" })).toBeVisible();
    await page.getByRole("button", { name: "Archivovat", exact: true }).click();
    await expect(page.getByText("Garáž")).not.toBeVisible();
    await expect(page.getByText("Byt v suterénu (skladovací)")).toBeVisible();

    expect(errors).toEqual([]);
  });

  test("the wizard blocks an incomplete submission", async ({ page }) => {
    const email = uniqueTestEmail("properties-invalid");
    await provisionUser(email, "E2E Invalid Wizard Workspace");
    await loginViaMagicLink(page, email);

    await openProperties(page);
    await page.getByRole("link", { name: "Založit první nemovitost" }).click();

    await expect(page.getByRole("heading", { name: "Základní informace" })).toBeVisible();
    await page.getByRole("button", { name: "Pokračovat" }).click();
    await expect(page.getByText("Zadejte název nemovitosti.")).toBeVisible();
    await expect(page.getByRole("heading", { name: "Adresa" })).not.toBeVisible();

    await page.getByLabel("Interní název nemovitosti").fill("Neúplný dům");
    await page.getByRole("button", { name: "Pokračovat" }).click();
    await expect(page.getByRole("heading", { name: "Adresa" })).toBeVisible();

    await page.getByRole("button", { name: "Pokračovat" }).click();
    await expect(page.getByText("Zadejte ulici.")).toBeVisible();
    await expect(page.getByRole("heading", { name: "Počet jednotek" })).not.toBeVisible();
  });

  test("the wizard is usable on a mobile viewport", async ({ page }) => {
    await page.setViewportSize({ width: 390, height: 844 });

    const email = uniqueTestEmail("properties-mobile");
    await provisionUser(email, "E2E Mobile Wizard Workspace");
    await loginViaMagicLink(page, email);

    // The properties nav item lives in the mobile header's disclosure menu
    // rather than the desktop sidebar.
    await page.getByRole("button", { name: "Otevřít navigaci" }).click();
    await page.getByRole("link", { name: "Nemovitosti" }).click();
    await expect(page.getByRole("heading", { level: 1, name: "Nemovitosti" })).toBeVisible();

    await page.getByRole("link", { name: "Založit první nemovitost" }).click();
    await expect(page.getByRole("heading", { name: "Základní informace" })).toBeVisible();
    await page.getByLabel("Interní název nemovitosti").fill("Mobilní dům");
    await page.getByRole("button", { name: "Pokračovat" }).click();

    await expect(page.getByRole("heading", { name: "Adresa" })).toBeVisible();
    await page.getByLabel("Ulice").fill("Mobilní");
    await page.getByLabel("Číslo popisné").fill("1");
    await page.getByLabel("Město").fill("Brno");
    await page.getByLabel("PSČ").fill("60200");
    await page.getByRole("button", { name: "Pokračovat" }).click();

    await expect(page.getByRole("heading", { name: "Počet jednotek" })).toBeVisible();
    await page.getByLabel("Jednotky doplním později").check();
    await page.getByRole("button", { name: "Pokračovat" }).click();

    await expect(page.getByRole("heading", { name: "Jednotky" })).toBeVisible();
    await expect(page.getByText("Zatím žádné jednotky")).toBeVisible();
    await page.getByRole("button", { name: "Pokračovat" }).click();

    await expect(page.getByRole("heading", { name: "Kontrola a uložení" })).toBeVisible();
    await page.getByRole("button", { name: "Uložit nemovitost" }).click();
    await expect(page.getByRole("heading", { name: "Mobilní dům" })).toBeVisible({
      timeout: 10_000,
    });
  });

  test("unit edit dialog: opens over the detail page, Escape cancels, saving updates the row, and a direct URL opens it too", async ({ page }) => {
    const email = uniqueTestEmail("properties-unit-dialog");
    await provisionUser(email, "E2E Unit Dialog Workspace");
    await loginViaMagicLink(page, email);

    await openProperties(page);
    await page.getByRole("link", { name: "Založit první nemovitost" }).click();
    await expect(page.getByRole("heading", { name: "Základní informace" })).toBeVisible();
    await page.getByLabel("Interní název nemovitosti").fill("Dům s dialogem");
    await page.getByRole("button", { name: "Pokračovat" }).click();

    await expect(page.getByRole("heading", { name: "Adresa" })).toBeVisible();
    await page.getByLabel("Ulice").fill("Dialogová");
    await page.getByLabel("Číslo popisné").fill("5");
    await page.getByLabel("Město").fill("Praha");
    await page.getByLabel("PSČ").fill("10000");
    await page.getByRole("button", { name: "Pokračovat" }).click();

    await expect(page.getByRole("heading", { name: "Počet jednotek" })).toBeVisible();
    await page.getByLabel("Jednotky doplním později").check();
    await page.getByRole("button", { name: "Pokračovat" }).click();
    await expect(page.getByRole("heading", { name: "Jednotky" })).toBeVisible();
    await page.getByRole("button", { name: "Pokračovat" }).click();

    await expect(page.getByRole("heading", { name: "Kontrola a uložení" })).toBeVisible();
    await page.getByRole("button", { name: "Uložit nemovitost" }).click();
    await expect(page.getByRole("heading", { name: "Dům s dialogem" })).toBeVisible({ timeout: 10_000 });

    // Add a unit through the dialog (via `?addUnit=1` under the hood).
    await page.getByRole("link", { name: "Přidat jednotku" }).click();
    await expect(page.getByRole("heading", { name: "Přidat jednotku" })).toBeVisible();
    await page.getByLabel("Název jednotky").fill("Byt A");
    await page.getByRole("button", { name: "Přidat jednotku" }).click();
    await expect(page.getByText("Byt A", { exact: true })).toBeVisible({ timeout: 10_000 });
    await expect(page.getByRole("heading", { name: "Přidat jednotku" })).not.toBeVisible();

    // "Upravit" opens the edit dialog over the still-visible detail page
    // underneath (not a full-page navigation), with `?editUnit=<id>` in the URL.
    await page.getByRole("link", { name: "Upravit jednotku Byt A" }).click();
    await expect(page.getByRole("heading", { name: "Upravit jednotku" })).toBeVisible();
    await expect(page.getByRole("heading", { name: "Dům s dialogem" })).toBeVisible();
    const editUnitUrl = new URL(page.url());
    const unitId = editUnitUrl.searchParams.get("editUnit");
    expect(unitId).toBeTruthy();

    // Escape closes it without saving.
    await page.getByLabel("Název jednotky").fill("Byt A (neuloženo)");
    await page.keyboard.press("Escape");
    await expect(page.getByRole("heading", { name: "Upravit jednotku" })).not.toBeVisible();
    await expect(page.getByText("Byt A (neuloženo)")).not.toBeVisible();
    await expect(page.getByText("Byt A", { exact: true })).toBeVisible();

    // Saving closes the dialog and updates the row.
    await page.getByRole("link", { name: "Upravit jednotku Byt A" }).click();
    await expect(page.getByRole("heading", { name: "Upravit jednotku" })).toBeVisible();
    await page.getByLabel("Název jednotky").fill("Byt A (přejmenovaný)");
    await page.getByRole("button", { name: "Uložit změny" }).click();
    await expect(page.getByRole("heading", { name: "Upravit jednotku" })).not.toBeVisible();
    await expect(page.getByText("Byt A (přejmenovaný)")).toBeVisible({ timeout: 10_000 });

    // A direct URL carrying `?editUnit=<id>` opens the dialog too, pre-filled.
    await page.goto(`${editUnitUrl.origin}${editUnitUrl.pathname}?editUnit=${unitId}`);
    await expect(page.getByRole("heading", { name: "Upravit jednotku" })).toBeVisible();
    await expect(page.getByLabel("Název jednotky")).toHaveValue("Byt A (přejmenovaný)");
  });

  test("visiting /app/properties while unauthenticated redirects to /login", async ({ page }) => {
    await page.goto("/app/properties");
    await expect(page).toHaveURL(/\/login$/);
  });
});
