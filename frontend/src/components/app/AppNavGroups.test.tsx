import { afterEach, describe, expect, it } from "vitest";
import { screen, within } from "@testing-library/react";

import { authenticatedSessionHandlers, mockFetchRoutes } from "@/test/authMocks";
import { renderApp } from "@/test/renderApp";

// `AppNavGroups` is mounted twice at once — the always-present desktop
// sidebar and the mobile header's (hidden, but still in the DOM)
// disclosure panel — so plain `getByText` queries below are scoped to the
// desktop nav landmark specifically. Unlike `getByRole`, `getByText` does
// not respect the mobile nav's `hidden` attribute on its own.
function desktopNav() {
  return within(screen.getByRole("navigation", { name: "Navigace aplikace" }));
}

describe("AppNavGroups", () => {
  let fetchSpy: ReturnType<typeof mockFetchRoutes> | undefined;

  afterEach(() => {
    fetchSpy?.mockRestore();
  });

  it("renders the primary action pointing at the new-contract route", async () => {
    fetchSpy = mockFetchRoutes(authenticatedSessionHandlers());
    renderApp("/app");

    const primaryAction = await screen.findByRole("link", { name: "+ Nový nájem" });
    expect(primaryAction).toHaveAttribute("href", "/app/contracts/new");
  });

  it("renders group labels above their items, with 'Přehled' left ungrouped", async () => {
    fetchSpy = mockFetchRoutes(authenticatedSessionHandlers());
    renderApp("/app");

    await screen.findByRole("link", { name: "Přehled" });
    const nav = desktopNav();
    expect(nav.getByText("Majetek")).toBeInTheDocument();
    expect(nav.getByText("Nájmy")).toBeInTheDocument();
    expect(nav.getByText("Peníze")).toBeInTheDocument();
    expect(nav.getByText("Nastavení")).toBeInTheDocument();
    expect(nav.getByRole("link", { name: "Smlouvy" })).toBeInTheDocument();
    expect(nav.getByRole("link", { name: "Nemovitosti a jednotky" })).toBeInTheDocument();
  });

  it("shows planned items as non-interactive with a 'Brzy' suffix", async () => {
    fetchSpy = mockFetchRoutes(authenticatedSessionHandlers());
    renderApp("/app");

    await screen.findByRole("link", { name: "Přehled" });
    const planned = desktopNav().getByText("Měřidla a odečty");
    expect(planned.parentElement).toHaveTextContent("Brzy");
    expect(desktopNav().queryByRole("link", { name: /Měřidla a odečty/ })).not.toBeInTheDocument();
  });
});
