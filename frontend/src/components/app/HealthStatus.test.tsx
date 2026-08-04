import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { onlineManager, QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { render, screen } from "@testing-library/react";

import { HealthStatus } from "@/components/app/HealthStatus";

function renderHealthStatus() {
  const queryClient = new QueryClient({
    defaultOptions: { queries: { retry: false } },
  });
  return render(
    <QueryClientProvider client={queryClient}>
      <HealthStatus />
    </QueryClientProvider>,
  );
}

describe("HealthStatus", () => {
  let fetchSpy: ReturnType<typeof vi.spyOn>;

  beforeEach(() => {
    fetchSpy = vi.spyOn(globalThis, "fetch");
  });

  afterEach(() => {
    fetchSpy.mockRestore();
  });

  it("shows a checking state before the request resolves", () => {
    fetchSpy.mockReturnValue(new Promise(() => {}));

    renderHealthStatus();

    expect(screen.getByText("Kontroluje se…")).toBeInTheDocument();
  });

  it("shows the API-available state once the health check succeeds", async () => {
    fetchSpy.mockResolvedValue(
      new Response(JSON.stringify({ status: "ok" }), { status: 200 }),
    );

    renderHealthStatus();

    expect(await screen.findByText("API je dostupné")).toBeInTheDocument();
  });

  it("shows the API-unavailable state on failure, without leaking error details", async () => {
    fetchSpy.mockRejectedValue(new TypeError("Failed to fetch"));

    renderHealthStatus();

    expect(await screen.findByText("API není dostupné")).toBeInTheDocument();
    expect(screen.queryByText(/Failed to fetch/)).not.toBeInTheDocument();
    expect(screen.queryByText(/TypeError/)).not.toBeInTheDocument();
  });

  it("shows the API-unavailable state for a non-OK HTTP response", async () => {
    fetchSpy.mockResolvedValue(new Response("", { status: 503 }));

    renderHealthStatus();

    expect(await screen.findByText("API není dostupné")).toBeInTheDocument();
  });

  it("still reaches a final state when the browser reports itself offline", async () => {
    // Regression guard: TanStack Query's default networkMode ("online")
    // pauses the query entirely while offline, which would leave this
    // badge stuck on "Kontroluje se…" forever. useHealthQuery sets
    // networkMode: "always" specifically to avoid that.
    onlineManager.setOnline(false);
    fetchSpy.mockResolvedValue(
      new Response(JSON.stringify({ status: "ok" }), { status: 200 }),
    );

    try {
      renderHealthStatus();
      expect(await screen.findByText("API je dostupné")).toBeInTheDocument();
    } finally {
      onlineManager.setOnline(true);
    }
  });
});
