import { describe, expect, it } from "vitest";
import { screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

import { renderApp } from "@/test/renderApp";

describe("Not-found handling", () => {
  it("shows a clear not-found page with the public header/footer chrome for an unmatched route", async () => {
    renderApp("/this-route-does-not-exist");

    expect(
      await screen.findByRole("heading", { level: 1, name: "Stránka nenalezena" }),
    ).toBeInTheDocument();
    // Proves the router's default not-found rendering includes the public
    // chrome rather than a bare page.
    expect(screen.getByRole("link", { name: "Rentierio" })).toBeInTheDocument();
  });

  it("lets the user navigate back to the landing page from the not-found page", async () => {
    const user = userEvent.setup();
    renderApp("/this-route-does-not-exist");

    await screen.findByRole("heading", { level: 1, name: "Stránka nenalezena" });
    await user.click(screen.getByRole("link", { name: "Zpět na úvodní stránku" }));

    expect(
      await screen.findByRole("heading", {
        level: 1,
        name: "Správa pronájmů na jednom místě",
      }),
    ).toBeInTheDocument();
  });

  it("shows a plain not-found page for an unmatched path under /app, not nested inside AppLayout", async () => {
    renderApp("/app/this-route-does-not-exist");

    expect(
      await screen.findByRole("heading", { level: 1, name: "Stránka nenalezena" }),
    ).toBeInTheDocument();
    // Regression guard: this path used to fuzzy-match appRoute and render
    // the not-found page's own header/footer nested inside AppLayout's
    // sidebar. router.tsx's notFoundMode: "root" must keep the dashboard
    // shell out of this render entirely.
    expect(
      screen.queryByRole("navigation", { name: "Navigace aplikace" }),
    ).not.toBeInTheDocument();
    expect(screen.queryByRole("heading", { name: "Přehled" })).not.toBeInTheDocument();
  });
});
