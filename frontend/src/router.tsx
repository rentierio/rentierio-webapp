import { createRootRoute, createRoute, createRouter } from "@tanstack/react-router";
import type { RouterHistory } from "@tanstack/react-router";

import { AppLayout } from "@/layouts/AppLayout";
import { PublicLayout } from "@/layouts/PublicLayout";
import { CheckEmailPage } from "@/routes/CheckEmailPage";
import { DashboardPage } from "@/routes/DashboardPage";
import { LandingPage } from "@/routes/LandingPage";
import { LoginPage } from "@/routes/LoginPage";
import { RegisterPage } from "@/routes/RegisterPage";
import { RootNotFound } from "@/routes/NotFoundPage";
import { VerifyPage } from "@/routes/VerifyPage";

const rootRoute = createRootRoute();

// A pathless layout route: it contributes no path segment of its own, only
// the shared public header/footer chrome for every public page beneath it.
const publicLayoutRoute = createRoute({
  getParentRoute: () => rootRoute,
  id: "public-layout",
  component: PublicLayout,
});

const indexRoute = createRoute({
  getParentRoute: () => publicLayoutRoute,
  path: "/",
  component: LandingPage,
});

const loginRoute = createRoute({
  getParentRoute: () => publicLayoutRoute,
  path: "/login",
  component: LoginPage,
});

const registerRoute = createRoute({
  getParentRoute: () => publicLayoutRoute,
  path: "/register",
  component: RegisterPage,
});

const checkEmailRoute = createRoute({
  getParentRoute: () => publicLayoutRoute,
  path: "/login/check-email",
  component: CheckEmailPage,
});

const verifyRoute = createRoute({
  getParentRoute: () => publicLayoutRoute,
  path: "/auth/verify",
  component: VerifyPage,
});

// `/app` is its own top-level layout route (not nested under the public
// layout) so this authentication PR can wrap this single route with a
// protection check and cover every current and future `/app/*` page,
// without reorganizing the public routes above.
const appRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/app",
  component: AppLayout,
});

const appIndexRoute = createRoute({
  getParentRoute: () => appRoute,
  path: "/",
  component: DashboardPage,
});

const routeTree = rootRoute.addChildren([
  publicLayoutRoute.addChildren([
    indexRoute,
    loginRoute,
    registerRoute,
    checkEmailRoute,
    verifyRoute,
  ]),
  appRoute.addChildren([appIndexRoute]),
]);

// A factory, not just a singleton: tests build their own router instance
// with an isolated memory history (a real browser-history singleton would
// leak navigation state between test cases).
export function createAppRouter(history?: RouterHistory) {
  return createRouter({
    routeTree,
    defaultNotFoundComponent: RootNotFound,
    // Without this, an unmatched path under /app/* (e.g. /app/typo) would
    // fuzzy-match appRoute and render RootNotFound's own header/footer
    // nested inside AppLayout's sidebar — "root" always renders the
    // not-found page as the router's top-level output instead.
    notFoundMode: "root",
    ...(history ? { history } : {}),
  });
}

export const router = createAppRouter();

declare module "@tanstack/react-router" {
  interface Register {
    router: typeof router;
  }
}
