import { createRootRouteWithContext, createRoute, createRouter, redirect } from "@tanstack/react-router";
import type { RouterHistory } from "@tanstack/react-router";

import type { AuthContextValue } from "@/auth/AuthContext";
import { AppLayout } from "@/layouts/AppLayout";
import { PublicLayout } from "@/layouts/PublicLayout";
import { CheckEmailPage } from "@/routes/CheckEmailPage";
import { DashboardPage } from "@/routes/DashboardPage";
import { LandingPage } from "@/routes/LandingPage";
import { LoginPage } from "@/routes/LoginPage";
import { RegisterPage } from "@/routes/RegisterPage";
import { RootNotFound } from "@/routes/NotFoundPage";
import { VerifyPage } from "@/routes/VerifyPage";
import { ContractChargesTab } from "@/routes/contracts/ContractChargesTab";
import { ContractDepositTab } from "@/routes/contracts/ContractDepositTab";
import { ContractDetailLayout } from "@/routes/contracts/ContractDetailLayout";
import { ContractDocumentsTab } from "@/routes/contracts/ContractDocumentsTab";
import { ContractHandoverTab } from "@/routes/contracts/ContractHandoverTab";
import { ContractOverviewTab } from "@/routes/contracts/ContractOverviewTab";
import { ContractPaymentsTab } from "@/routes/contracts/ContractPaymentsTab";
import { ContractTenantsTab } from "@/routes/contracts/ContractTenantsTab";
import { ContractsListPage } from "@/routes/contracts/ContractsListPage";
import type { ContractStateFilter } from "@/routes/contracts/contractsListFilters";
import { DEFAULT_PAGE_SIZE, PAGE_SIZE_OPTIONS, STATE_FILTER_VALUES } from "@/routes/contracts/contractsListFilters";
import { NewContractPage } from "@/routes/contracts/NewContractPage";
import { NewUnitContractPage } from "@/routes/contracts/NewUnitContractPage";
import { AddPersonPage } from "@/routes/people/AddPersonPage";
import { EditPersonPage } from "@/routes/people/EditPersonPage";
import { PeopleListPage } from "@/routes/people/PeopleListPage";
import { PersonDetailPage } from "@/routes/people/PersonDetailPage";
import { BankStatementImportsPage } from "@/routes/payments/BankStatementImportsPage";
import { PaymentsOverviewPage } from "@/routes/payments/PaymentsOverviewPage";
import { AddUnitPage } from "@/routes/properties/AddUnitPage";
import { EditUnitPage } from "@/routes/properties/EditUnitPage";
import { PropertiesListPage } from "@/routes/properties/PropertiesListPage";
import { PropertyDetailPage } from "@/routes/properties/PropertyDetailPage";
import { PropertyEditPage } from "@/routes/properties/PropertyEditPage";
import { PropertyWizardPage } from "@/routes/properties/PropertyWizardPage";
import { UnitDetailPage } from "@/routes/properties/UnitDetailPage";

// Makes the live `AuthContextValue` available to every route's
// `beforeLoad`/`loader` as `context.auth`, not just to components via the
// `useAuth()` hook — `RouterProvider`'s `context` prop (see main.tsx and
// test/renderApp.tsx) supplies the real value; this placeholder is only
// ever seen if a route tried to read it before that prop is set, which
// never happens in practice.
export interface RouterContext {
  auth: AuthContextValue;
}

const rootRoute = createRootRouteWithContext<RouterContext>()();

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
  // A first, router-level line of defense: if we already conclusively
  // know the visitor is unauthenticated (e.g. an in-app `Link` click to
  // `/app` after logging out, or after another tab's session was
  // cleared), never even start resolving this route or any future
  // loader added under it. This can only be a synchronous check, not the
  // full answer: on a fresh page load `auth.status` starts as "loading"
  // (the one-shot mount-time session restore is still in flight) and
  // this can't block on that without duplicating a "Načítání…" pending
  // state at the router level — so AppLayout's own effect + conditional
  // render below remains the authority for the "loading" case, and for
  // catching a session that goes stale *after* this route has already
  // loaded. The two layers cover different moments; neither alone is
  // the complete guard.
  beforeLoad: ({ context }) => {
    if (context.auth.status === "unauthenticated") {
      throw redirect({ to: "/login" });
    }
  },
  component: AppLayout,
});

const appIndexRoute = createRoute({
  getParentRoute: () => appRoute,
  path: "/",
  component: DashboardPage,
});

