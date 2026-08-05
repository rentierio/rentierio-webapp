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

    // `onBeforeRouteMount` fires once the router has committed to
    // rendering a location's route component — checking the DOM/location
    // only *after* awaiting navigate() can't tell "beforeLoad rejected
    // this before AppLayout ever mounted" apart from "AppLayout mounted
    // and then a component-level effect redirected away again", since
    // React can process a mount-then-unmount within that same await.
    // Subscribing to this event gives a direct, timing-independent
    // answer: if the router-level guard is doing its job, `/app` must
    // never appear here at all.
    const mountedPathnames: string[] = [];
    const unsubscribe = router.subscribe("onBeforeRouteMount", (event) => {
      mountedPathnames.push(event.toLocation.pathname);
    });

    // Navigating back to /app now — e.g. a stale in-app Link, or a user
    // clicking back — must be rejected by the route's own `beforeLoad`
    // before the router ever commits to mounting `AppLayout` for it.
    await router.navigate({ to: "/app" });
    unsubscribe();

    expect(router.state.location.pathname).toBe("/login");
    expect(mountedPathnames).not.toContain("/app");
  });
});
