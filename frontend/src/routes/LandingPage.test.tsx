import { describe, expect, it } from "vitest";
import { screen } from "@testing-library/react";

import { renderApp } from "@/test/renderApp";

describe("LandingPage", () => {
  it("renders the hero heading, honest status badges, and both CTAs", async () => {
    renderApp("/");

    expect(
      await screen.findByRole("heading", {
        level: 1,
        name: "Správa pronájmů na jednom místě",
      }),
    ).toBeInTheDocument();

    expect(screen.getByText("Soukromý testovací projekt")).toBeInTheDocument();
    expect(screen.getByText("Ve vývoji")).toBeInTheDocument();

    // Two "Přihlásit se" and two "Požádat o testovací přístup" CTAs exist
    // (desktop header + hero); asserting at least one of each is enough to
    // prove both actions are present without coupling to exact counts.
    expect(screen.getAllByRole("link", { name: "Přihlásit se" }).length).toBeGreaterThan(0);
    expect(
      screen.getAllByRole("link", { name: "Požádat o testovací přístup" }).length,
    ).toBeGreaterThan(0);
  });

  it("renders the planned-feature section without implying features are live", async () => {
    renderApp("/");

    await screen.findByRole("heading", { level: 1 });

    expect(
      screen.getByRole("heading", { level: 2, name: "Plánované funkce" }),
    ).toBeInTheDocument();
    expect(screen.getAllByText("Plánováno").length).toBeGreaterThan(0);
    expect(screen.getByText("Nemovitosti a bytové jednotky")).toBeInTheDocument();
  });

  it("renders the project status section describing the early testing stage", async () => {
    renderApp("/");

    await screen.findByRole("heading", { level: 1 });

    expect(
      screen.getByRole("heading", { level: 2, name: "Stav projektu" }),
    ).toBeInTheDocument();
    expect(screen.getByText(/dokončenou komerční službu/)).toBeInTheDocument();
  });
});
