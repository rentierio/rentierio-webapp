import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

import { API_BASE_PATH } from "@/api/config";
import { jsonResponse, mockFetchRoutes, unauthenticatedRefreshHandlers } from "@/test/authMocks";
import { renderApp } from "@/test/renderApp";

describe("LoginPage", () => {
  let fetchSpy: ReturnType<typeof mockFetchRoutes>;

  beforeEach(() => {
    fetchSpy = mockFetchRoutes({
      ...unauthenticatedRefreshHandlers(),
      [`${API_BASE_PATH}/auth/magic-link/request`]: () => jsonResponse({}, 202),
    });
  });

  afterEach(() => {
    fetchSpy.mockRestore();
  });

  it("rejects an obviously invalid email locally, without calling the backend", async () => {
    const user = userEvent.setup();
    renderApp("/login");

    await screen.findByRole("heading", { level: 1, name: "Přihlášení" });
    const callsBeforeSubmit = fetchSpy.mock.calls.length;

    await user.type(screen.getByLabelText("E-mail"), "not-an-email");
    await user.click(screen.getByRole("button", { name: "Odeslat přihlašovací odkaz" }));

    expect(
      await screen.findByText("Zadejte prosím platnou e-mailovou adresu."),
    ).toBeInTheDocument();
    expect(fetchSpy.mock.calls.length).toBe(callsBeforeSubmit);
  });

  it("submits a valid email and redirects to the generic check-email page", async () => {
    const user = userEvent.setup();
    const { router } = renderApp("/login");

    await screen.findByRole("heading", { level: 1, name: "Přihlášení" });

    await user.type(screen.getByLabelText("E-mail"), "tenant@example.com");
    await user.click(screen.getByRole("button", { name: "Odeslat přihlašovací odkaz" }));

    await screen.findByRole("heading", { level: 1, name: "Zkontrolujte svůj e-mail" });
    expect(router.state.location.pathname).toBe("/login/check-email");
    expect(fetchSpy).toHaveBeenCalledWith(
      `${API_BASE_PATH}/auth/magic-link/request`,
      expect.objectContaining({
        method: "POST",
        body: JSON.stringify({ email: "tenant@example.com" }),
      }),
    );
  });

  it("redirects to the generic check-email page even when the request fails at the network level", async () => {
    fetchSpy.mockRestore();
    fetchSpy = vi.spyOn(globalThis, "fetch").mockImplementation(async (input) => {
      const url = typeof input === "string" ? input : input.toString();
      if (url === `${API_BASE_PATH}/auth/magic-link/request`) {
        throw new TypeError("network error");
      }
      return jsonResponse({}, 401);
    });
    const user = userEvent.setup();
    renderApp("/login");

    await screen.findByRole("heading", { level: 1, name: "Přihlášení" });

    await user.type(screen.getByLabelText("E-mail"), "tenant@example.com");
    await user.click(screen.getByRole("button", { name: "Odeslat přihlašovací odkaz" }));

    await waitFor(() =>
      expect(screen.getByRole("heading", { level: 1, name: "Zkontrolujte svůj e-mail" })),
    );
  });

  it("links back to the landing page", async () => {
    renderApp("/login");

    expect(
      await screen.findByRole("link", { name: /Zpět na úvodní stránku/ }),
    ).toBeInTheDocument();
  });
});
