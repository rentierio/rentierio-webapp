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

/** `days` ago as `YYYY-MM-DD` — a contract needs to have started well in
 * the past (not the fixed 2027 literals other spec files use, which are in
 * the *future* relative to the real clock) for "this month"/"next month"
 * generation to fall inside its own occupied window, the same note
 * `payments_flow.rs`'s own `days_ago` helper documents. */
function daysAgoIso(days: number): string {
  const date = new Date();
  date.setDate(date.getDate() - days);
  const year = date.getFullYear();
  const month = String(date.getMonth() + 1).padStart(2, "0");
  const day = String(date.getDate()).padStart(2, "0");
  return `${year}-${month}-${day}`;
}

/** Creates a property with one unit, then a contract on it starting 400
 * days ago, through the real wizards — every test in this file needs a
 * contract old enough for "this month"/"next month" generation to apply. */
async function createPropertyUnitAndContract(page: Page): Promise<void> {
  await page.getByRole("navigation", { name: "Navigace aplikace" }).getByRole("link", { name: "Nemovitosti" }).click();
  await page.getByRole("link", { name: "Založit první nemovitost" }).click();
  await page.getByLabel("Interní název nemovitosti").fill("Dům Platby");
  await page.getByRole("button", { name: "Pokračovat" }).click();
  await page.getByLabel("Ulice").fill("Testovací");
  await page.getByLabel("Číslo popisné").fill("1");
  await page.getByLabel("Město").fill("Praha");
  await page.getByLabel("PSČ").fill("110 00");
  await page.getByRole("button", { name: "Pokračovat" }).click();
  await page.getByLabel("Zadat počet jednotek").check();
  await page.getByRole("spinbutton", { name: "Počet jednotek" }).fill("1");
  await page.getByRole("button", { name: "Pokračovat" }).click();
  await page.locator('input[name="units.0.name"]').fill("Byt 1");
  await page.getByRole("button", { name: "Pokračovat" }).click();
  await page.getByRole("button", { name: "Uložit nemovitost" }).click();
  await page.getByRole("heading", { name: "Dům Platby" }).waitFor({ timeout: 10_000 });

  await page.getByRole("link", { name: "Byt 1", exact: true }).click();
  await page.getByRole("link", { name: "Sjednat smlouvu" }).click();
  await page.getByLabel("Jméno").fill("Jan");
  await page.getByLabel("Příjmení").fill("Novák");
  await page.getByRole("button", { name: "Pokračovat" }).click();
  await page.getByLabel("Datum zahájení").fill(daysAgoIso(400));
  await page.getByLabel("Smlouva na dobu neurčitou").check();
  await page.getByRole("button", { name: "Pokračovat" }).click();
  await page.getByLabel("Měsíční nájemné (Kč)").fill("14500");
  await page.getByLabel("Vratná kauce (Kč)").fill("0");
  await page.getByLabel("Den splatnosti nájemného").fill("15");
  await page.getByRole("button", { name: "Pokračovat" }).click();
  await page.getByRole("button", { name: "Uložit smlouvu" }).click();
  await page.getByRole("navigation", { name: "Záložky smlouvy" }).waitFor({ timeout: 10_000 });

  // Viewing the workspace-wide "Platby" page is what generates "this
  // month"/"next month"'s monthly_obligations rows for every current
  // contract (see CLAUDE.md's "Payment schedule" section) — without this,
  // there is nothing yet for an ad-hoc payment to allocate against.
  await page.getByRole("navigation", { name: "Navigace aplikace" }).getByRole("link", { name: "Platby" }).click();
  await page.getByRole("heading", { level: 1, name: "Platby" }).waitFor();
  await page.goBack();

  await page
    .getByRole("navigation", { name: "Záložky smlouvy" })
    .getByRole("link", { name: "Předpisy a platby", exact: true })
    .click();
  await page.getByRole("heading", { level: 2, name: "Platby", exact: true }).waitFor();
}

