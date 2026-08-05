import path from "node:path";

import { type Page, test } from "@playwright/test";

import { waitForMagicLinkUrl } from "./helpers/mailpit";
import { provisionUser } from "./helpers/provisionUser";
import { uniqueTestEmail } from "./helpers/testEmail";

// docs/screenshots/pr-4/ at the repository root, not frontend/.
const SCREENSHOT_DIR = path.resolve(import.meta.dirname, "../../docs/screenshots/pr-4");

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
  await page
    .getByRole("heading", { level: 1, name: "Zkontrolujte svůj e-mail" })
    .waitFor();

  const magicLinkUrl = await waitForMagicLinkUrl(email);
  await page.goto(magicLinkUrl);
  await page.getByRole("heading", { level: 1, name: "Přehled" }).waitFor();
}

test.describe("PR screenshots", () => {
  test("landing page — desktop", async ({ page }) => {
    await page.setViewportSize({ width: 1440, height: 900 });
    await page.goto("/");
    await page
      .getByRole("heading", { level: 1, name: "Správa pronájmů na jednom místě" })
      .waitFor();
    await waitForFontsReady(page);

    await page.screenshot({ path: screenshotPath("landing-desktop.png") });
  });

  test("landing page — mobile", async ({ page }) => {
    await page.setViewportSize({ width: 390, height: 844 });
    await page.goto("/");
    await page
      .getByRole("heading", { level: 1, name: "Správa pronájmů na jednom místě" })
      .waitFor();
    await waitForFontsReady(page);

    await page.screenshot({ path: screenshotPath("landing-mobile.png") });
  });

  test("login page — desktop", async ({ page }) => {
    await page.setViewportSize({ width: 1440, height: 900 });
    await page.goto("/login");
    await page.getByRole("heading", { level: 1, name: "Přihlášení" }).waitFor();
    await waitForFontsReady(page);

    await page.screenshot({ path: screenshotPath("login-active-desktop.png") });
  });

  test("check-your-email page — desktop", async ({ page }) => {
    await page.setViewportSize({ width: 1440, height: 900 });
    await page.goto("/login");
    await page.getByLabel("E-mail").fill(uniqueTestEmail("shot-check-email"));
    await page.getByRole("button", { name: "Odeslat přihlašovací odkaz" }).click();
    await page
      .getByRole("heading", { level: 1, name: "Zkontrolujte svůj e-mail" })
      .waitFor();
    await waitForFontsReady(page);

    await page.screenshot({ path: screenshotPath("check-email-desktop.png") });
  });

  test("invalid magic link — desktop", async ({ page }) => {
    await page.setViewportSize({ width: 1440, height: 900 });
    await page.goto("/auth/verify#token=this-token-was-never-issued");
    await page
      .getByText("Přihlašovací odkaz je neplatný nebo již vypršel.")
      .waitFor();
    await waitForFontsReady(page);

    await page.screenshot({ path: screenshotPath("verify-invalid-desktop.png") });
  });

  test("registration placeholder — desktop", async ({ page }) => {
    await page.setViewportSize({ width: 1440, height: 900 });
    await page.goto("/register");
    await page.getByRole("heading", { level: 1, name: "Testovací přístup" }).waitFor();
    await waitForFontsReady(page);

    await page.screenshot({ path: screenshotPath("registration-desktop.png") });
  });

  test("authenticated dashboard — desktop", async ({ page }) => {
    await page.setViewportSize({ width: 1440, height: 900 });
    const email = uniqueTestEmail("shot-dash-desktop");
    await provisionUser(email, "Screenshot Workspace");
    await loginViaMagicLink(page, email);

    // Never capture the transient "checking" badge — wait for the health
    // check against the real Rust API to settle to its final state.
    await page.getByText(/^API (je dostupné|není dostupné)$/).waitFor();
    await waitForFontsReady(page);

    await page.screenshot({ path: screenshotPath("dashboard-authenticated-desktop.png") });
  });

  test("authenticated dashboard — mobile", async ({ page }) => {
    await page.setViewportSize({ width: 390, height: 844 });
    const email = uniqueTestEmail("shot-dash-mobile");
    await provisionUser(email, "Screenshot Workspace");
    await loginViaMagicLink(page, email);

    await page.getByText(/^API (je dostupné|není dostupné)$/).waitFor();
    await waitForFontsReady(page);

    await page.screenshot({ path: screenshotPath("dashboard-authenticated-mobile.png") });
  });
});
