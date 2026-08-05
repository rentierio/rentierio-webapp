import { vi } from "vitest";

import { API_BASE_PATH } from "@/api/config";

export const TEST_USER = { id: "11111111-1111-4111-8111-111111111111", email: "tenant@example.com" };
export const TEST_WORKSPACE = {
  id: "22222222-2222-4222-8222-222222222222",
  name: "Testovací workspace",
  role: "owner",
};

export function jsonResponse(body: unknown, status = 200): Response {
  return new Response(JSON.stringify(body), {
    status,
    headers: { "Content-Type": "application/json" },
  });
}

function requestUrl(input: RequestInfo | URL): string {
  if (typeof input === "string") {
    return input;
  }
  if (input instanceof URL) {
    return input.toString();
  }
  return input.url;
}

/**
 * Installs a `fetch` spy that dispatches by URL to the given handlers — a
 * new `Response` is built per call (never a shared, already-consumed
 * instance), since the real `fetch` never returns the same body twice
 * either. A call to a URL without a matching handler throws immediately
 * rather than hanging or silently returning `undefined`, so an
 * unanticipated request fails the test loudly instead of masking a bug.
 */
export function mockFetchRoutes(
  handlers: Record<string, () => Response>,
): ReturnType<typeof vi.spyOn> {
  return vi.spyOn(globalThis, "fetch").mockImplementation(async (input) => {
    const url = requestUrl(input);
    const handler = handlers[url];
    if (!handler) {
      throw new Error(`Unmocked fetch call to ${url}`);
    }
    return handler();
  });
}

/**
 * Like `mockFetchRoutes`, but handlers are keyed by URL *and* HTTP method —
 * needed by pages that GET and mutate (PATCH/POST) the same URL, which a
 * plain per-URL handler can't tell apart. A handler optionally receives the
 * request's `init` (so a test can assert on the request body), but most
 * handlers ignore it.
 */
export function mockFetchRoutesByMethod(
  handlers: Record<string, Partial<Record<string, (init?: RequestInit) => Response>>>,
): ReturnType<typeof vi.spyOn> {
  return vi.spyOn(globalThis, "fetch").mockImplementation(async (input, init) => {
    const url = requestUrl(input);
    const method = (init?.method ?? "GET").toUpperCase();
    const handler = handlers[url]?.[method];
    if (!handler) {
      throw new Error(`Unmocked fetch call to ${method} ${url}`);
    }
    return handler(init);
  });
}

/** The `/api/auth/refresh` handler for a visitor with no valid session. */
export function unauthenticatedRefreshHandlers(): Record<string, () => Response> {
  return {
    [`${API_BASE_PATH}/auth/refresh`]: () => jsonResponse({}, 401),
  };
}

/** Handlers that let `AuthProvider`'s mount-time refresh succeed. */
export function authenticatedSessionHandlers(): Record<string, () => Response> {
  return {
    [`${API_BASE_PATH}/auth/refresh`]: () => jsonResponse({ accessToken: "test-access-token" }),
    [`${API_BASE_PATH}/auth/me`]: () =>
      jsonResponse({ user: TEST_USER, workspace: TEST_WORKSPACE }),
  };
}
