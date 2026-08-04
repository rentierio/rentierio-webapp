import { afterEach, describe, expect, it, vi } from "vitest";
import { screen, waitFor } from "@testing-library/react";

import { API_BASE_PATH } from "@/api/config";
import {
  authenticatedSessionHandlers,
  jsonResponse,
  mockFetchRoutes,
  unauthenticatedRefreshHandlers,
} from "@/test/authMocks";
import { renderApp } from "@/test/renderApp";

describe("AppLayout", () => {
  let fetchSpy: ReturnType<typeof mockFetchRoutes> | undefined;

  afterEach(() => {
    fetchSpy?.mockRestore();
  });

  it("redirects an unauthenticated visitor to /login, without ever rendering app content", async () => {
    fetchSpy = mockFetchRoutes(unauthenticatedRefreshHandlers());
    const { router } = renderApp("/app");

    await waitFor(() => expect(router.state.location.pathname).toBe("/login"));
    expect(screen.queryByRole("heading", { level: 1, name: "Přehled" })).not.toBeInTheDocument();
  });

  it("shows a neutral loading state while the mount-time session restore is in flight", async () => {
    let resolveRefresh: (response: Response) => void = () => {};
    const pending = new Promise<Response>((resolve) => {
      resolveRefresh = resolve;
    });
    fetchSpy = vi.spyOn(globalThis, "fetch").mockImplementation(async (input) => {
      const url = typeof input === "string" ? input : input.toString();
      if (url === `${API_BASE_PATH}/auth/refresh`) {
        return pending;
      }
      throw new Error(`unexpected fetch to ${url}`);
    });

    renderApp("/app");

    expect(await screen.findByText("Načítání…")).toBeInTheDocument();
    expect(screen.queryByRole("heading", { level: 1, name: "Přehled" })).not.toBeInTheDocument();

    resolveRefresh(jsonResponse({}, 401));
  });

  it("renders the protected content once a session is restored", async () => {
    fetchSpy = mockFetchRoutes({
      ...authenticatedSessionHandlers(),
      [`${API_BASE_PATH}/health`]: () => jsonResponse({ status: "ok" }),
    });
    renderApp("/app");

    expect(
      await screen.findByRole("heading", { level: 1, name: "Přehled" }),
    ).toBeInTheDocument();
  });

  it("blocks a client-side navigation to /app at the router level once already known to be unauthenticated", async () => {
    fetchSpy = mockFetchRoutes(unauthenticatedRefreshHandlers());
    const { router } = renderApp("/app");

    // The mount-time flow already settles auth.status to "unauthenticated"
    // and lands on /login (see the first test above).
    await waitFor(() => expect(router.state.location.pathname).toBe("/login"));

    // Navigating back to /app now — e.g. a stale in-app Link, or a user
    // clicking back — must be rejected by the route's own `beforeLoad`
    // before `AppLayout`'s component (and its "Načítání…" loading
    // placeholder) ever gets a chance to mount. A purely component-level
    // guard could only redirect *after* first rendering that placeholder.
    await router.navigate({ to: "/app" });

    expect(router.state.location.pathname).toBe("/login");
    expect(screen.queryByText("Načítání…")).not.toBeInTheDocument();
  });
});
