import { randomUUID } from "node:crypto";

import { expect, test } from "@playwright/test";
import type { Page } from "@playwright/test";

import {
  confirmMessageStillAbsent,
  expectNoMagicLinkEmail,
  waitForMagicLinkUrl,
} from "./helpers/mailpit";
import { provisionUser } from "./helpers/provisionUser";

function uniqueEmail(prefix: string): string {
  return `${prefix}-${randomUUID()}@example.test`;
}

async function requestMagicLinkViaUi(page: Page, email: string) {
  await page.goto("/login");
  await page.getByLabel("E-mail").fill(email);
  await page.getByRole("button", { name: "Odeslat přihlašovací odkaz" }).click();
  await expect(
    page.getByRole("heading", { level: 1, name: "Zkontrolujte svůj e-mail" }),
  ).toBeVisible();
}

test.describe("magic-link authentication", () => {
  test("logs in via a real emailed link, survives a reload, then logs out", async ({ page }) => {
    const email = uniqueEmail("auth-flow");
    await provisionUser(email, "E2E Flow Workspace");

    await requestMagicLinkViaUi(page, email);
    const magicLinkUrl = await waitForMagicLinkUrl(email);

    await page.goto(magicLinkUrl);
    await expect(page.getByRole("heading", { level: 1, name: "Přehled" })).toBeVisible();
    // The email appears both in the desktop header and in the (hidden)
    // mobile navigation disclosure — assert at least one is visible rather
    // than coupling this to exactly one occurrence.
    await expect(page.getByText(email).first()).toBeVisible();

    // The URL fragment carrying the token must never survive on the page.
    expect(page.url()).not.toContain("token=");

    // A reload must restore the session from the HttpOnly refresh cookie
    // alone — the access token itself is never persisted client-side.
    await page.reload();
    await expect(page.getByRole("heading", { level: 1, name: "Přehled" })).toBeVisible();
    expect(await page.evaluate(() => window.localStorage.length)).toBe(0);
    expect(await page.evaluate(() => window.sessionStorage.length)).toBe(0);

    await page.getByRole("button", { name: "Odhlásit se" }).click();
    await expect(page).toHaveURL(/\/login$/);

    // Logout must actually revoke the session server-side, not just forget
    // it client-side: /app must redirect to /login again afterwards.
    await page.goto("/app");
    await expect(page).toHaveURL(/\/login$/);
  });

  test("a magic link can only be used once", async ({ page }) => {
    const email = uniqueEmail("auth-reuse");
    await provisionUser(email, "E2E Reuse Workspace");

    await requestMagicLinkViaUi(page, email);
    const magicLinkUrl = await waitForMagicLinkUrl(email);

    await page.goto(magicLinkUrl);
    await expect(page.getByRole("heading", { level: 1, name: "Přehled" })).toBeVisible();

    await page.getByRole("button", { name: "Odhlásit se" }).click();
    await expect(page).toHaveURL(/\/login$/);

    await page.goto(magicLinkUrl);
    await expect(
      page.getByText("Přihlašovací odkaz je neplatný nebo již vypršel."),
    ).toBeVisible();
  });

  test("a fabricated token is rejected with the same generic error", async ({ page }) => {
    await page.goto("/auth/verify#token=this-token-was-never-issued");
    await expect(
      page.getByText("Přihlašovací odkaz je neplatný nebo již vypršel."),
    ).toBeVisible();
  });

  test("requesting a link for an unapproved email gives the same response but sends nothing", async ({
    page,
  }) => {
    const unknownEmail = uniqueEmail("auth-unknown");
    const controlEmail = uniqueEmail("auth-unknown-control");
    await provisionUser(controlEmail, "E2E Unknown-Email Control Workspace");

    await requestMagicLinkViaUi(page, unknownEmail);
    await expectNoMagicLinkEmail(unknownEmail);

    // Prove the mail pipeline (SMTP -> Mailpit -> search API) was actually
    // live during the check above rather than stalled: a known-approved
    // address requested right afterwards must still be delivered normally.
    await requestMagicLinkViaUi(page, controlEmail);
    await waitForMagicLinkUrl(controlEmail);

    // Re-check the original address now that the control email's arrival
    // proves the pipeline was live throughout — closes the gap where a
    // slow-but-real delivery could have landed after the first window.
    await confirmMessageStillAbsent(unknownEmail);
  });

  test("visiting /app while unauthenticated redirects to /login", async ({ page }) => {
    await page.goto("/app");
    await expect(page).toHaveURL(/\/login$/);
  });
});

test.describe("authenticated application shell", () => {
  test("renders a layout structurally separate from the public site, with no console errors", async ({
    page,
  }) => {
    const email = uniqueEmail("auth-shell");
    await provisionUser(email, "E2E Shell Workspace");

    const errors: string[] = [];
    page.on("pageerror", (error) => errors.push(String(error)));

    await requestMagicLinkViaUi(page, email);
    const magicLinkUrl = await waitForMagicLinkUrl(email);
    await page.goto(magicLinkUrl);

    await expect(page.getByRole("heading", { level: 1, name: "Přehled" })).toBeVisible();
    await expect(page.getByRole("navigation", { name: "Navigace aplikace" })).toBeVisible();
    await expect(page.getByRole("link", { name: "Přihlásit se" })).toHaveCount(0);
    await expect(
      page.getByRole("link", { name: "Požádat o testovací přístup" }),
    ).toHaveCount(0);

    await expect(page.getByText("API je dostupné")).toBeVisible({ timeout: 10_000 });

    expect(errors).toEqual([]);
  });

  test("the active sidebar nav item actually renders brand-colored text, not just its background", async ({
    page,
  }) => {
    // Regression guard: only a real browser applies Tailwind's generated
    // stylesheet, so this specific bug (the active state's text color
    // losing the cascade to a same-specificity hover/base rule emitted
    // later in the stylesheet) could not be caught by a jsdom unit test.
    const email = uniqueEmail("auth-shell-css");
    await provisionUser(email, "E2E Shell CSS Workspace");

    await requestMagicLinkViaUi(page, email);
    const magicLinkUrl = await waitForMagicLinkUrl(email);
    await page.goto(magicLinkUrl);
    await expect(page.getByRole("heading", { level: 1, name: "Přehled" })).toBeVisible();

    const activeLink = page.getByRole("link", { name: "Přehled" });
    await expect(activeLink).toHaveCSS("color", "rgb(30, 64, 175)");
    await expect(activeLink).toHaveCSS("background-color", "rgb(239, 246, 255)");

    // Hovering the already-active item must not flip its background back
    // to the plain hover state.
    await activeLink.hover();
    await expect(activeLink).toHaveCSS("background-color", "rgb(239, 246, 255)");
  });
});
