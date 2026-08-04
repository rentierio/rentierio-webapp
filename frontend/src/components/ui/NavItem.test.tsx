import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { screen } from "@testing-library/react";

import { authenticatedSessionHandlers, mockFetchRoutes } from "@/test/authMocks";
import { renderApp } from "@/test/renderApp";

describe("NavItem", () => {
  let fetchSpy: ReturnType<typeof mockFetchRoutes>;

  beforeEach(() => {
    fetchSpy = mockFetchRoutes(authenticatedSessionHandlers());
  });

  afterEach(() => {
    fetchSpy.mockRestore();
  });

  it("marks the active route via data-status, not just a CSS class", async () => {
    renderApp("/app");

    const activeLink = await screen.findByRole("link", { name: "Přehled" });
    // TanStack Router sets this attribute for the matched route; the
    // active styling in NavItem.tsx is keyed off it (via a
    // data-[status=active]: Tailwind variant) specifically because
    // relying on `activeProps.className` concatenation order does not
    // reliably win the cascade — see NavItem.tsx's comment. This is a
    // structural regression guard; the actual rendered color/background
    // is verified in a real browser by e2e/smoke.spec.ts, since jsdom
    // does not apply Tailwind's generated stylesheet.
    expect(activeLink).toHaveAttribute("data-status", "active");
    expect(activeLink).toHaveAttribute("aria-current", "page");
    expect(activeLink.className).toContain("data-[status=active]:!text-brand-700");
  });
});
