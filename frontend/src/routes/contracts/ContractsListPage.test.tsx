import { afterEach, describe, expect, it } from "vitest";
import { screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

import { API_BASE_PATH } from "@/api/config";
import {
  authenticatedSessionHandlers,
  jsonResponse,
  mockFetchRoutesByMethod,
} from "@/test/authMocks";
import { renderApp } from "@/test/renderApp";
import { addDaysToIsoDate, todayIsoDate } from "@/lib/date";

function contractSummary(overrides: Record<string, unknown> = {}) {
  return {
    id: "aaaaaaaa-2222-4222-8222-222222222222",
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

function contractsUrl() {
  return `${API_BASE_PATH}/rental-contracts?filter=all` as const;
}

describe("ContractsListPage", () => {
  let fetchSpy: ReturnType<typeof mockFetchRoutesByMethod> | undefined;

  afterEach(() => {
    fetchSpy?.mockRestore();
  });

  it("renders a contract's unit, tenant, period, and rent in the table", async () => {
    fetchSpy = mockFetchRoutesByMethod({
      ...baseAuthHandlers(),
      [contractsUrl()]: { GET: () => jsonResponse({ contracts: [contractSummary()] }) },
    });

    renderApp("/app/contracts");

    expect(await screen.findByText("Byt 1")).toBeInTheDocument();
    expect(screen.getByText("Dům Křižíkova")).toBeInTheDocument();
    expect(screen.getByText("Jan Novák")).toBeInTheDocument();
    expect(screen.getByText("14 500,00 Kč")).toBeInTheDocument();
    expect(screen.getByText("15. v měsíci")).toBeInTheDocument();
  });

  it("shows an empty state and a call to action when there are no contracts at all", async () => {
    fetchSpy = mockFetchRoutesByMethod({
      ...baseAuthHandlers(),
      [contractsUrl()]: { GET: () => jsonResponse({ contracts: [] }) },
    });

    renderApp("/app/contracts");

    expect(await screen.findByText("Zatím žádné smlouvy")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Sjednat první smlouvu" })).toBeInTheDocument();
  });

  it("shows tenant-less contracts as 'Bez nájemníka'", async () => {
    fetchSpy = mockFetchRoutesByMethod({
      ...baseAuthHandlers(),
      [contractsUrl()]: { GET: () => jsonResponse({ contracts: [contractSummary({ parties: [] })] }) },
    });

    renderApp("/app/contracts");

    expect(await screen.findByText("Bez nájemníka")).toBeInTheDocument();
  });

  it("filters by property without a second fetch, and updates the count", async () => {
    fetchSpy = mockFetchRoutesByMethod({
      ...baseAuthHandlers(),
      [contractsUrl()]: {
        GET: () =>
          jsonResponse({
            contracts: [
              contractSummary({ id: "a", propertyName: "Klatovská 108", unitName: "Byt 1" }),
              contractSummary({ id: "b", propertyName: "Vinohradská 12", unitName: "Byt 2" }),
            ],
          }),
      },
    });
    const user = userEvent.setup();

    renderApp("/app/contracts");
    await screen.findByText("2 z 2 nájmů");

    await user.click(screen.getByRole("button", { name: "Všechny nemovitosti" }));
    await user.click(screen.getByRole("checkbox", { name: /Klatovská 108/ }));

    expect(await screen.findByText("1 z 2 nájmů")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Klatovská 108" })).toBeInTheDocument();
    expect(screen.getByText("Byt 1")).toBeInTheDocument();
    expect(screen.queryByText("Byt 2")).not.toBeInTheDocument();
    // Only the initial `filter=all` request should ever have been made —
    // filtering is entirely client-side, never a second fetch.
    const contractsCalls = fetchSpy?.mock.calls.filter((call: unknown[]) =>
      String(call[0]).includes("/rental-contracts?"),
    );
    expect(contractsCalls).toHaveLength(1);
  });

  it("combines property and state filters, showing the empty-filter-result state when nothing matches", async () => {
    fetchSpy = mockFetchRoutesByMethod({
      ...baseAuthHandlers(),
      [contractsUrl()]: {
        GET: () =>
          jsonResponse({
            contracts: [
              contractSummary({ id: "a", propertyName: "Klatovská 108", temporalState: "active" }),
              contractSummary({
                id: "b",
                propertyName: "Vinohradská 12",
                status: "cancelled",
                temporalState: "cancelled",
              }),
            ],
          }),
      },
    });
    const user = userEvent.setup();

    renderApp("/app/contracts");
    await screen.findByText("2 z 2 nájmů");

    await user.click(screen.getByRole("button", { name: "Všechny nemovitosti" }));
    await user.click(screen.getByRole("checkbox", { name: /Klatovská 108/ }));
    await user.click(screen.getByRole("button", { name: "Všechny stavy" }));
    await user.click(screen.getByRole("checkbox", { name: /Zrušené/ }));

    expect(await screen.findByText("Žádné smlouvy v tomto filtru")).toBeInTheDocument();
    expect(screen.getByText("Zkuste jinou nemovitost nebo stav.")).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "Zrušit filtry" }));
    expect(await screen.findByText("2 z 2 nájmů")).toBeInTheDocument();
  });

  it("shows 10 rows per page by default and moves to page 2 for the 11th contract", async () => {
    const contracts = Array.from({ length: 11 }, (_, index) =>
      contractSummary({ id: `contract-${index}`, unitName: `Byt ${index + 1}` }),
    );
    fetchSpy = mockFetchRoutesByMethod({
      ...baseAuthHandlers(),
      [contractsUrl()]: { GET: () => jsonResponse({ contracts }) },
    });
    const user = userEvent.setup();

    renderApp("/app/contracts");
    await screen.findByText("1–10 z 11");
    expect(screen.queryByText("Byt 11")).not.toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "Další stránka" }));
    expect(await screen.findByText("11–11 z 11")).toBeInTheDocument();
    expect(screen.getByText("Byt 11")).toBeInTheDocument();
  });

  it("resets to page 1 when the page size changes", async () => {
    const contracts = Array.from({ length: 11 }, (_, index) =>
      contractSummary({ id: `contract-${index}`, unitName: `Byt ${index + 1}` }),
    );
    fetchSpy = mockFetchRoutesByMethod({
      ...baseAuthHandlers(),
      [contractsUrl()]: { GET: () => jsonResponse({ contracts }) },
    });
    const user = userEvent.setup();

    renderApp("/app/contracts");
    await screen.findByText("1–10 z 11");
    await user.click(screen.getByRole("button", { name: "Další stránka" }));
    await screen.findByText("11–11 z 11");

    await user.selectOptions(screen.getByRole("combobox"), "25");

    expect(await screen.findByText("1–11 z 11")).toBeInTheDocument();
  });

  it("shows the ending-soon banner for a currently occupying contract with a near endsOn", async () => {
    // endsOn fixed 15 days from whenever the suite actually runs (never a
    // hardcoded absolute date) so it stays genuinely "within 30 days" of
    // today regardless of when that is.
    const endsOn = addDaysToIsoDate(todayIsoDate(), 15);
    fetchSpy = mockFetchRoutesByMethod({
      ...baseAuthHandlers(),
      [contractsUrl()]: {
        GET: () =>
          jsonResponse({
            contracts: [
              contractSummary({
                propertyName: "Klatovská 108",
                unitName: "Byt 3",
                temporalState: "active",
                startsOn: "2020-01-01",
                endsOn,
              }),
            ],
          }),
      },
    });

    renderApp("/app/contracts");

    await screen.findByText(/Klatovská 108 · Byt 3: nájem končí za/);
    expect(screen.getByRole("link", { name: "Otevřít" })).toBeInTheDocument();
  });
});
