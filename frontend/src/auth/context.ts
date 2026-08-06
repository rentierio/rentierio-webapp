import { createContext } from "react";

import type { CurrentUser, CurrentWorkspace } from "@/api/auth";

export type AuthStatus = "loading" | "authenticated" | "unauthenticated";

export interface AuthState {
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

/** The React context object itself, and the plain types around it, live
 * in this dedicated (non-component) module — `AuthContext.tsx` only
 * exports the `AuthProvider` component, and `useAuth.ts` only exports the
 * `useAuth` hook, which is what lets Vite's React Fast Refresh treat both
 * as ordinary component/hook modules. */
export const AuthContext = createContext<AuthContextValue | null>(null);
