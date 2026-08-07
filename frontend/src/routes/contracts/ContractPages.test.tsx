import { afterEach, describe, expect, it } from "vitest";
import { screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

import { API_BASE_PATH } from "@/api/config";
import {
  authenticatedSessionHandlers,
  jsonResponse,
  mockFetchRoutesByMethod,
} from "@/test/authMocks";
import { renderApp } from "@/test/renderApp";

const CONTRACT_ID = "aaaaaaaa-2222-4222-8222-222222222222";
const PERSON_ID = "77777777-7777-4777-8777-777777777777";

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
    parties: [
      {
        personId: PERSON_ID,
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

describe("ContractsListPage", () => {
  let fetchSpy: ReturnType<typeof mockFetchRoutesByMethod> | undefined;

  afterEach(() => {
    fetchSpy?.mockRestore();
  });

  it("renders a contract's unit, tenant, period, and rent", async () => {
    fetchSpy = mockFetchRoutesByMethod({
      ...baseAuthHandlers(),
      [`${API_BASE_PATH}/rental-contracts?filter=all`]: {
        GET: () => jsonResponse({ contracts: [contractSummary()] }),
      },
    });

    renderApp("/app/contracts");

    expect(await screen.findByText("Dům Křižíkova · Byt 1")).toBeInTheDocument();
    expect(screen.getByText("Jan Novák")).toBeInTheDocument();
    expect(screen.getByText(/14 500,00 Kč\/měsíc/)).toBeInTheDocument();
    expect(screen.getByText("Aktivní")).toBeInTheDocument();
  });

  it("shows an empty state and a call to action when there are no contracts", async () => {
    fetchSpy = mockFetchRoutesByMethod({
      ...baseAuthHandlers(),
      [`${API_BASE_PATH}/rental-contracts?filter=all`]: { GET: () => jsonResponse({ contracts: [] }) },
    });

    renderApp("/app/contracts");

    expect(await screen.findByText("Zatím žádné smlouvy")).toBeInTheDocument();
  });

  it("refetches with the chosen filter", async () => {
    fetchSpy = mockFetchRoutesByMethod({
      ...baseAuthHandlers(),
      [`${API_BASE_PATH}/rental-contracts?filter=all`]: { GET: () => jsonResponse({ contracts: [] }) },
      [`${API_BASE_PATH}/rental-contracts?filter=cancelled`]: {
        GET: () => jsonResponse({ contracts: [contractSummary({ status: "cancelled", temporalState: "cancelled" })] }),
      },
    });
    const user = userEvent.setup();

    renderApp("/app/contracts");
    await screen.findByText("Zatím žádné smlouvy");

    await user.selectOptions(screen.getByLabelText("Zobrazit"), "Zrušené");

    expect(await screen.findByText("Dům Křižíkova · Byt 1")).toBeInTheDocument();
  });
});

describe("ContractEditPage", () => {
  let fetchSpy: ReturnType<typeof mockFetchRoutesByMethod> | undefined;

  afterEach(() => {
    fetchSpy?.mockRestore();
  });

  it("pre-fills a confirmed contract's terms and saves changes", async () => {
    fetchSpy = mockFetchRoutesByMethod({
      ...baseAuthHandlers(),
      [`${API_BASE_PATH}/rental-contracts/${CONTRACT_ID}`]: {
        GET: () => jsonResponse(contractSummary()),
        PATCH: () => jsonResponse(contractSummary({ monthlyRentAmountMinor: 1_500_000 })),
      },
    });
    const user = userEvent.setup();
    const { router } = renderApp(`/app/contracts/${CONTRACT_ID}/edit`);

    const rentInput = await screen.findByLabelText("Měsíční nájemné (Kč)");
    expect(rentInput).toHaveValue("14500,00");

    await user.clear(rentInput);
    await user.type(rentInput, "15000");
    await user.click(screen.getByRole("button", { name: "Uložit změny" }));

    await waitFor(() =>
      expect(router.state.location.pathname).toBe(`/app/contracts/${CONTRACT_ID}`),
    );
  });

  it("blocks editing a cancelled contract", async () => {
    fetchSpy = mockFetchRoutesByMethod({
      ...baseAuthHandlers(),
      [`${API_BASE_PATH}/rental-contracts/${CONTRACT_ID}`]: {
        GET: () => jsonResponse(contractSummary({ status: "cancelled", temporalState: "cancelled" })),
      },
    });

    renderApp(`/app/contracts/${CONTRACT_ID}/edit`);

    expect(
      await screen.findByText("Zrušenou nebo ukončenou smlouvu nelze upravovat."),
    ).toBeInTheDocument();
  });

  it("surfaces a period-conflict error without navigating away", async () => {
    fetchSpy = mockFetchRoutesByMethod({
      ...baseAuthHandlers(),
      [`${API_BASE_PATH}/rental-contracts/${CONTRACT_ID}`]: {
        GET: () => jsonResponse(contractSummary()),
        PATCH: () =>
          jsonResponse({ error: { code: "contract_period_conflict", message: "overlaps" } }, 409),
      },
    });
    const user = userEvent.setup();
    const { router } = renderApp(`/app/contracts/${CONTRACT_ID}/edit`);

    await screen.findByLabelText("Měsíční nájemné (Kč)");
    await user.click(screen.getByRole("button", { name: "Uložit změny" }));

    expect(
      await screen.findByText("Zvolené období se překrývá s jinou smlouvou na této jednotce."),
    ).toBeInTheDocument();
    expect(router.state.location.pathname).toBe(`/app/contracts/${CONTRACT_ID}/edit`);
  });

  it("surfaces a specific Czech message when the contract's status changed underneath it", async () => {
    fetchSpy = mockFetchRoutesByMethod({
      ...baseAuthHandlers(),
      [`${API_BASE_PATH}/rental-contracts/${CONTRACT_ID}`]: {
        GET: () => jsonResponse(contractSummary()),
        PATCH: () =>
          jsonResponse({ error: { code: "invalid_contract_transition", message: "not confirmed" } }, 409),
      },
    });
    const user = userEvent.setup();
    renderApp(`/app/contracts/${CONTRACT_ID}/edit`);

    await screen.findByLabelText("Měsíční nájemné (Kč)");
    await user.click(screen.getByRole("button", { name: "Uložit změny" }));

    expect(
      await screen.findByText("Tuto smlouvu již nelze upravit — její stav se mezitím změnil."),
    ).toBeInTheDocument();
  });
});
