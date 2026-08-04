import { afterEach, describe, expect, it, vi } from "vitest";

import { fetchCurrentUser, refreshSession } from "@/api/auth";
import { jsonResponse, TEST_USER, TEST_WORKSPACE } from "@/test/authMocks";

describe("refreshSession", () => {
  let fetchSpy: ReturnType<typeof vi.spyOn> | undefined;

  afterEach(() => {
    fetchSpy?.mockRestore();
  });

  it("returns ok with the access token on success", async () => {
    fetchSpy = vi
      .spyOn(globalThis, "fetch")
      .mockResolvedValue(jsonResponse({ accessToken: "tok-1" }));

    await expect(refreshSession()).resolves.toEqual({ ok: true, accessToken: "tok-1" });
  });

  it("returns a definitive 'unauthenticated' reason on a 401", async () => {
    fetchSpy = vi.spyOn(globalThis, "fetch").mockResolvedValue(jsonResponse({}, 401));

    await expect(refreshSession()).resolves.toEqual({ ok: false, reason: "unauthenticated" });
  });

  it("returns a 'transient' reason on a 5xx response", async () => {
    fetchSpy = vi.spyOn(globalThis, "fetch").mockResolvedValue(jsonResponse({}, 500));

    await expect(refreshSession()).resolves.toEqual({ ok: false, reason: "transient" });
  });

  it("returns a 'transient' reason on a network-level failure", async () => {
    fetchSpy = vi.spyOn(globalThis, "fetch").mockRejectedValue(new TypeError("network failure"));

    await expect(refreshSession()).resolves.toEqual({ ok: false, reason: "transient" });
  });

  it("never lets a response body clobber the ok discriminant", async () => {
    // A malicious or malformed backend response body containing a key
    // named `ok` must never be able to flip a successful outcome into one
    // that looks like a failure.
    fetchSpy = vi
      .spyOn(globalThis, "fetch")
      .mockResolvedValue(jsonResponse({ accessToken: "tok-1", ok: false }));

    await expect(refreshSession()).resolves.toEqual({ ok: true, accessToken: "tok-1" });
  });
});

describe("fetchCurrentUser", () => {
  let fetchSpy: ReturnType<typeof vi.spyOn> | undefined;

  afterEach(() => {
    fetchSpy?.mockRestore();
  });

  it("returns ok with the user and workspace on success", async () => {
    fetchSpy = vi
      .spyOn(globalThis, "fetch")
      .mockResolvedValue(jsonResponse({ user: TEST_USER, workspace: TEST_WORKSPACE }));

    await expect(fetchCurrentUser("tok-1")).resolves.toEqual({
      ok: true,
      user: TEST_USER,
      workspace: TEST_WORKSPACE,
    });
  });

  it("returns a definitive 'unauthenticated' reason on a 401", async () => {
    fetchSpy = vi.spyOn(globalThis, "fetch").mockResolvedValue(jsonResponse({}, 401));

    await expect(fetchCurrentUser("tok-1")).resolves.toEqual({
      ok: false,
      reason: "unauthenticated",
    });
  });

  it("returns a 'transient' reason on a 5xx response", async () => {
    fetchSpy = vi.spyOn(globalThis, "fetch").mockResolvedValue(jsonResponse({}, 503));

    await expect(fetchCurrentUser("tok-1")).resolves.toEqual({
      ok: false,
      reason: "transient",
    });
  });

  it("returns a 'transient' reason on a network-level failure", async () => {
    fetchSpy = vi.spyOn(globalThis, "fetch").mockRejectedValue(new TypeError("network failure"));

    await expect(fetchCurrentUser("tok-1")).resolves.toEqual({
      ok: false,
      reason: "transient",
    });
  });

  it("never lets a response body clobber the ok discriminant", async () => {
    fetchSpy = vi.spyOn(globalThis, "fetch").mockResolvedValue(
      jsonResponse({ user: TEST_USER, workspace: TEST_WORKSPACE, ok: false }),
    );

    await expect(fetchCurrentUser("tok-1")).resolves.toEqual({
      ok: true,
      user: TEST_USER,
      workspace: TEST_WORKSPACE,
    });
  });
});
