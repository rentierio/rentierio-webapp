import { afterEach, describe, expect, it } from "vitest";
import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { fireEvent } from "@testing-library/react";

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

describe("ContractOverviewTab", () => {
  let fetchSpy: ReturnType<typeof mockFetchRoutesByMethod> | undefined;

  afterEach(() => {
    fetchSpy?.mockRestore();
  });

  it("renders the contract header, terms card, and tenant list", async () => {
    fetchSpy = mockFetchRoutesByMethod({
      ...baseAuthHandlers(),
      [`${API_BASE_PATH}/rental-contracts/${CONTRACT_ID}`]: {
        GET: () => jsonResponse(contractSummary()),
      },
    });

    renderApp(`/app/contracts/${CONTRACT_ID}`);

    expect(await screen.findByRole("heading", { name: "Dům Křižíkova · Byt 1" })).toBeInTheDocument();
    expect(screen.getByText("2027-001")).toBeInTheDocument();
    expect(screen.getAllByText("14 500,00 Kč").length).toBeGreaterThan(0);
    expect(screen.getAllByText("29 000,00 Kč").length).toBeGreaterThan(0);
    expect(screen.getByRole("link", { name: "Jan Novák" })).toBeInTheDocument();
    expect(screen.getByText("Hlavní kontakt")).toBeInTheDocument();
  });

  it("explains, rather than showing a bare zero, when a contract isn't currently occupying its unit", async () => {
    fetchSpy = mockFetchRoutesByMethod({
      ...baseAuthHandlers(),
      [`${API_BASE_PATH}/rental-contracts/${CONTRACT_ID}`]: {
        GET: () =>
          jsonResponse(
            contractSummary({ temporalState: "upcoming", startsOn: "2099-01-01", endsOn: null }),
          ),
      },
      [`${API_BASE_PATH}/rental-contracts/${CONTRACT_ID}/recurring-charges`]: {
        GET: () => jsonResponse({ charges: [] }),
      },
    });

    renderApp(`/app/contracts/${CONTRACT_ID}`);

    await screen.findByRole("heading", { name: "Dům Křižíkova · Byt 1" });
    // The header omits the monthly total entirely instead of showing
    // "0,00 Kč / měsíc" next to a contract that plainly has agreed rent
    // (visible in the terms card right below it).
    expect(screen.queryByText("/ měsíc")).not.toBeInTheDocument();
    // The Poplatky summary card explains why, instead of a bare zero.
    expect(
      await screen.findByText("Smlouva aktuálně neprobíhá, poplatky se momentálně neúčtují."),
    ).toBeInTheDocument();
  });

  it("hides every edit entry point once a contract is cancelled or terminated", async () => {
    fetchSpy = mockFetchRoutesByMethod({
      ...baseAuthHandlers(),
      [`${API_BASE_PATH}/rental-contracts/${CONTRACT_ID}`]: {
        GET: () => jsonResponse(contractSummary({ status: "cancelled", temporalState: "cancelled" })),
      },
    });

    renderApp(`/app/contracts/${CONTRACT_ID}`);

    await screen.findByRole("heading", { name: "Dům Křižíkova · Byt 1" });
    // Neither the header's own edit button nor the terms card's "Upravit"
    // link may reach the edit form — it accepts only confirmed contracts
    // and would otherwise let a user fill out a form that can never save.
    expect(screen.queryByRole("link", { name: "Upravit" })).not.toBeInTheDocument();
  });

  it("offers the terms card's own edit link for a confirmed contract", async () => {
    fetchSpy = mockFetchRoutesByMethod({
      ...baseAuthHandlers(),
      [`${API_BASE_PATH}/rental-contracts/${CONTRACT_ID}`]: {
        GET: () => jsonResponse(contractSummary()),
      },
    });

    renderApp(`/app/contracts/${CONTRACT_ID}`);

    await screen.findByRole("heading", { name: "Dům Křižíkova · Byt 1" });
    // The header has its own "Upravit" button too — both point at the
    // same edit route for a confirmed contract.
    expect(screen.getAllByRole("link", { name: "Upravit" }).length).toBeGreaterThanOrEqual(2);
  });

  it("shows a not-found message for a contract outside this workspace", async () => {
    fetchSpy = mockFetchRoutesByMethod({
      ...baseAuthHandlers(),
      [`${API_BASE_PATH}/rental-contracts/${CONTRACT_ID}`]: {
        GET: () => jsonResponse({ error: { code: "contract_not_found", message: "not found" } }, 404),
      },
    });

    renderApp(`/app/contracts/${CONTRACT_ID}`);

    expect(await screen.findByText("Tato smlouva nebyla nalezena.")).toBeInTheDocument();
  });

  it("cancels an upcoming contract after confirmation", async () => {
    let cancelCalls = 0;
    fetchSpy = mockFetchRoutesByMethod({
      ...baseAuthHandlers(),
      [`${API_BASE_PATH}/rental-contracts/${CONTRACT_ID}`]: {
        GET: () =>
          jsonResponse(
            contractSummary({ temporalState: "upcoming", startsOn: "2027-06-01" }),
          ),
      },
      [`${API_BASE_PATH}/rental-contracts/${CONTRACT_ID}/cancel`]: {
        POST: () => {
          cancelCalls += 1;
          return jsonResponse(contractSummary({ status: "cancelled", temporalState: "cancelled" }));
        },
      },
    });
    const user = userEvent.setup();

    renderApp(`/app/contracts/${CONTRACT_ID}`);
    await screen.findByRole("heading", { name: "Dům Křižíkova · Byt 1" });

    await user.click(screen.getByRole("button", { name: "Zrušit smlouvu" }));
    const dialog = await screen.findByRole("dialog", { name: "Zrušit smlouvu?" });
    await user.click(within(dialog).getByRole("button", { name: "Zrušit smlouvu" }));

    await waitFor(() => expect(cancelCalls).toBe(1));
  });

  it("hides the cancel action once a contract has already started", async () => {
    fetchSpy = mockFetchRoutesByMethod({
      ...baseAuthHandlers(),
      [`${API_BASE_PATH}/rental-contracts/${CONTRACT_ID}`]: {
        GET: () => jsonResponse(contractSummary({ temporalState: "active" })),
      },
    });

    renderApp(`/app/contracts/${CONTRACT_ID}`);
    await screen.findByRole("heading", { name: "Dům Křižíkova · Byt 1" });

    expect(screen.queryByRole("button", { name: "Zrušit smlouvu" })).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Ukončit" })).toBeInTheDocument();
  });

  it("terminates a contract with the chosen date", async () => {
    let capturedBody: { terminatedOn?: string } | undefined;
    fetchSpy = mockFetchRoutesByMethod({
      ...baseAuthHandlers(),
      [`${API_BASE_PATH}/rental-contracts/${CONTRACT_ID}`]: { GET: () => jsonResponse(contractSummary()) },
      [`${API_BASE_PATH}/rental-contracts/${CONTRACT_ID}/terminate`]: {
        POST: (init) => {
          capturedBody = init?.body
            ? (JSON.parse(init.body as string) as { terminatedOn?: string })
            : undefined;
          return jsonResponse(
            contractSummary({ status: "terminated", temporalState: "terminated", terminatedOn: "2027-06-30" }),
          );
        },
      },
    });
    const user = userEvent.setup();

    renderApp(`/app/contracts/${CONTRACT_ID}`);
    await screen.findByRole("heading", { name: "Dům Křižíkova · Byt 1" });

    await user.click(screen.getByRole("button", { name: "Ukončit" }));
    const dialog = await screen.findByRole("dialog", { name: "Ukončit smlouvu?" });
    fireEvent.change(within(dialog).getByLabelText("Datum ukončení nájmu"), {
      target: { value: "2027-06-30" },
    });
    await user.click(within(dialog).getByRole("button", { name: "Ukončit smlouvu" }));

    await waitFor(() =>
      expect(screen.queryByRole("dialog", { name: "Ukončit smlouvu?" })).not.toBeInTheDocument(),
    );
    expect(capturedBody).toEqual({ terminatedOn: "2027-06-30" });
  });

  it("surfaces a termination validation error from the server", async () => {
    fetchSpy = mockFetchRoutesByMethod({
      ...baseAuthHandlers(),
      [`${API_BASE_PATH}/rental-contracts/${CONTRACT_ID}`]: { GET: () => jsonResponse(contractSummary()) },
      [`${API_BASE_PATH}/rental-contracts/${CONTRACT_ID}/terminate`]: {
        POST: () =>
          jsonResponse(
            {
              error: {
                code: "validation_failed",
                message: "invalid",
                details: {
                  fields: [
                    {
                      field: "terminatedOn",
                      code: "before_start",
                      message: "terminatedOn must not be before the contract's start date.",
                    },
                  ],
                },
              },
            },
            400,
          ),
      },
    });
    const user = userEvent.setup();

    renderApp(`/app/contracts/${CONTRACT_ID}`);
    await screen.findByRole("heading", { name: "Dům Křižíkova · Byt 1" });

    await user.click(screen.getByRole("button", { name: "Ukončit" }));
    const dialog = await screen.findByRole("dialog", { name: "Ukončit smlouvu?" });
    await user.click(within(dialog).getByRole("button", { name: "Ukončit smlouvu" }));

    // The backend's field message is English (meant for logs) — the dialog
    // must show the mapped Czech text instead, never the raw message.
    expect(
      await within(dialog).findByText("Datum ukončení nesmí předcházet datu zahájení nájmu."),
    ).toBeInTheDocument();
    expect(
      screen.queryByText("terminatedOn must not be before the contract's start date."),
    ).not.toBeInTheDocument();
  });
});
