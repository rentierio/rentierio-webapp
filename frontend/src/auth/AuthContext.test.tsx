import { useState } from "react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

import { API_BASE_PATH } from "@/api/config";
import { AuthProvider, useAuth } from "@/auth/AuthContext";
import { jsonResponse, TEST_USER, TEST_WORKSPACE } from "@/test/authMocks";

function AuthProbe() {
  const auth = useAuth();
  const [fetchStatus, setFetchStatus] = useState("");

  return (
    <div>
      <p data-testid="status">{auth.status}</p>
      <p data-testid="email">{auth.user?.email ?? ""}</p>
      <button onClick={() => void auth.logout()}>logout</button>
      <button
        onClick={() => {
          void auth.authenticatedFetch("/protected").then((response) => {
            setFetchStatus(String(response.status));
          });
        }}
      >
        fetch
      </button>
      <p data-testid="fetch-status">{fetchStatus}</p>
    </div>
  );
}

function renderAuthProbe() {
  return render(
    <AuthProvider>
      <AuthProbe />
    </AuthProvider>,
  );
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

  it("logout clears local session state even when the request itself fails", async () => {
    fetchSpy = vi.spyOn(globalThis, "fetch").mockImplementation(async (input) => {
      const url = typeof input === "string" ? input : input.toString();
      if (url === `${API_BASE_PATH}/auth/refresh`) {
        return jsonResponse({ accessToken: "tok-1" });
      }
      if (url === `${API_BASE_PATH}/auth/me`) {
        return jsonResponse({ user: TEST_USER, workspace: TEST_WORKSPACE });
      }
      if (url === `${API_BASE_PATH}/auth/logout`) {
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
