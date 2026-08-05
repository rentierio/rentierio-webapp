import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { createMemoryHistory } from "@tanstack/react-router";
import { render } from "@testing-library/react";

import { AuthProvider } from "@/auth/AuthContext";
import { createAppRouter } from "@/router";
import { RoutedApp } from "@/RoutedApp";

/**
 * Renders the real application (router + pages) at a given path, using an
 * isolated in-memory history so tests never share navigation state or leak
 * into the browser's actual URL. Prefer this over shallow-rendering
 * individual components, since most components here (Link, useRouterState)
 * require real router context to behave correctly.
 *
 * Wraps every render in the real `AuthProvider`, which performs one
 * refresh attempt against `/api/auth/refresh` on mount — tests that don't
 * care about authentication should mock `fetch` to return a non-OK
 * response for that path (or use a catch-all mock), matching an
 * unauthenticated visitor.
 */
export function renderApp(initialPath: string) {
  const queryClient = new QueryClient({
    defaultOptions: { queries: { retry: false } },
  });
  const history = createMemoryHistory({ initialEntries: [initialPath] });
  const router = createAppRouter(history);

  const utils = render(
    <QueryClientProvider client={queryClient}>
      <AuthProvider>
        <RoutedApp router={router} />
      </AuthProvider>
    </QueryClientProvider>,
  );

  return { ...utils, router };
}