test.describe("manual payments and reallocation", () => {
  test("records a payment, reallocates it to a different period, and shows the audit history", async ({ page }) => {
    const email = uniqueTestEmail("payments-reallocate");
    await provisionUser(email, "Payments Reallocate Workspace");
    await loginViaMagicLink(page, email);
    await createPropertyUnitAndContract(page);

    await page.getByRole("button", { name: "Zapsat platbu" }).click();
    await page.getByLabel("Částka").fill("14500");
    await page.getByRole("button", { name: "Uložit platbu" }).click();
    await page.getByText(/Alokace:/u).waitFor({ timeout: 10_000 });

    const row = page.getByRole("row").filter({ hasText: "Přijetí" });
    await expect(row.getByText(/Alokace: 1\. \d+\. \d{4}: 14 500,00 Kč/u)).toBeVisible();

    await page.getByRole("button", { name: /Přealokovat platbu/u }).click();
    const dialog = page.getByRole("dialog", { name: "Přealokovat platbu" });
    await dialog.waitFor();

    const periodLabels = (await dialog.locator("label").allTextContents()).filter((label) =>
      label.startsWith("Období od"),
    );
    expect(periodLabels.length).toBeGreaterThanOrEqual(2);
    const [currentPeriodLabel, otherPeriodLabel] = periodLabels;

    // The currently-allocated period already has a pre-filled amount —
    // clear it and move the full amount to the other candidate period.
    await expect(dialog.getByLabel(currentPeriodLabel!)).toHaveValue("14500,00");
    await dialog.getByLabel(currentPeriodLabel!).fill("");
    await dialog.getByLabel(otherPeriodLabel!).fill("14500,00");
    await expect(dialog.getByText("Nealokováno zůstane: 0,00 Kč.")).toBeVisible();
    await dialog.getByLabel("Důvod přealokace (povinný)").fill("Nájemce potvrdil, že šlo o jiný měsíc");
    await dialog.getByRole("button", { name: "Uložit přealokaci" }).click();
    await expect(dialog).not.toBeVisible();

    await expect(row.getByText(`Alokace: ${otherPeriodLabel!.replace("Období od ", "")}: 14 500,00 Kč`)).toBeVisible({
      timeout: 10_000,
    });
    await expect(row.getByText(`Alokace: ${currentPeriodLabel!.replace("Období od ", "")}`)).not.toBeVisible();

    await page.getByRole("button", { name: /Historie přealokací platby ze dne/u }).click();
    await expect(page.getByText(/Nájemce potvrdil, že šlo o jiný měsíc/u)).toBeVisible();
    await expect(
      page.getByText(
        `${currentPeriodLabel!.replace("Období od ", "")}: 14 500,00 Kč → ${otherPeriodLabel!.replace("Období od ", "")}: 14 500,00 Kč`,
      ),
    ).toBeVisible();
  });

  test("rejects a no-op reallocation with an inline error", async ({ page }) => {
    const email = uniqueTestEmail("payments-reallocate-noop");
    await provisionUser(email, "Payments Reallocate Noop Workspace");
    await loginViaMagicLink(page, email);
    await createPropertyUnitAndContract(page);

    await page.getByRole("button", { name: "Zapsat platbu" }).click();
    await page.getByLabel("Částka").fill("14500");
    await page.getByRole("button", { name: "Uložit platbu" }).click();
    await page.getByText(/Alokace:/u).waitFor({ timeout: 10_000 });

    await page.getByRole("button", { name: /Přealokovat platbu/u }).click();
    const dialog = page.getByRole("dialog", { name: "Přealokovat platbu" });
    await dialog.waitFor();
    await dialog.getByLabel("Důvod přealokace (povinný)").fill("Zkouška beze změny");
    await dialog.getByRole("button", { name: "Uložit přealokaci" }).click();

    await expect(dialog.getByText("Zvolené rozdělení je stejné jako současné.")).toBeVisible({ timeout: 10_000 });
  });

  test("the account summary reflects a recorded payment", async ({ page }) => {
    const email = uniqueTestEmail("payments-account-summary");
    await provisionUser(email, "Payments Account Summary Workspace");
    await loginViaMagicLink(page, email);
    await createPropertyUnitAndContract(page);

    await page.getByRole("heading", { level: 2, name: "Stav účtu" }).waitFor();
    // "Očekáváno"/"Po splatnosti" depend on whether the real clock has
    // already passed the 15th (the contract's own payment due day) —
    // deliberately not asserted here, since that would make this test's
    // outcome depend on which day of the month it happens to run. "Přijato"
    // (total money received, regardless of due date) has no such
    // dependency, so it is what this test exercises.
    const paidTile = page.getByRole("group", { name: "Přijato", exact: true });
    await expect(paidTile.getByText("0,00 Kč")).toBeVisible({ timeout: 10_000 });

    await page.getByRole("button", { name: "Zapsat platbu" }).click();
    await page.getByLabel("Částka").fill("14500");
    await page.getByRole("button", { name: "Uložit platbu" }).click();
    await page.getByText(/Alokace:/u).waitFor({ timeout: 10_000 });

    await expect(paidTile.getByText("14 500,00 Kč")).toBeVisible({ timeout: 10_000 });
  });
});
