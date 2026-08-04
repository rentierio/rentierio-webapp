import { afterEach, describe, expect, it, vi } from "vitest";
import { screen, waitFor } from "@testing-library/react";

import { API_BASE_PATH } from "@/api/config";
import {
  jsonResponse,
  mockFetchRoutes,
  TEST_USER,
  TEST_WORKSPACE,
  unauthenticatedRefreshHandlers,
} from "@/test/authMocks";
import { renderApp } from "@/test/renderApp";

describe("VerifyPage", () => {
  let fetchSpy: ReturnType<typeof mockFetchRoutes> | undefined;

  afterEach(() => {
    fetchSpy?.mockRestore();
    window.location.hash = "";
  });

  it("shows the generic error when there is no token in the URL fragment", async () => {
    fetchSpy = mockFetchRoutes(unauthenticatedRefreshHandlers());
    renderApp("/auth/verify");

    expect(
      await screen.findByText("Přihlašovací odkaz je neplatný nebo již vypršel."),
    ).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Zpět na přihlášení" })).toBeInTheDocument();
  });

  it("treats a malformed percent-encoded token as no token, instead of hanging on 'verifying'", async () => {
    fetchSpy = mockFetchRoutes(unauthenticatedRefreshHandlers());
    window.location.hash = "token=%zz";
    renderApp("/auth/verify");

    expect(
      await screen.findByText("Přihlašovací odkaz je neplatný nebo již vypršel."),
    ).toBeInTheDocument();
  });

  it("strips the token from the URL synchronously, before verification resolves", async () => {
    let resolveVerify: () => void = () => {};
    const pending = new Promise<void>((resolve) => {
      resolveVerify = resolve;
    });
    fetchSpy = vi.spyOn(globalThis, "fetch").mockImplementation(async (input) => {
      const url = typeof input === "string" ? input : input.toString();
      if (url === `${API_BASE_PATH}/auth/refresh`) {
        return jsonResponse({}, 401);
      }
      if (url === `${API_BASE_PATH}/auth/magic-link/verify`) {
        await pending;
        return jsonResponse({
          accessToken: "test-access-token",
          user: TEST_USER,
          workspace: TEST_WORKSPACE,
        });
      }
      throw new Error(`unexpected fetch to ${url}`);
    });

    window.location.hash = "token=still-in-flight";
    renderApp("/auth/verify");

    await waitFor(() => expect(window.location.hash).toBe(""));

    resolveVerify();
  });

  it("verifies a valid token exactly once and redirects to /app", async () => {
    let verifyCallCount = 0;
    fetchSpy = vi.spyOn(globalThis, "fetch").mockImplementation(async (input) => {
      const url = typeof input === "string" ? input : input.toString();
      if (url === `${API_BASE_PATH}/auth/refresh`) {
        return jsonResponse({}, 401);
      }
      if (url === `${API_BASE_PATH}/auth/magic-link/verify`) {
        verifyCallCount += 1;
        return jsonResponse({
          accessToken: "test-access-token",
          user: TEST_USER,
          workspace: TEST_WORKSPACE,
        });
      }
      throw new Error(`unexpected fetch to ${url}`);
    });
    window.location.hash = "token=a-valid-token";
    const { router } = renderApp("/auth/verify");

    await screen.findByRole("heading", { level: 1, name: "Přehled" });
    expect(router.state.location.pathname).toBe("/app");
    // A magic-link token is single-use server-side — guards against a
    // regression in the `hasStarted` ref that protects this from
    // StrictMode's double-invoked effects in the real app.
    expect(verifyCallCount).toBe(1);
  });

  it("shows the generic error, not the reason, when verification is rejected by the server", async () => {
    fetchSpy = mockFetchRoutes({
      ...unauthenticatedRefreshHandlers(),
      [`${API_BASE_PATH}/auth/magic-link/verify`]: () => jsonResponse({}, 401),
    });
    window.location.hash = "token=an-expired-token";
    renderApp("/auth/verify");

    expect(
      await screen.findByText("Přihlašovací odkaz je neplatný nebo již vypršel."),
    ).toBeInTheDocument();
  });
});
