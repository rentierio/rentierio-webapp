import { createContext, useCallback, useContext, useEffect, useMemo, useRef, useState } from "react";
import type { ReactNode } from "react";

import { useQueryClient } from "@tanstack/react-query";

import type { CurrentUser, CurrentWorkspace } from "@/api/auth";
import {
  fetchCurrentUser,
  logoutSession,
  refreshSession,
  verifyMagicLinkToken,
} from "@/api/auth";

type AuthStatus = "loading" | "authenticated" | "unauthenticated";

// A refresh attempt either yields a fresh access token, or fails for one
// of two distinct reasons callers must not conflate: "unauthenticated" is
// a definitive answer (clear the session), "transient" is not (a
// network/server hiccup that says nothing about whether the session is
// actually still valid). `ok` is a real discriminant (unlike the shape of
// `accessToken` alone, which isn't a literal type) so TypeScript can
// actually narrow on it.
type SessionRefreshResult =
  | { ok: true; accessToken: string }
  | { ok: false; reason: "unauthenticated" | "transient" };

interface AuthState {
  status: AuthStatus;
  user: CurrentUser | null;
  workspace: CurrentWorkspace | null;
}

export interface AuthContextValue extends AuthState {
  /** Submits a magic-link token and, on success, establishes the session. */
  completeMagicLinkLogin: (token: string) => Promise<boolean>;
  logout: () => Promise<void>;
  /**
   * Attaches the current access token as `Authorization: Bearer`, and on a
   * single 401 attempts one refresh-and-retry before giving up — never
   * more than one retry, so a persistently failing backend cannot cause an
   * infinite loop. Only a definitive "the refresh token is invalid"
   * answer clears the session; a transient network/server failure during
   * that refresh leaves the session as-is and simply surfaces this
   * request's original 401 to the caller.
   */
  authenticatedFetch: (input: RequestInfo | URL, init?: RequestInit) => Promise<Response>;
}

const AuthContext = createContext<AuthContextValue | null>(null);

const INITIAL_STATE: AuthState = { status: "loading", user: null, workspace: null };

export function AuthProvider({ children }: { children: ReactNode }) {
  const [state, setState] = useState<AuthState>(INITIAL_STATE);
  const queryClient = useQueryClient();

  // The access token is deliberately never part of React state: it must
  // never trigger a re-render diff that could end up serialized anywhere,
  // and every consumer that needs it (authenticatedFetch) reads this ref
  // directly rather than through props/state.
  const accessTokenRef = useRef<string | null>(null);

  // Deduplicates concurrent refresh attempts (e.g. several authenticated
  // requests failing with 401 at once): every caller during an in-flight
  // refresh awaits the same promise instead of starting a new request.
  const refreshPromiseRef = useRef<Promise<SessionRefreshResult> | null>(null);

  const applySession = useCallback(
    (accessToken: string, user: CurrentUser, workspace: CurrentWorkspace) => {
      accessTokenRef.current = accessToken;
      setState({ status: "authenticated", user, workspace });
    },
    [],
  );

  const clearSession = useCallback(() => {
    accessTokenRef.current = null;
    setState({ status: "unauthenticated", user: null, workspace: null });
    // Query keys carry no workspace identity, so a stale cache would
    // otherwise keep serving the previous session's workspace data (e.g.
    // properties/units) for an instant after a different user logs in on
    // the same browser tab.
    queryClient.clear();
  }, [queryClient]);

  const performRefresh = useCallback(async (): Promise<SessionRefreshResult> => {
    if (refreshPromiseRef.current) {
      return refreshPromiseRef.current;
    }

    const attempt = (async (): Promise<SessionRefreshResult> => {
      // A single transparent retry absorbs a momentary blip (e.g. one
      // dropped database connection) instead of treating it the same as a
      // definitive "this token is invalid" answer.
      let refreshOutcome = await refreshSession();
      if (!refreshOutcome.ok && refreshOutcome.reason === "transient") {
        refreshOutcome = await refreshSession();
      }
      if (!refreshOutcome.ok) {
        return { ok: false, reason: refreshOutcome.reason };
      }

      let userOutcome = await fetchCurrentUser(refreshOutcome.accessToken);
      if (!userOutcome.ok && userOutcome.reason === "transient") {
        userOutcome = await fetchCurrentUser(refreshOutcome.accessToken);
      }
      if (!userOutcome.ok) {
        return { ok: false, reason: userOutcome.reason };
      }

      applySession(refreshOutcome.accessToken, userOutcome.user, userOutcome.workspace);
      return { ok: true, accessToken: refreshOutcome.accessToken };
    })().finally(() => {
      refreshPromiseRef.current = null;
    });

    refreshPromiseRef.current = attempt;
    return attempt;
  }, [applySession]);

  // Exactly one refresh attempt on mount (page load/reload) — restores the
  // session from the HttpOnly refresh cookie if one is valid, or settles
  // into "unauthenticated" if not. There is no established session yet to
  // protect at this point, so — unlike authenticatedFetch below — even a
  // merely transient refresh failure (already retried once inside
  // performRefresh) falls back to "unauthenticated" here: there is no
  // other session state left to preserve.
  useEffect(() => {
    let cancelled = false;
    void performRefresh().then((result) => {
      // A magic-link verification racing this mount-time refresh may have
      // already established a session (e.g. the verify POST resolved
      // before this refresh's 401 did) — never clear a session that was
      // established after this refresh started.
      if (!cancelled && !result.ok && !accessTokenRef.current) {
        clearSession();
      }
    });
    return () => {
      cancelled = true;
    };
    // Deliberately runs once: this is a one-shot restore-on-load, not a
    // resubscription that should react to `performRefresh` identity.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const completeMagicLinkLogin = useCallback(
    async (token: string) => {
      try {
        const result = await verifyMagicLinkToken(token);
        applySession(result.accessToken, result.user, result.workspace);
        return true;
      } catch {
        clearSession();
        return false;
      }
    },
    [applySession, clearSession],
  );

  const logout = useCallback(async () => {
    await logoutSession();
    clearSession();
  }, [clearSession]);

  const authenticatedFetch = useCallback(
    async (input: RequestInfo | URL, init: RequestInit = {}): Promise<Response> => {
      const attemptWith = (token: string | null) => {
        const headers = new Headers(init.headers);
        if (token) {
          headers.set("Authorization", `Bearer ${token}`);
        }
        return fetch(input, { ...init, headers });
      };

      const response = await attemptWith(accessTokenRef.current);
      if (response.status !== 401) {
        return response;
      }

      const refreshed = await performRefresh();
      if (!refreshed.ok) {
        // Only a definitive "unauthenticated" answer means the session is
        // actually gone. A merely transient refresh failure (network
        // blip, a momentary backend error) must not log out an otherwise
        // valid session — the caller still sees this request's original
        // 401, but the session survives to be retried once the backend
        // recovers.
        if (refreshed.reason === "unauthenticated") {
          clearSession();
        }
        return response;
      }

      return attemptWith(refreshed.accessToken);
    },
    [performRefresh, clearSession],
  );

  const value = useMemo<AuthContextValue>(
    () => ({ ...state, completeMagicLinkLogin, logout, authenticatedFetch }),
    [state, completeMagicLinkLogin, logout, authenticatedFetch],
  );

  return <AuthContext.Provider value={value}>{children}</AuthContext.Provider>;
}

export function useAuth(): AuthContextValue {
  const context = useContext(AuthContext);
  if (!context) {
    throw new Error("useAuth must be used within an AuthProvider");
  }
  return context;
}
