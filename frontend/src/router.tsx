import { createRootRoute, createRoute, createRouter } from "@tanstack/react-router";

import { AppLayout } from "@/layouts/AppLayout";
import { PublicLayout } from "@/layouts/PublicLayout";
import { DashboardPage } from "@/routes/DashboardPage";
import { LandingPage } from "@/routes/LandingPage";
import { LoginPage } from "@/routes/LoginPage";
import { RegisterPage } from "@/routes/RegisterPage";
import { RootNotFound } from "@/routes/NotFoundPage";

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

// `/app` is its own top-level layout route (not nested under the public
// layout) so a future authentication PR can wrap this single route with a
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
  publicLayoutRoute.addChildren([indexRoute, loginRoute, registerRoute]),
  appRoute.addChildren([appIndexRoute]),
]);

export const router = createRouter({
  routeTree,
  defaultNotFoundComponent: RootNotFound,
});

declare module "@tanstack/react-router" {
  interface Register {
    router: typeof router;
  }
}