const propertiesListRoute = createRoute({
  getParentRoute: () => appRoute,
  path: "/properties",
  component: PropertiesListPage,
});

const propertiesNewRoute = createRoute({
  getParentRoute: () => appRoute,
  path: "/properties/new",
  component: PropertyWizardPage,
});

// `created` is a one-shot success message after the wizard's final submit;
// `editUnit`/`addUnit` drive `UnitEditDialog` as a dialog over this page
// instead of a standalone route (see `PropertyDetailPage.tsx` and the
// redirects `editUnitRoute`/`addUnitRoute` below still send here) — URL
// state so the dialog is shareable and survives a reload, the same
// reasoning `ContractsListSearch` above already established. Everything
// else in `search` is ignored rather than rejected, so an unrelated query
// param on this URL never breaks navigation.
export interface PropertyDetailSearch {
  created?: boolean;
  editUnit?: string;
  addUnit?: boolean;
}

const propertyDetailRoute = createRoute({
  getParentRoute: () => appRoute,
  path: "/properties/$propertyId",
  validateSearch: (search: Record<string, unknown>): PropertyDetailSearch => ({
    created: search.created === true ? true : undefined,
    editUnit: typeof search.editUnit === "string" ? search.editUnit : undefined,
    addUnit: search.addUnit === true ? true : undefined,
  }),
  component: PropertyDetailPage,
});

const propertyEditRoute = createRoute({
  getParentRoute: () => appRoute,
  path: "/properties/$propertyId/edit",
  component: PropertyEditPage,
});

// Both of these are now redirect-only routes: their old standalone pages
// were replaced by `UnitEditDialog`, opened over `propertyDetailRoute` via
// `?addUnit=1`/`?editUnit=<unitId>` — kept around so an old bookmark or
// external link to either URL keeps working instead of 404ing.
const addUnitRoute = createRoute({
  getParentRoute: () => appRoute,
  path: "/properties/$propertyId/units/new",
  component: AddUnitPage,
});

const editUnitRoute = createRoute({
  getParentRoute: () => appRoute,
  path: "/units/$unitId/edit",
  component: EditUnitPage,
});

const unitDetailRoute = createRoute({
  getParentRoute: () => appRoute,
  path: "/units/$unitId",
  component: UnitDetailPage,
});

const newUnitContractRoute = createRoute({
  getParentRoute: () => appRoute,
  path: "/units/$unitId/contracts/new",
  component: NewUnitContractPage,
});

const peopleListRoute = createRoute({
  getParentRoute: () => appRoute,
  path: "/people",
  component: PeopleListPage,
});

const paymentsOverviewRoute = createRoute({
  getParentRoute: () => appRoute,
  path: "/platby",
  component: PaymentsOverviewPage,
});

const bankStatementImportsRoute = createRoute({
  getParentRoute: () => appRoute,
  path: "/bankovni-vypisy",
  component: BankStatementImportsPage,
});

const addPersonRoute = createRoute({
  getParentRoute: () => appRoute,
  path: "/people/new",
  component: AddPersonPage,
});

const personDetailRoute = createRoute({
  getParentRoute: () => appRoute,
  path: "/people/$personId",
  component: PersonDetailPage,
});

const editPersonRoute = createRoute({
  getParentRoute: () => appRoute,
  path: "/people/$personId/edit",
  component: EditPersonPage,
});

// All fields are optional in the *type* (even though the function below
// always fills in a concrete value for each) — the same trick
// `propertyDetailRoute`'s `created?: boolean` above uses, so a plain
// `<Link to="/app/contracts">` elsewhere in the app (e.g. a "back to list"
// link that doesn't care about filter state) never has to pass a `search`
// object at all. Read via `useSearch` in ContractsListPage.tsx, which
// applies its own `?? default` fallbacks to work with fully-normalized
// values.
export interface ContractsListSearch {
  properties?: string[];
  states?: ContractStateFilter[];
  page?: number;
  pageSize?: number;
}

// Filter/pagination state lives in the URL (not component state) so a
// filtered view is shareable and survives a reload — see
// ContractsListPage.tsx's own doc comment. Anything malformed (a stale
// bookmark, a hand-edited URL) silently falls back to "no filter"/page 1
// rather than rejecting navigation.
function validateContractsListSearch(search: Record<string, unknown>): ContractsListSearch {
  const properties = Array.isArray(search.properties)
    ? search.properties.filter((value): value is string => typeof value === "string")
    : [];
  const states = Array.isArray(search.states)
    ? search.states.filter((value): value is ContractStateFilter =>
        STATE_FILTER_VALUES.includes(value as ContractStateFilter),
      )
    : [];
  const page =
    typeof search.page === "number" && Number.isInteger(search.page) && search.page >= 1 ? search.page : 1;
  const pageSize =
    typeof search.pageSize === "number" && PAGE_SIZE_OPTIONS.includes(search.pageSize as (typeof PAGE_SIZE_OPTIONS)[number])
      ? search.pageSize
      : DEFAULT_PAGE_SIZE;
  return { properties, states, page, pageSize };
}

