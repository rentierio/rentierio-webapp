import { useState } from "react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

import { API_BASE_PATH } from "@/api/config";
import { AuthProvider } from "@/auth/AuthContext";
import { useAuth } from "@/auth/useAuth";
import { jsonResponse, TEST_USER, TEST_WORKSPACE } from "@/test/authMocks";

function AuthProbe() {
  const auth = useAuth();
  const [fetchStatus, setFetchStatus] = useState("");

  return (
    <div>
      <p data-testid="status">{auth.status}</p>
      <p data-testid="email">{auth.user?.email ?? ""}</p>
      <button onClick={() => void auth.logout()}>logout</button>
      <button onClick={() => void auth.completeMagicLinkLogin("a-token")}>login</button>
      <button
        onClick={() => {
          void auth.authenticatedFetch("/protected").then((response) => {
            setFetchStatus(String(response.status));
          });
        }}
      >
        fetch
      </button>
      <button
        onClick={() => {
          void Promise.all([
            auth.authenticatedFetch("/protected"),
            auth.authenticatedFetch("/protected"),
          ]).then(([first, second]) => {
            setFetchStatus(`${first.status},${second.status}`);
          });
        }}
      >
        fetch-twice
      </button>
      <p data-testid="fetch-status">{fetchStatus}</p>
    </div>
  );
}

function renderAuthProbe() {
  const queryClient = new QueryClient({
    defaultOptions: { queries: { retry: false } },
  });
  const utils = render(
    <QueryClientProvider client={queryClient}>
      <AuthProvider>
        <AuthProbe />
      </AuthProvider>
    </QueryClientProvider>,
  );
  return { ...utils, queryClient };
}

