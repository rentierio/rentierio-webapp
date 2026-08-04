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

  test("login page clearly states login is not active yet", async ({ page }) => {
    await page.goto("/login");

    await expect(page.getByText(/ještě není aktivní/)).toBeVisible();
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

test.describe("application shell", () => {
  test("/app loads with a layout structurally separate from the public site", async ({
    page,
  }) => {
    await page.setViewportSize({ width: 1280, height: 800 });
    await page.goto("/app");

    await expect(page.getByRole("heading", { level: 1, name: "Přehled" })).toBeVisible();
    await expect(page.getByRole("navigation", { name: "Navigace aplikace" })).toBeVisible();
    // The public header's login/registration CTAs must not exist on /app —
    // proof the two layouts are genuinely separate components, not one
    // conditionally-rendered layout.
    await expect(page.getByRole("link", { name: "Přihlásit se" })).toHaveCount(0);
    await expect(
      page.getByRole("link", { name: "Požádat o testovací přístup" }),
    ).toHaveCount(0);
  });

  test("API health reaches a stable displayed state using the real Rust API", async ({
    page,
  }) => {
    await page.goto("/app");

    await expect(page.getByText("API je dostupné")).toBeVisible({ timeout: 10_000 });
  });

  test("the active sidebar nav item actually renders brand-colored text, not just its background", async ({
    page,
  }) => {
    // Regression guard: only a real browser applies Tailwind's generated
    // stylesheet, so this specific bug (the active state's text color
    // losing the cascade to a same-specificity hover/base rule emitted
    // later in the stylesheet) could not be caught by a jsdom unit test.
    await page.setViewportSize({ width: 1280, height: 800 });
    await page.goto("/app");

    const activeLink = page.getByRole("link", { name: "Přehled" });
    await expect(activeLink).toHaveCSS("color", "rgb(30, 64, 175)");
    await expect(activeLink).toHaveCSS("background-color", "rgb(239, 246, 255)");

    // Hovering the already-active item must not flip its background back
    // to the plain hover state.
    await activeLink.hover();
    await expect(activeLink).toHaveCSS("background-color", "rgb(239, 246, 255)");
  });

  test("required pages produce no uncaught browser errors", async ({ page }) => {
    const errors: string[] = [];
    page.on("pageerror", (error) => errors.push(String(error)));

    for (const path of ["/", "/login", "/register", "/app"]) {
      await page.goto(path);
    }
    // Give /app's health check time to settle before asserting.
    await page.getByText(/^API (je dostupné|není dostupné)$/).waitFor();

    expect(errors).toEqual([]);
  });
});
