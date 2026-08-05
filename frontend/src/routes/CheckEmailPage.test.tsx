import { afterEach, describe, expect, it } from "vitest";
import { screen } from "@testing-library/react";

import { mockFetchRoutes, unauthenticatedRefreshHandlers } from "@/test/authMocks";
import { renderApp } from "@/test/renderApp";

describe("CheckEmailPage", () => {
  let fetchSpy: ReturnType<typeof mockFetchRoutes>;

  afterEach(() => {
    fetchSpy.mockRestore();
  });

  it("shows a generic message that reveals nothing about whether the email was recognized", async () => {
    fetchSpy = mockFetchRoutes(unauthenticatedRefreshHandlers());
    renderApp("/login/check-email");

    await screen.findByRole("heading", { level: 1, name: "Zkontrolujte svůj e-mail" });
    expect(
      screen.getByText(/Pokud je zadaná e-mailová adresa schválená/),
    ).toBeInTheDocument();
    expect(
      screen.getByRole("link", { name: /Zpět na přihlášení/ }),
    ).toBeInTheDocument();
  });
});
