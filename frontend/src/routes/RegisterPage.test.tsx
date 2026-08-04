import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

import { mockFetchRoutes, unauthenticatedRefreshHandlers } from "@/test/authMocks";
import { renderApp } from "@/test/renderApp";

describe("RegisterPage", () => {
  let fetchSpy: ReturnType<typeof mockFetchRoutes>;

  beforeEach(() => {
    // AuthProvider always attempts a session refresh on mount, independent
    // of this page's own behavior — only that call is expected here.
    fetchSpy = mockFetchRoutes(unauthenticatedRefreshHandlers());
  });

  afterEach(() => {
    fetchSpy.mockRestore();
  });

  it("explains that registration is private testing only, before any interaction", async () => {
    renderApp("/register");

    await screen.findByRole("heading", { level: 1, name: "Testovací přístup" });
    expect(screen.getByText(/soukromém testování/)).toBeInTheDocument();
  });

  it("never calls the backend on submit, and shows a local not-active message", async () => {
    const user = userEvent.setup();
    renderApp("/register");

    await screen.findByRole("heading", { level: 1, name: "Testovací přístup" });
    // AuthProvider's mount-time refresh attempt is the only call so far —
    // the assertion below covers only calls the submit itself triggers.
    const callsBeforeSubmit = fetchSpy.mock.calls.length;

    await user.type(screen.getByLabelText("E-mail"), "tenant@example.com");
    await user.type(
      screen.getByLabelText("Zamýšlené využití"),
      "Správa vlastních bytů",
    );
    await user.click(screen.getByRole("button", { name: "Odeslat žádost" }));

    expect(
      await screen.findByText(
        "Registrace a žádosti o testovací přístup budou zpřístupněny v další fázi vývoje. Nic nebylo odesláno ani uloženo.",
      ),
    ).toBeInTheDocument();
    expect(fetchSpy.mock.calls.length).toBe(callsBeforeSubmit);
  });

  it("links to both the landing page and the login placeholder", async () => {
    renderApp("/register");

    expect(
      await screen.findByRole("link", { name: /Zpět na úvodní stránku/ }),
    ).toBeInTheDocument();
    // Both the desktop header and the page's own "already have access" line
    // render a "Přihlásit se" link — assert at least one exists rather than
    // coupling the test to exactly which one.
    expect(screen.getAllByRole("link", { name: "Přihlásit se" }).length).toBeGreaterThan(
      0,
    );
  });
});
