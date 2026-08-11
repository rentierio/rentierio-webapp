import { afterEach, describe, expect, it } from "vitest";
import { screen, within } from "@testing-library/react";

import { API_BASE_PATH } from "@/api/config";
import {
  authenticatedSessionHandlers,
  jsonResponse,
  mockFetchRoutesByMethod,
} from "@/test/authMocks";
import { renderApp } from "@/test/renderApp";

// Exercised through the real `ContractDetailLayout` (via `renderApp`)
// rather than a hand-built router: `ContractTabBar`'s `to`/`params` props
// are typed against this app's actual registered routes (see
// `router.tsx`'s `declare module` augmentation), so a tab literal that
// isn't a real route wouldn't type-check in a bespoke test router either.
const CONTRACT_ID = "aaaaaaaa-2222-4222-8222-222222222222";

function contractSummary(overrides: Record<string, unknown> = {}) {
  return {
    id: CONTRACT_ID,
    propertyId: "88888888-8888-4888-8888-888888888888",
    propertyName: "Dům Křižíkova",
    unitId: "99999999-9999-4999-8999-999999999999",
    unitName: "Byt 1",
    contractNumber: "2027-001",
    status: "confirmed",
    temporalState: "active",
    startsOn: "2027-01-01",
    endsOn: "2027-12-31",
    terminatedOn: null,
    monthlyRentAmountMinor: 1_450_000,
    currencyCode: "CZK",
    paymentDueDay: 15,
    requiredDepositAmountMinor: 2_900_000,
    note: null,
    parties: [],
    createdAt: "2027-01-01T00:00:00Z",
    updatedAt: "2027-01-01T00:00:00Z",
    ...overrides,
  };
}

function baseAuthHandlers() {
  const auth = authenticatedSessionHandlers();
  return {
    [`${API_BASE_PATH}/auth/refresh`]: { POST: auth[`${API_BASE_PATH}/auth/refresh`] },
    [`${API_BASE_PATH}/auth/me`]: { GET: auth[`${API_BASE_PATH}/auth/me`] },
  };
}

// The main sidebar nav also has a "Přehled" entry, and a contract's own
// "Nájemníci" tab shares its label with the main "Nájemníci" nav item —
// scoped to the tab bar's own landmark so these queries are unambiguous.
// Async because the contract must finish loading before this landmark
// (rendered only on a successful `useContractDetail` fetch) exists at all.
async function tabBar() {
  return within(await screen.findByRole("navigation", { name: "Záložky smlouvy" }));
}

describe("ContractTabBar", () => {
  let fetchSpy: ReturnType<typeof mockFetchRoutesByMethod> | undefined;

  afterEach(() => {
    fetchSpy?.mockRestore();
  });

  it("marks the active tab via data-status and shows a charge-count badge on Poplatky", async () => {
    fetchSpy = mockFetchRoutesByMethod({
      ...baseAuthHandlers(),
      [`${API_BASE_PATH}/rental-contracts/${CONTRACT_ID}`]: { GET: () => jsonResponse(contractSummary()) },
      [`${API_BASE_PATH}/rental-contracts/${CONTRACT_ID}/recurring-charges`]: {
        GET: () =>
          jsonResponse({
            charges: [
              {
                id: "cccccccc-1111-4111-8111-111111111111",
                contractId: CONTRACT_ID,
                category: "water",
                customLabel: null,
                amountMinor: 65_000,
                currencyCode: "CZK",
                validFrom: "2020-01-01",
                validTo: null,
                dueDay: 15,
                participatesInSettlement: true,
                createdAt: "2020-01-01T00:00:00Z",
                updatedAt: "2020-01-01T00:00:00Z",
              },
            ],
          }),
      },
    });

    renderApp(`/app/contracts/${CONTRACT_ID}`);

    const bar = await tabBar();
    const overviewTab = bar.getByRole("link", { name: "Přehled" });
    expect(overviewTab).toHaveAttribute("data-status", "active");

    // Exact match, not a `/^Poplatky/` prefix: the count badge is
    // `aria-hidden`, so a nonzero count must not fold into the accessible
    // name at all — a lenient prefix match here would tolerate exactly the
    // "Poplatky1" run-on regression this asserts against, and which broke
    // `openContractTab`'s own exact-name e2e lookups once before (`daa4ad8`).
    const poplatkyTab = bar.getByRole("link", { name: "Poplatky" });
    expect(poplatkyTab).not.toHaveAttribute("data-status", "active");
    expect(poplatkyTab).toHaveTextContent("1");
  });

  it("shows no badge at all for a zero count, keeping the tab's name exactly its label", async () => {
    fetchSpy = mockFetchRoutesByMethod({
      ...baseAuthHandlers(),
      [`${API_BASE_PATH}/rental-contracts/${CONTRACT_ID}`]: { GET: () => jsonResponse(contractSummary()) },
      [`${API_BASE_PATH}/rental-contracts/${CONTRACT_ID}/recurring-charges`]: {
        GET: () => jsonResponse({ charges: [] }),
      },
    });

    renderApp(`/app/contracts/${CONTRACT_ID}`);

    const bar = await tabBar();
    // A brand-new contract has zero charge definitions — the link's
    // accessible name must stay exactly "Poplatky" (no "0" badge, and
    // definitely no run-on "Poplatky0": nothing separates the label and a
    // rendered count in the computed accessible name).
    expect(await bar.findByRole("link", { name: "Poplatky" })).toBeInTheDocument();
  });

  it("renders the not-yet-built Vyúčtování tab as a non-interactive, unrouted span", async () => {
    fetchSpy = mockFetchRoutesByMethod({
      ...baseAuthHandlers(),
      [`${API_BASE_PATH}/rental-contracts/${CONTRACT_ID}`]: { GET: () => jsonResponse(contractSummary()) },
    });

    renderApp(`/app/contracts/${CONTRACT_ID}`);

    const bar = await tabBar();
    expect(bar.getByText("Vyúčtování")).toBeInTheDocument();
    expect(bar.queryByRole("link", { name: "Vyúčtování" })).not.toBeInTheDocument();
  });

  // Phase 3, PR 3.1/3.2: "Předpisy a platby" was the last of the originally
  // planned tabs to gain a real page (manual payment records) — it now
  // links to `ContractPaymentsTab` exactly like every other built tab.
  it("renders Předpisy a platby as a real, routed link", async () => {
    fetchSpy = mockFetchRoutesByMethod({
      ...baseAuthHandlers(),
      [`${API_BASE_PATH}/rental-contracts/${CONTRACT_ID}`]: { GET: () => jsonResponse(contractSummary()) },
    });

    renderApp(`/app/contracts/${CONTRACT_ID}`);

    const bar = await tabBar();
    const paymentsTab = await bar.findByRole("link", { name: "Předpisy a platby" });
    expect(paymentsTab).toHaveAttribute("href", `/app/contracts/${CONTRACT_ID}/predpisy-a-platby`);
  });
});
