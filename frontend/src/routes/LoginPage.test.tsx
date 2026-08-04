import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

import { renderApp } from "@/test/renderApp";

describe("LoginPage", () => {
  let fetchSpy: ReturnType<typeof vi.spyOn>;

  beforeEach(() => {
    fetchSpy = vi.spyOn(globalThis, "fetch");
  });

  afterEach(() => {
    fetchSpy.mockRestore();
  });

  it("states clearly that login is not active yet, before any interaction", async () => {
    renderApp("/login");

    await screen.findByRole("heading", { level: 1, name: "Přihlášení" });
    expect(screen.getByText(/ještě není aktivní/)).toBeInTheDocument();
  });

  it("never calls the backend on submit, and shows a local not-active message", async () => {
    const user = userEvent.setup();
    renderApp("/login");

    await screen.findByRole("heading", { level: 1, name: "Přihlášení" });

    await user.type(screen.getByLabelText("E-mail"), "tenant@example.com");
    await user.click(screen.getByRole("button", { name: "Odeslat přihlašovací odkaz" }));

    expect(
      await screen.findByText(/Přihlašování bude zpřístupněno v další fázi vývoje\./),
    ).toBeInTheDocument();
    expect(fetchSpy).not.toHaveBeenCalled();
  });

  it("links back to the landing page", async () => {
    renderApp("/login");

    expect(
      await screen.findByRole("link", { name: /Zpět na úvodní stránku/ }),
    ).toBeInTheDocument();
  });
});