describe("AuthContext", () => {
  let fetchSpy: ReturnType<typeof vi.spyOn> | undefined;

  afterEach(() => {
    fetchSpy?.mockRestore();
  });

  it("restores an authenticated session from a valid refresh cookie on mount", async () => {
    fetchSpy = vi.spyOn(globalThis, "fetch").mockImplementation(async (input) => {
      const url = typeof input === "string" ? input : input.toString();
      if (url === `${API_BASE_PATH}/auth/refresh`) {
        return jsonResponse({ accessToken: "tok-1" });
      }
      if (url === `${API_BASE_PATH}/auth/me`) {
        return jsonResponse({ user: TEST_USER, workspace: TEST_WORKSPACE });
      }
      throw new Error(`unexpected fetch to ${url}`);
    });

    renderAuthProbe();

    await waitFor(() => expect(screen.getByTestId("status")).toHaveTextContent("authenticated"));
    expect(screen.getByTestId("email")).toHaveTextContent(TEST_USER.email);

    // The access token must never be written to persistent browser storage.
    expect(window.localStorage.length).toBe(0);
    expect(window.sessionStorage.length).toBe(0);
  });

  it("settles to unauthenticated when there is no valid refresh cookie", async () => {
    fetchSpy = vi.spyOn(globalThis, "fetch").mockImplementation(async (input) => {
      const url = typeof input === "string" ? input : input.toString();
      if (url === `${API_BASE_PATH}/auth/refresh`) {
        return jsonResponse({}, 401);
      }
      throw new Error(`unexpected fetch to ${url}`);
    });

    renderAuthProbe();

    await waitFor(() =>
      expect(screen.getByTestId("status")).toHaveTextContent("unauthenticated"),
    );
  });

  it("logout calls the backend and clears local session state even when that request fails", async () => {
    let logoutCallCount = 0;
    fetchSpy = vi.spyOn(globalThis, "fetch").mockImplementation(async (input) => {
      const url = typeof input === "string" ? input : input.toString();
      if (url === `${API_BASE_PATH}/auth/refresh`) {
        return jsonResponse({ accessToken: "tok-1" });
      }
      if (url === `${API_BASE_PATH}/auth/me`) {
        return jsonResponse({ user: TEST_USER, workspace: TEST_WORKSPACE });
      }
      if (url === `${API_BASE_PATH}/auth/logout`) {
        logoutCallCount += 1;
        throw new TypeError("network failure");
      }
      throw new Error(`unexpected fetch to ${url}`);
    });

    const user = userEvent.setup();
    renderAuthProbe();
    await waitFor(() => expect(screen.getByTestId("status")).toHaveTextContent("authenticated"));

    await user.click(screen.getByRole("button", { name: "logout" }));

    await waitFor(() =>
      expect(screen.getByTestId("status")).toHaveTextContent("unauthenticated"),
    );
    expect(logoutCallCount).toBe(1);
  });

  it("clears the query cache on logout, so a different user on the same tab never sees stale workspace data", async () => {
    fetchSpy = vi.spyOn(globalThis, "fetch").mockImplementation(async (input) => {
      const url = typeof input === "string" ? input : input.toString();
      if (url === `${API_BASE_PATH}/auth/refresh`) {
        return jsonResponse({ accessToken: "tok-1" });
      }
      if (url === `${API_BASE_PATH}/auth/me`) {
        return jsonResponse({ user: TEST_USER, workspace: TEST_WORKSPACE });
      }
      if (url === `${API_BASE_PATH}/auth/logout`) {
        return jsonResponse({});
      }
      throw new Error(`unexpected fetch to ${url}`);
    });

    const user = userEvent.setup();
    const { queryClient } = renderAuthProbe();
    await waitFor(() => expect(screen.getByTestId("status")).toHaveTextContent("authenticated"));

    // Simulate a previous workspace's data already sitting in the cache
    // (e.g. from a properties list query) — query keys carry no workspace
    // identity, so nothing but an explicit clear on session change stops
    // this from being served to whoever logs in next on this tab.
    queryClient.setQueryData(["properties"], [{ id: "prop-1", name: "Previous workspace's house" }]);
    expect(queryClient.getQueryData(["properties"])).toBeDefined();

    await user.click(screen.getByRole("button", { name: "logout" }));

    await waitFor(() =>
      expect(screen.getByTestId("status")).toHaveTextContent("unauthenticated"),
    );
    expect(queryClient.getQueryData(["properties"])).toBeUndefined();
  });

  it("does not let a slow, failed mount-time refresh clobber a session established by a concurrent magic-link login", async () => {
    let resolveRefresh: (response: Response) => void = () => {};
    const pendingRefresh = new Promise<Response>((resolve) => {
      resolveRefresh = resolve;
    });

    fetchSpy = vi.spyOn(globalThis, "fetch").mockImplementation(async (input) => {
      const url = typeof input === "string" ? input : input.toString();
      if (url === `${API_BASE_PATH}/auth/refresh`) {
        return pendingRefresh;
      }
      if (url === `${API_BASE_PATH}/auth/magic-link/verify`) {
        return jsonResponse({ accessToken: "tok-1", user: TEST_USER, workspace: TEST_WORKSPACE });
      }
      throw new Error(`unexpected fetch to ${url}`);
    });

    const user = userEvent.setup();
    renderAuthProbe();

    // Complete a magic-link login while the mount-time refresh is still
    // in flight — this session must survive the refresh resolving later.
    await user.click(screen.getByRole("button", { name: "login" }));
    await waitFor(() => expect(screen.getByTestId("status")).toHaveTextContent("authenticated"));

    resolveRefresh(jsonResponse({}, 401));
    await new Promise((resolve) => setTimeout(resolve, 0));

    expect(screen.getByTestId("status")).toHaveTextContent("authenticated");
  });

  it("dedupes concurrent refresh attempts triggered by simultaneous 401s", async () => {
    let refreshCallCount = 0;
    let protectedCallCount = 0;

    fetchSpy = vi.spyOn(globalThis, "fetch").mockImplementation(async (input) => {
      const url = typeof input === "string" ? input : input.toString();
      if (url === `${API_BASE_PATH}/auth/refresh`) {
        refreshCallCount += 1;
        // Call 1 is the mount-time attempt (no cookie yet); call 2 is the
        // single refresh the two concurrent 401s below should share.
        return refreshCallCount === 1 ? jsonResponse({}, 401) : jsonResponse({ accessToken: "tok-2" });
      }
      if (url === `${API_BASE_PATH}/auth/me`) {
        return jsonResponse({ user: TEST_USER, workspace: TEST_WORKSPACE });
      }
      if (url === "/protected") {
        protectedCallCount += 1;
        // The first two (concurrent, pre-refresh) calls 401; the retried
        // calls after refreshing succeed.
        return protectedCallCount <= 2 ? jsonResponse({}, 401) : jsonResponse({ ok: true });
      }
      throw new Error(`unexpected fetch to ${url}`);
    });

    const user = userEvent.setup();
    renderAuthProbe();
    await waitFor(() =>
      expect(screen.getByTestId("status")).toHaveTextContent("unauthenticated"),
    );

    await user.click(screen.getByRole("button", { name: "fetch-twice" }));

    await waitFor(() => expect(screen.getByTestId("fetch-status")).toHaveTextContent("200,200"));
    // Without deduping, two concurrent 401s would each trigger their own
    // refresh call, making this 3 (mount + two independent retries).
    expect(refreshCallCount).toBe(2);
  });

  it("retries a single 401 exactly once, using a freshly refreshed token", async () => {
    let protectedCallCount = 0;
    let refreshCallCount = 0;

    fetchSpy = vi.spyOn(globalThis, "fetch").mockImplementation(async (input, init) => {
      const url = typeof input === "string" ? input : input.toString();
      if (url === `${API_BASE_PATH}/auth/refresh`) {
        refreshCallCount += 1;
        // Mount-time refresh has no cookie yet; the retry-triggered refresh
        // (below) succeeds with a fresh token.
        return refreshCallCount === 1 ? jsonResponse({}, 401) : jsonResponse({ accessToken: "tok-2" });
      }
      if (url === `${API_BASE_PATH}/auth/me`) {
        return jsonResponse({ user: TEST_USER, workspace: TEST_WORKSPACE });
      }
      if (url === "/protected") {
        protectedCallCount += 1;
        const authHeader = new Headers(init?.headers).get("Authorization");
        if (protectedCallCount === 1) {
          expect(authHeader).toBeNull();
          return jsonResponse({}, 401);
        }
        expect(authHeader).toBe("Bearer tok-2");
        return jsonResponse({ ok: true });
      }
      throw new Error(`unexpected fetch to ${url}`);
    });

    const user = userEvent.setup();
    renderAuthProbe();
    await waitFor(() =>
      expect(screen.getByTestId("status")).toHaveTextContent("unauthenticated"),
    );

    await user.click(screen.getByRole("button", { name: "fetch" }));

    await waitFor(() => expect(screen.getByTestId("fetch-status")).toHaveTextContent("200"));
    expect(protectedCallCount).toBe(2);
    expect(refreshCallCount).toBe(2);
    expect(screen.getByTestId("status")).toHaveTextContent("authenticated");
  });

  it("clears the session when a 401 cannot be recovered by refreshing", async () => {
    let refreshCallCount = 0;

    fetchSpy = vi.spyOn(globalThis, "fetch").mockImplementation(async (input) => {
      const url = typeof input === "string" ? input : input.toString();
      if (url === `${API_BASE_PATH}/auth/refresh`) {
        refreshCallCount += 1;
        return refreshCallCount === 1
          ? jsonResponse({ accessToken: "tok-1" })
          : jsonResponse({}, 401);
      }
      if (url === `${API_BASE_PATH}/auth/me`) {
        return jsonResponse({ user: TEST_USER, workspace: TEST_WORKSPACE });
      }
      if (url === "/protected") {
        return jsonResponse({}, 401);
      }
      throw new Error(`unexpected fetch to ${url}`);
    });

    const user = userEvent.setup();
    renderAuthProbe();
    await waitFor(() => expect(screen.getByTestId("status")).toHaveTextContent("authenticated"));

    await user.click(screen.getByRole("button", { name: "fetch" }));

    await waitFor(() =>
      expect(screen.getByTestId("status")).toHaveTextContent("unauthenticated"),
    );
  });

  it("keeps an established session alive when a refresh fails only transiently", async () => {
    let refreshCallCount = 0;

    fetchSpy = vi.spyOn(globalThis, "fetch").mockImplementation(async (input) => {
      const url = typeof input === "string" ? input : input.toString();
      if (url === `${API_BASE_PATH}/auth/refresh`) {
        refreshCallCount += 1;
        // Call 1 is the mount-time refresh, establishing the session.
        // Every call after that (the 401 retry below, plus its own
        // internal transient retry) hits a transient 500 — never a 401.
        return refreshCallCount === 1
          ? jsonResponse({ accessToken: "tok-1" })
          : jsonResponse({}, 500);
      }
      if (url === `${API_BASE_PATH}/auth/me`) {
        return jsonResponse({ user: TEST_USER, workspace: TEST_WORKSPACE });
      }
      if (url === "/protected") {
        return jsonResponse({}, 401);
      }
      throw new Error(`unexpected fetch to ${url}`);
    });

    const user = userEvent.setup();
    renderAuthProbe();
    await waitFor(() => expect(screen.getByTestId("status")).toHaveTextContent("authenticated"));

    await user.click(screen.getByRole("button", { name: "fetch" }));

    await waitFor(() => expect(screen.getByTestId("fetch-status")).toHaveTextContent("401"));
    // Unlike the previous test's definitive 401-from-refresh, a merely
    // transient refresh failure must never be treated as "the session is
    // gone" — the caller sees this one request's 401, but the session
    // itself survives to be retried once the backend recovers.
    expect(screen.getByTestId("status")).toHaveTextContent("authenticated");
    // The mount-time refresh, plus the 401-triggered refresh's own
    // internal transient retry (2 calls) — no more than that.
    expect(refreshCallCount).toBe(3);
  });

  it("does not loop when even the refreshed token is rejected", async () => {
    let protectedCallCount = 0;

    fetchSpy = vi.spyOn(globalThis, "fetch").mockImplementation(async (input) => {
      const url = typeof input === "string" ? input : input.toString();
      if (url === `${API_BASE_PATH}/auth/refresh`) {
        return jsonResponse({ accessToken: "tok-1" });
      }
      if (url === `${API_BASE_PATH}/auth/me`) {
        return jsonResponse({ user: TEST_USER, workspace: TEST_WORKSPACE });
      }
      if (url === "/protected") {
        protectedCallCount += 1;
        return jsonResponse({}, 401);
      }
      throw new Error(`unexpected fetch to ${url}`);
    });

    const user = userEvent.setup();
    renderAuthProbe();
    await waitFor(() => expect(screen.getByTestId("status")).toHaveTextContent("authenticated"));

    await user.click(screen.getByRole("button", { name: "fetch" }));

    await waitFor(() => expect(screen.getByTestId("fetch-status")).toHaveTextContent("401"));
    // Exactly one retry: the initial attempt plus one after refreshing.
    expect(protectedCallCount).toBe(2);
  });
});
