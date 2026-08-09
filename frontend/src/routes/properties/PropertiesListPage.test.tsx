import { afterEach, describe, expect, it, vi } from "vitest";
import { screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

import { API_BASE_PATH } from "@/api/config";
import {
  authenticatedSessionHandlers,
  jsonResponse,
  mockFetchRoutes,
} from "@/test/authMocks";
import { renderApp } from "@/test/renderApp";

describe("PropertiesListPage", () => {
  let fetchSpy: ReturnType<typeof mockFetchRoutes> | undefined;

  afterEach(() => {
    fetchSpy?.mockRestore();
  });

  it("shows a loading state before the properties response resolves", async () => {
    const authHandlers = authenticatedSessionHandlers();
    let resolveProperties: (response: Response) => void = () => {};
    const pending = new Promise<Response>((resolve) => {
      resolveProperties = resolve;
    });
    fetchSpy = vi.spyOn(globalThis, "fetch").mockImplementation(async (input) => {
      const url = typeof input === "string" ? input : input.toString();
      if (url === `${API_BASE_PATH}/properties`) {
        return pending;
      }
      const handler = authHandlers[url];
      if (handler) {
        return handler();
      }
      throw new Error(`unexpected fetch to ${url}`);
    });

    renderApp("/app/properties");

    expect(await screen.findByText("Načítáme nemovitosti…")).toBeInTheDocument();
    resolveProperties(jsonResponse({ properties: [] }));
  });

  it("shows an empty state with a primary action when there are no properties", async () => {
    fetchSpy = mockFetchRoutes({
      ...authenticatedSessionHandlers(),
      [`${API_BASE_PATH}/properties`]: () => jsonResponse({ properties: [] }),
    });

    renderApp("/app/properties");

    expect(await screen.findByText("Zatím žádné nemovitosti")).toBeInTheDocument();
    expect(
      screen.getByRole("link", { name: "Založit první nemovitost" }),
    ).toHaveAttribute("href", "/app/properties/new");
  });

  it("shows a Czech error message and a retry action when the request fails", async () => {
    let callCount = 0;
    fetchSpy = mockFetchRoutes({
      ...authenticatedSessionHandlers(),
      [`${API_BASE_PATH}/properties`]: () => {
        callCount += 1;
        return jsonResponse(
          { error: { code: "service_unavailable", message: "down" } },
          503,
        );
      },
    });
    const user = userEvent.setup();

    renderApp("/app/properties");

    expect(await screen.findByText("Nemovitosti se nepodařilo načíst.")).toBeInTheDocument();
    const callsAfterFirstLoad = callCount;

    await user.click(screen.getByRole("button", { name: "Zkusit znovu" }));

    await waitFor(() => expect(callCount).toBeGreaterThan(callsAfterFirstLoad));
  });

  it("renders each property's name, address, and unit count in a table, linked to its detail page", async () => {
    fetchSpy = mockFetchRoutes({
      ...authenticatedSessionHandlers(),
      [`${API_BASE_PATH}/properties`]: () =>
        jsonResponse({
          properties: [
            {
              id: "33333333-3333-4333-8333-333333333333",
              name: "Dům Křižíkova",
              formattedAddress: "Křižíkova 18, 18600 Praha",
              activeUnitCount: 3,
              status: "active",
            },
          ],
        }),
    });

    renderApp("/app/properties");

    expect(await screen.findByText("Dům Křižíkova")).toBeInTheDocument();
    expect(screen.getByText("Křižíkova 18, 18600 Praha")).toBeInTheDocument();
    expect(screen.getByText("3 jednotky")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: /Dům Křižíkova/ })).toHaveAttribute(
      "href",
      "/app/properties/33333333-3333-4333-8333-333333333333",
    );
    expect(screen.getByText("1 nemovitost · 3 jednotky")).toBeInTheDocument();
  });

  it("shows an Archivováno badge only for an archived property, and a no-units message for one with none", async () => {
    fetchSpy = mockFetchRoutes({
      ...authenticatedSessionHandlers(),
      [`${API_BASE_PATH}/properties`]: () =>
        jsonResponse({
          properties: [
            {
              id: "44444444-4444-4444-8444-444444444444",
              name: "Vila Podolí",
              formattedAddress: "Podolská 1, 14700 Praha",
              activeUnitCount: 0,
              status: "active",
            },
            {
              id: "55555555-5555-4555-8555-555555555555",
              name: "Sklad Malešice",
              formattedAddress: "Malešická 2, 10800 Praha",
              activeUnitCount: 1,
              status: "archived",
            },
          ],
        }),
    });

    renderApp("/app/properties");

    expect(await screen.findByText("Vila Podolí")).toBeInTheDocument();
    expect(screen.getByText("Zatím bez jednotek")).toBeInTheDocument();
    expect(screen.getByText("Sklad Malešice")).toBeInTheDocument();
    expect(screen.getByText("Archivováno")).toBeInTheDocument();
    // The badge belongs only to the archived property's row, not the active one.
    const activeRow = screen.getByRole("link", { name: /Vila Podolí/ });
    expect(activeRow.textContent).not.toContain("Archivováno");
  });
});
