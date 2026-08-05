import { API_BASE_PATH } from "@/api/config";

export interface CurrentUser {
  id: string;
  email: string;
}

export interface CurrentWorkspace {
  id: string;
  name: string;
  role: string;
}

export interface VerifyMagicLinkResult {
  accessToken: string;
  user: CurrentUser;
  workspace: CurrentWorkspace;
}

export interface RefreshResult {
  accessToken: string;
}

export interface CurrentUserResult {
  user: CurrentUser;
  workspace: CurrentWorkspace;
}

// "unauthenticated" is a definitive answer (the refresh token/access token
// is genuinely invalid, expired, or revoked) — callers should treat the
// session as gone. "transient" means the request itself failed (network
// error, a 5xx, a timeout) without telling us anything about whether the
// session is actually still valid, so callers must not treat it the same
// as "unauthenticated".
export type RefreshOutcome =
  | { ok: true; accessToken: string }
  | { ok: false; reason: "unauthenticated" | "transient" };

export type CurrentUserOutcome =
  | ({ ok: true } & CurrentUserResult)
  | { ok: false; reason: "unauthenticated" | "transient" };

// The backend always returns the same generic 202 response for this
// request regardless of whether the email is known, active, or in
// cooldown — this function deliberately never inspects or surfaces
// anything that would let a caller distinguish those cases (no account
// enumeration). A network-level failure is swallowed the same way: the
// caller always proceeds to the "check your email" state.
export async function requestMagicLink(email: string): Promise<void> {
  try {
    await fetch(`${API_BASE_PATH}/auth/magic-link/request`, {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ email }),
    });
  } catch {
    // Intentionally ignored — see the function doc comment above.
  }
}

// Never logs `token` and never persists it beyond this single request.
export async function verifyMagicLinkToken(token: string): Promise<VerifyMagicLinkResult> {
  const response = await fetch(`${API_BASE_PATH}/auth/magic-link/verify`, {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify({ token }),
  });

  if (!response.ok) {
    throw new Error("magic link verification failed");
  }

  return (await response.json()) as VerifyMagicLinkResult;
}

// The refresh token itself is an HttpOnly cookie the browser attaches
// automatically for this same-origin request — it is never readable from
// JavaScript and never passed as a parameter here.
export async function refreshSession(): Promise<RefreshOutcome> {
  try {
    const response = await fetch(`${API_BASE_PATH}/auth/refresh`, { method: "POST" });
    if (response.status === 401) {
      return { ok: false, reason: "unauthenticated" };
    }
    if (!response.ok) {
      return { ok: false, reason: "transient" };
    }
    // `ok: true` last: if the response body ever contained a key named
    // `ok`, spreading it first would let that value silently overwrite
    // this outcome's discriminant.
    return { ...((await response.json()) as RefreshResult), ok: true };
  } catch {
    return { ok: false, reason: "transient" };
  }
}

export async function fetchCurrentUser(accessToken: string): Promise<CurrentUserOutcome> {
  try {
    const response = await fetch(`${API_BASE_PATH}/auth/me`, {
      headers: { Authorization: `Bearer ${accessToken}` },
    });
    if (response.status === 401) {
      return { ok: false, reason: "unauthenticated" };
    }
    if (!response.ok) {
      return { ok: false, reason: "transient" };
    }
    // `ok: true` last — see the matching comment in refreshSession above.
    return { ...((await response.json()) as CurrentUserResult), ok: true };
  } catch {
    return { ok: false, reason: "transient" };
  }
}

export async function logoutSession(): Promise<void> {
  try {
    await fetch(`${API_BASE_PATH}/auth/logout`, { method: "POST" });
  } catch {
    // Logout must always appear to succeed client-side — see AuthContext,
    // which clears local state regardless of this request's outcome.
  }
}
