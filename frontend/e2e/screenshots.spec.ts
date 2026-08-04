import path from "node:path";

import { type Page, test } from "@playwright/test";

// docs/screenshots/pr-3/ at the repository root, not frontend/.
const SCREENSHOT_DIR = path.resolve(import.meta.dirname, "../../docs/screenshots/pr-3");

function screenshotPath(filename: string): string {
  return path.join(SCREENSHOT_DIR, filename);
}

async function waitForFontsReady(page: Page): Promise<void> {
  await page.evaluate(() => document.fonts.ready);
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

  test("application dashboard — desktop", async ({ page }) => {
    await page.setViewportSize({ width: 1440, height: 900 });
    await page.goto("/app");
    await page.getByRole("heading", { level: 1, name: "Přehled" }).waitFor();
    // Never capture the transient "checking" badge — wait for the health
    // check against the real Rust API to settle to its final state.
    await page.getByText(/^API (je dostupné|není dostupné)$/).waitFor();
    await waitForFontsReady(page);

    await page.screenshot({ path: screenshotPath("dashboard-desktop.png") });
  });

  test("login placeholder — desktop", async ({ page }) => {
    await page.setViewportSize({ width: 1440, height: 900 });
    await page.goto("/login");
    await page.getByRole("heading", { level: 1, name: "Přihlášení" }).waitFor();
    await waitForFontsReady(page);

    await page.screenshot({ path: screenshotPath("login-desktop.png") });
  });

  test("registration placeholder — desktop", async ({ page }) => {
    await page.setViewportSize({ width: 1440, height: 900 });
    await page.goto("/register");
    await page.getByRole("heading", { level: 1, name: "Testovací přístup" }).waitFor();
    await waitForFontsReady(page);

    await page.screenshot({ path: screenshotPath("registration-desktop.png") });
  });
});
