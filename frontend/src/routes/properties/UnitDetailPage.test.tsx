import { afterEach, describe, expect, it } from "vitest";
import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

import { API_BASE_PATH } from "@/api/config";
import {
  authenticatedSessionHandlers,
  jsonResponse,
  mockFetchRoutesByMethod,
} from "@/test/authMocks";
import { renderApp } from "@/test/renderApp";

const PROPERTY_ID = "88888888-8888-4888-8888-888888888888";
const UNIT_ID = "99999999-9999-4999-8999-999999999999";
const CONTRACT_ID = "aaaaaaaa-2222-4222-8222-222222222222";

function unitSummary(overrides: Record<string, unknown> = {}) {
  return {
    id: UNIT_ID,
    propertyId: PROPERTY_ID,
    name: "Byt 1",
    unitNumber: null,
    unitType: "apartment",
    floorNumber: 0,
    floorLabel: "Přízemí",
    disposition: "2+kk",
    areaM2: 48.5,
    note: null,
    status: "active",
    createdAt: "2026-01-01T00:00:00Z",
    updatedAt: "2026-01-01T00:00:00Z",
    ...overrides,
  };
}

function contractSummary(overrides: Record<string, unknown> = {}) {
  return {
    id: CONTRACT_ID,
    propertyId: PROPERTY_ID,
    propertyName: "Dům Křižíkova",
    unitId: UNIT_ID,
    unitName: "Byt 1",
    contractNumber: null,
    status: "confirmed",
    temporalState: "active",
    startsOn: "2027-01-01",
    endsOn: null,
    terminatedOn: null,
    monthlyRentAmountMinor: 1_450_000,
    currencyCode: "CZK",
    paymentDueDay: 15,
    requiredDepositAmountMinor: 0,
    note: null,
    parties: [
      {
        personId: "77777777-7777-4777-8777-777777777777",
        firstName: "Jan",
        lastName: "Novák",
        role: "tenant",
        isPrimaryContact: true,
        personStatus: "active",
      },
    ],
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

describe("UnitDetailPage", () => {
  let fetchSpy: ReturnType<typeof mockFetchRoutesByMethod> | undefined;

  afterEach(() => {
    fetchSpy?.mockRestore();
  });

  it("shows an occupied unit's current tenant, derived from its contracts", async () => {
    fetchSpy = mockFetchRoutesByMethod({
      ...baseAuthHandlers(),
      [`${API_BASE_PATH}/units/${UNIT_ID}`]: { GET: () => jsonResponse(unitSummary()) },
      [`${API_BASE_PATH}/units/${UNIT_ID}/rental-contracts`]: {
        GET: () => jsonResponse({ contracts: [contractSummary()] }),
      },
    });

    renderApp(`/app/units/${UNIT_ID}`);

    expect(await screen.findByRole("heading", { name: "Byt 1" })).toBeInTheDocument();
    expect(screen.getByText("Jan Novák")).toBeInTheDocument();
    // "Aktivní" appears twice: the unit's own status badge and the
    // contract's temporal-state badge.
    expect(screen.getAllByText("Aktivní")).toHaveLength(2);
    expect(screen.queryByText("Jednotka je volná")).not.toBeInTheDocument();
  });

  it("shows a vacancy empty state when the unit has no current contract", async () => {
    fetchSpy = mockFetchRoutesByMethod({
      ...baseAuthHandlers(),
      [`${API_BASE_PATH}/units/${UNIT_ID}`]: { GET: () => jsonResponse(unitSummary()) },
      [`${API_BASE_PATH}/units/${UNIT_ID}/rental-contracts`]: {
        GET: () => jsonResponse({ contracts: [] }),
      },
    });

    renderApp(`/app/units/${UNIT_ID}`);

    await screen.findByRole("heading", { name: "Byt 1" });
    expect(await screen.findByText("Jednotka je volná")).toBeInTheDocument();
  });

  it("separates upcoming and historical contracts from current occupancy", async () => {
    fetchSpy = mockFetchRoutesByMethod({
      ...baseAuthHandlers(),
      [`${API_BASE_PATH}/units/${UNIT_ID}`]: { GET: () => jsonResponse(unitSummary()) },
      [`${API_BASE_PATH}/units/${UNIT_ID}/rental-contracts`]: {
        GET: () =>
          jsonResponse({
            contracts: [
              contractSummary({ id: "11111111-0000-4000-8000-000000000001", temporalState: "upcoming" }),
              contractSummary({ id: "11111111-0000-4000-8000-000000000002", temporalState: "ended" }),
            ],
          }),
      },
    });

    renderApp(`/app/units/${UNIT_ID}`);

    await screen.findByRole("heading", { name: "Byt 1" });
    expect(await screen.findByText("Jednotka je volná")).toBeInTheDocument();
    expect(screen.getByRole("heading", { name: "Nadcházející smlouvy" })).toBeInTheDocument();
    expect(screen.getByRole("heading", { name: "Historie smluv" })).toBeInTheDocument();
  });

  it("shows a contract terminated ahead of its planned end as still-current occupancy, not vacant", async () => {
    // derive_temporal_state always reports "terminated" for a terminated
    // contract regardless of whether terminatedOn has passed — the page
    // must still treat it as current occupancy until that date, matching
    // the people list and the archive-blocking rule.
    fetchSpy = mockFetchRoutesByMethod({
      ...baseAuthHandlers(),
      [`${API_BASE_PATH}/units/${UNIT_ID}`]: { GET: () => jsonResponse(unitSummary()) },
      [`${API_BASE_PATH}/units/${UNIT_ID}/rental-contracts`]: {
        GET: () =>
          jsonResponse({
            contracts: [
              contractSummary({
                status: "terminated",
                temporalState: "terminated",
                startsOn: "2020-01-01",
                terminatedOn: "2099-12-31",
              }),
            ],
          }),
      },
    });

    renderApp(`/app/units/${UNIT_ID}`);

    await screen.findByRole("heading", { name: "Byt 1" });
    expect(await screen.findByText("Jan Novák")).toBeInTheDocument();
    expect(screen.queryByText("Jednotka je volná")).not.toBeInTheDocument();
    expect(screen.queryByRole("heading", { name: "Historie smluv" })).not.toBeInTheDocument();
  });

  it("never claims a unit is vacant when its contract history fails to load", async () => {
    fetchSpy = mockFetchRoutesByMethod({
      ...baseAuthHandlers(),
      [`${API_BASE_PATH}/units/${UNIT_ID}`]: { GET: () => jsonResponse(unitSummary()) },
      [`${API_BASE_PATH}/units/${UNIT_ID}/rental-contracts`]: {
        GET: () => jsonResponse({ error: { code: "service_unavailable", message: "down" } }, 503),
      },
    });

    renderApp(`/app/units/${UNIT_ID}`);

    await screen.findByRole("heading", { name: "Byt 1" });
    expect(await screen.findByText("Smlouvy se nepodařilo načíst.")).toBeInTheDocument();
    expect(screen.queryByText("Jednotka je volná")).not.toBeInTheDocument();
  });

  it("archives a unit after confirmation and returns to the property", async () => {
    let archiveCalls = 0;
    fetchSpy = mockFetchRoutesByMethod({
      ...baseAuthHandlers(),
      [`${API_BASE_PATH}/units/${UNIT_ID}`]: { GET: () => jsonResponse(unitSummary()) },
      [`${API_BASE_PATH}/units/${UNIT_ID}/rental-contracts`]: {
        GET: () => jsonResponse({ contracts: [] }),
      },
      [`${API_BASE_PATH}/units/${UNIT_ID}/archive`]: {
        POST: () => {
          archiveCalls += 1;
          return jsonResponse(unitSummary({ status: "archived" }));
        },
      },
    });
    const user = userEvent.setup();
    const { router } = renderApp(`/app/units/${UNIT_ID}`);

    await screen.findByRole("heading", { name: "Byt 1" });
    await user.click(screen.getByRole("button", { name: "Archivovat jednotku Byt 1" }));
    const dialog = await screen.findByRole("dialog", { name: "Archivovat jednotku?" });
    await user.click(within(dialog).getByRole("button", { name: "Archivovat" }));

    await waitFor(() => expect(archiveCalls).toBe(1));
    await waitFor(() =>
      expect(router.state.location.pathname).toBe(`/app/properties/${PROPERTY_ID}`),
    );
  });

  it("shows a not-found message for a unit outside this workspace", async () => {
    fetchSpy = mockFetchRoutesByMethod({
      ...baseAuthHandlers(),
      [`${API_BASE_PATH}/units/${UNIT_ID}`]: {
        GET: () => jsonResponse({ error: { code: "unit_not_found", message: "not found" } }, 404),
      },
    });

    renderApp(`/app/units/${UNIT_ID}`);

    expect(await screen.findByText("Tato jednotka nebyla nalezena.")).toBeInTheDocument();
  });
});
