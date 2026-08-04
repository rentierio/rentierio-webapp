import { describe, expect, it } from "vitest";
import { screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

import { renderApp } from "@/test/renderApp";

describe("PublicHeader navigation", () => {
  it("opens /login when the desktop login action is used", async () => {
    const user = userEvent.setup();
    renderApp("/");
    await screen.findByRole("heading", { level: 1 });

    await user.click(screen.getAllByRole("link", { name: "Přihlásit se" })[0]!);

    expect(
      await screen.findByRole("heading", { level: 1, name: "Přihlášení" }),
    ).toBeInTheDocument();
  });

  it("opens /register when the desktop test-access action is used", async () => {
    const user = userEvent.setup();
    renderApp("/");
    await screen.findByRole("heading", { level: 1 });

    await user.click(
      screen.getAllByRole("link", { name: "Požádat o testovací přístup" })[0]!,
    );

    expect(
      await screen.findByRole("heading", { level: 1, name: "Testovací přístup" }),
    ).toBeInTheDocument();
  });

  it("keeps the mobile navigation panel closed and inaccessible until opened", async () => {
    renderApp("/");
    await screen.findByRole("heading", { level: 1 });

    expect(
      screen.queryByRole("navigation", { name: "Mobilní navigace" }),
    ).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Otevřít navigaci" })).toHaveAttribute(
      "aria-expanded",
      "false",
    );
  });

  it("opens the mobile menu on click, exposes its links, and closes on navigation", async () => {
    const user = userEvent.setup();
    renderApp("/");
    await screen.findByRole("heading", { level: 1 });

    await user.click(screen.getByRole("button", { name: "Otevřít navigaci" }));

    const mobileNav = await screen.findByRole("navigation", {
      name: "Mobilní navigace",
    });
    expect(mobileNav).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Zavřít navigaci" })).toHaveAttribute(
      "aria-expanded",
      "true",
    );

    const mobileLoginLink = screen
      .getAllByRole("link", { name: "Přihlásit se" })
      .find((link) => mobileNav.contains(link));
    expect(mobileLoginLink).toBeDefined();

    await user.click(mobileLoginLink!);

    expect(
      await screen.findByRole("heading", { level: 1, name: "Přihlášení" }),
    ).toBeInTheDocument();
    // The menu closed as part of navigating away, proving the mobile panel
    // does not persist open across route changes.
    expect(
      screen.queryByRole("navigation", { name: "Mobilní navigace" }),
    ).not.toBeInTheDocument();
  });

  it("closes the mobile menu again when the toggle button is clicked twice", async () => {
    const user = userEvent.setup();
    renderApp("/");
    await screen.findByRole("heading", { level: 1 });

    const toggle = screen.getByRole("button", { name: "Otevřít navigaci" });
    await user.click(toggle);
    await screen.findByRole("navigation", { name: "Mobilní navigace" });

    await user.click(screen.getByRole("button", { name: "Zavřít navigaci" }));

    expect(
      screen.queryByRole("navigation", { name: "Mobilní navigace" }),
    ).not.toBeInTheDocument();
  });

  it("shows the in-page Funkce/Stav projektu links only on the landing page", async () => {
    renderApp("/");
    await screen.findByRole("heading", { level: 1 });

    expect(screen.getByRole("link", { name: "Funkce" })).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Stav projektu" })).toBeInTheDocument();
  });

  it("hides the in-page Funkce/Stav projektu links on pages where their targets don't exist", async () => {
    renderApp("/login");
    await screen.findByRole("heading", { level: 1, name: "Přihlášení" });

    expect(screen.queryByRole("link", { name: "Funkce" })).not.toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Stav projektu" })).not.toBeInTheDocument();
  });
});
