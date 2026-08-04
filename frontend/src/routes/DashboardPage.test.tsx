import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { screen } from "@testing-library/react";

import { API_BASE_PATH } from "@/api/config";
import { authenticatedSessionHandlers, jsonResponse, mockFetchRoutes } from "@/test/authMocks";
import { renderApp } from "@/test/renderApp";

describe("DashboardPage", () => {
  let fetchSpy: ReturnType<typeof mockFetchRoutes>;

  beforeEach(() => {
    fetchSpy = mockFetchRoutes({
      ...authenticatedSessionHandlers(),
      [`${API_BASE_PATH}/health`]: () => jsonResponse({ status: "ok" }),
    });
  });

  afterEach(() => {
    fetchSpy.mockRestore();
  });

  it("renders the page heading and only neutral placeholder values, never fabricated data", async () => {
    renderApp("/app");

    expect(
      await screen.findByRole("heading", { level: 1, name: "Přehled" }),
    ).toBeInTheDocument();

    expect(screen.getAllByText("Zatím bez dat").length).toBeGreaterThan(0);
    expect(screen.getByText("Nenastaveno")).toBeInTheDocument();
    expect(screen.getByText("Zatím žádná data")).toBeInTheDocument();
  });

  it("reaches the API-available health status through the same-origin /api path", async () => {
    renderApp("/app");

    expect(await screen.findByText("API je dostupné")).toBeInTheDocument();
    expect(fetchSpy).toHaveBeenCalledWith(
      "/api/health",
      expect.objectContaining({ signal: expect.anything() }),
    );
  });

  it("renders the application layout separately from the public layout", async () => {
    renderApp("/app");
    await screen.findByRole("heading", { level: 1, name: "Přehled" });

    expect(screen.queryByRole("link", { name: "Přihlásit se" })).not.toBeInTheDocument();
    expect(
      screen.queryByRole("link", { name: "Požádat o testovací přístup" }),
    ).not.toBeInTheDocument();
  });
});
