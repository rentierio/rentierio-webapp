import { expect, test } from "@playwright/test";

test.describe("public site", () => {
  test("landing page loads with no uncaught errors, independent of backend timing", async ({
    page,
  }) => {
    const errors: string[] = [];
    page.on("pageerror", (error) => errors.push(String(error)));

    await page.goto("/");

    await expect(
      page.getByRole("heading", { level: 1, name: "Správa pronájmů na jednom místě" }),
    ).toBeVisible();
    expect(errors).toEqual([]);
  });

  test("desktop public navigation is visible", async ({ page }) => {
    await page.setViewportSize({ width: 1280, height: 800 });
    await page.goto("/");

    await expect(page.getByRole("navigation", { name: "Hlavní navigace" })).toBeVisible();
    await expect(page.getByRole("link", { name: "Přihlásit se" }).first()).toBeVisible();
  });

  test("mobile public navigation opens and closes", async ({ page }) => {
    await page.setViewportSize({ width: 390, height: 844 });
    await page.goto("/");

    const mobileNav = page.getByRole("navigation", { name: "Mobilní navigace" });
    await expect(mobileNav).toBeHidden();

    await page.getByRole("button", { name: "Otevřít navigaci" }).click();
    await expect(mobileNav).toBeVisible();

    await page.getByRole("button", { name: "Zavřít navigaci" }).click();
    await expect(mobileNav).toBeHidden();
  });

  test("login action opens /login", async ({ page }) => {
    await page.goto("/");
    await page.getByRole("link", { name: "Přihlásit se" }).first().click();

    await expect(page).toHaveURL(/\/login$/);
    await expect(
      page.getByRole("heading", { level: 1, name: "Přihlášení" }),
    ).toBeVisible();
  });

  test("test-access action opens /register", async ({ page }) => {
    await page.goto("/");
    await page.getByRole("link", { name: "Požádat o testovací přístup" }).first().click();

    await expect(page).toHaveURL(/\/register$/);
    await expect(
      page.getByRole("heading", { level: 1, name: "Testovací přístup" }),
    ).toBeVisible();
  });

  test("login page explains the magic-link flow", async ({ page }) => {
    await page.goto("/login");

    await expect(
      page.getByText(/Pokud je schválený, pošleme na něj jednorázový přihlašovací odkaz\./),
    ).toBeVisible();
  });

  test("registration page clearly states registration is not active yet", async ({
    page,
  }) => {
    await page.goto("/register");

    await expect(page.getByText(/nejsou aktivní/)).toBeVisible();
  });

  test("not-found handling works for an unmatched route", async ({ page }) => {
    await page.goto("/this-route-does-not-exist");

    await expect(
      page.getByRole("heading", { level: 1, name: "Stránka nenalezena" }),
    ).toBeVisible();
    await expect(page.getByRole("link", { name: "Rentierio" })).toBeVisible();
  });
});

// Everything requiring an authenticated /app render (structural layout,
// health status, active-nav CSS) lives in e2e/auth.spec.ts instead — it
// needs a real login (provisioned user + Mailpit), which this smoke suite
// deliberately avoids so it can run without PostgreSQL/Mailpit (see
// Taskfile.yml's frontend:e2e vs auth:e2e tasks).
test.describe("application shell", () => {
  test("visiting /app while unauthenticated redirects to /login", async ({ page }) => {
    await page.setViewportSize({ width: 1280, height: 800 });
    await page.goto("/app");

    await expect(page).toHaveURL(/\/login$/);
    await expect(
      page.getByRole("heading", { level: 1, name: "Přihlášení" }),
    ).toBeVisible();
  });

  test("required pages produce no uncaught browser errors", async ({ page }) => {
    const errors: string[] = [];
    page.on("pageerror", (error) => errors.push(String(error)));

    for (const path of ["/", "/login", "/register", "/app"]) {
      await page.goto(path);
    }

    expect(errors).toEqual([]);
  });
});