const contractsListRoute = createRoute({
  getParentRoute: () => appRoute,
  path: "/contracts",
  validateSearch: validateContractsListSearch,
  component: ContractsListPage,
});

const newContractRoute = createRoute({
  getParentRoute: () => appRoute,
  path: "/contracts/new",
  component: NewContractPage,
});

// A parent layout route: it renders the breadcrumb/title row/tab bar once
// via `ContractDetailLayout`, and every tab below is a child rendered
// through its `<Outlet/>` — the first genuinely nested (non-`appRoute`)
// parent/child pair in this router.
const contractDetailRoute = createRoute({
  getParentRoute: () => appRoute,
  path: "/contracts/$contractId",
  component: ContractDetailLayout,
});

const contractOverviewRoute = createRoute({
  getParentRoute: () => contractDetailRoute,
  path: "/",
  component: ContractOverviewTab,
});

// `editVersion` drives `PlannedChargeEditDialog` as a dialog over this tab
// (see `RecurringChargesSection.tsx`) — URL state so it's shareable and
// survives a reload, the same reasoning `PropertyDetailSearch.editUnit`
// above already established. All fields optional in the type for the same
// "existing plain <Link>s don't have to pass search" reason.
export interface ContractChargesSearch {
  editVersion?: string;
}

const contractChargesRoute = createRoute({
  getParentRoute: () => contractDetailRoute,
  path: "/poplatky",
  validateSearch: (search: Record<string, unknown>): ContractChargesSearch => ({
    editVersion: typeof search.editVersion === "string" ? search.editVersion : undefined,
  }),
  component: ContractChargesTab,
});

const contractDepositRoute = createRoute({
  getParentRoute: () => contractDetailRoute,
  path: "/kauce",
  component: ContractDepositTab,
});

const contractTenantsRoute = createRoute({
  getParentRoute: () => contractDetailRoute,
  path: "/najemnici",
  component: ContractTenantsTab,
});

const contractDocumentsRoute = createRoute({
  getParentRoute: () => contractDetailRoute,
  path: "/dokumenty",
  component: ContractDocumentsTab,
});

const contractHandoverRoute = createRoute({
  getParentRoute: () => contractDetailRoute,
  path: "/predani-a-klice",
  component: ContractHandoverTab,
});

const contractPaymentsRoute = createRoute({
  getParentRoute: () => contractDetailRoute,
  path: "/predpisy-a-platby",
  component: ContractPaymentsTab,
});

const routeTree = rootRoute.addChildren([
  publicLayoutRoute.addChildren([
    indexRoute,
    loginRoute,
    registerRoute,
    checkEmailRoute,
    verifyRoute,
  ]),
  appRoute.addChildren([
    appIndexRoute,
    propertiesListRoute,
    propertiesNewRoute,
    propertyDetailRoute,
    propertyEditRoute,
    addUnitRoute,
    editUnitRoute,
    newUnitContractRoute,
    unitDetailRoute,
    peopleListRoute,
    addPersonRoute,
    personDetailRoute,
    editPersonRoute,
    paymentsOverviewRoute,
    bankStatementImportsRoute,
    contractsListRoute,
    newContractRoute,
    contractDetailRoute.addChildren([
      contractOverviewRoute,
      contractChargesRoute,
      contractDepositRoute,
      contractTenantsRoute,
      contractDocumentsRoute,
      contractHandoverRoute,
      contractPaymentsRoute,
    ]),
  ]),
]);

// A factory, not just a singleton: tests build their own router instance
// with an isolated memory history (a real browser-history singleton would
// leak navigation state between test cases).
export function createAppRouter(history?: RouterHistory) {
  return createRouter({
    routeTree,
    // Overridden immediately by `RouterProvider`'s own `context` prop
    // (see main.tsx and test/renderApp.tsx), which is always mounted
    // inside `AuthProvider` and therefore always has a real value before
    // any route's `beforeLoad` runs. This placeholder only exists to
    // satisfy `createRouter`'s required `context` option.
    context: { auth: undefined as unknown as AuthContextValue },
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
