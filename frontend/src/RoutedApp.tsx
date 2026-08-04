import { RouterProvider } from "@tanstack/react-router";

import { useAuth } from "@/auth/AuthContext";
import { router as defaultRouter } from "@/router";
import type { createAppRouter } from "@/router";

/**
 * Bridges the live auth state into the router's context (see
 * `RouterContext` in router.tsx) — must render inside `AuthProvider` to
 * call `useAuth()`, so it can't just be a prop passed in from outside it.
 *
 * Accepts an explicit `router` so tests can supply their own isolated
 * instance (see `test/renderApp.tsx`); the real app uses the module-level
 * singleton by default.
 */
export function RoutedApp({
  router = defaultRouter,
}: {
  router?: ReturnType<typeof createAppRouter>;
}) {
  const auth = useAuth();
  return <RouterProvider router={router} context={{ auth }} />;
}
