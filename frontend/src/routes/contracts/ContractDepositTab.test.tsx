import { afterEach, describe, expect, it } from "vitest";
import { fireEvent, screen, waitFor, within } from "@testing-library/react";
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

function contractUrl() {
  return `${API_BASE_PATH}/rental-contracts/${CONTRACT_ID}` as const;
}

describe("ContractDepositTab", () => {
  let fetchSpy: ReturnType<typeof mockFetchRoutesByMethod> | undefined;

  afterEach(() => {
    fetchSpy?.mockRestore();
  });

  it("shows the deposit summary and immutable transaction history", async () => {
    fetchSpy = mockFetchRoutesByMethod({
      ...baseAuthHandlers(),
      [contractUrl()]: { GET: () => jsonResponse(contractSummary()) },
      [`${API_BASE_PATH}/rental-contracts/${CONTRACT_ID}/deposit-transactions`]: {
        GET: () => jsonResponse({
          requiredAmountMinor: 2_900_000, heldAmountMinor: 2_400_000, currencyCode: "CZK",
          transactions: [
            { id: "d1", contractId: CONTRACT_ID, kind: "receipt", amountMinor: 2_900_000, balanceEffectMinor: 2_900_000, currencyCode: "CZK", occurredOn: "2027-01-02", reason: null, reversesTransactionId: null, createdAt: "2027-01-02T10:00:00Z" },
            { id: "d2", contractId: CONTRACT_ID, kind: "deduction", amountMinor: 500_000, balanceEffectMinor: -500_000, currencyCode: "CZK", occurredOn: "2027-12-31", reason: "Poškozené dveře", reversesTransactionId: null, createdAt: "2027-12-31T10:00:00Z" },
          ],
        }),
      },
    });

    renderApp(`/app/contracts/${CONTRACT_ID}/kauce`);
    expect(await screen.findByRole("heading", { name: "Kauce" })).toBeInTheDocument();
    expect(screen.getByText("24 000,00 Kč")).toBeInTheDocument();
    expect(screen.getByText("Poškozené dveře")).toBeInTheDocument();
    expect(screen.getByText("Srážka")).toBeInTheDocument();
  });

  it("guides an ended contract through deductions and the calculated final return", async () => {
    let capturedBody: Record<string, unknown> | undefined;
    fetchSpy = mockFetchRoutesByMethod({
      ...baseAuthHandlers(),
      [contractUrl()]: {
        GET: () => jsonResponse(contractSummary({ temporalState: "ended", endsOn: "2020-12-31" })),
      },
      [`${API_BASE_PATH}/rental-contracts/${CONTRACT_ID}/deposit-transactions`]: {
        GET: () => jsonResponse({
          requiredAmountMinor: 2_900_000, heldAmountMinor: 2_900_000, currencyCode: "CZK", transactions: [
            { id: "d1", contractId: CONTRACT_ID, kind: "receipt", amountMinor: 2_900_000, balanceEffectMinor: 2_900_000, currencyCode: "CZK", occurredOn: "2027-01-02", reason: null, reversesTransactionId: null, closingId: null, createdAt: "2027-01-02T10:00:00Z" },
          ],
        }),
      },
      [`${API_BASE_PATH}/rental-contracts/${CONTRACT_ID}/deposit-close`]: {
        POST: (init) => {
          capturedBody = JSON.parse(init?.body as string) as Record<string, unknown>;
          return jsonResponse({ id: "closing-1", ...capturedBody, transactions: [] }, 201);
        },
      },
    });
    const user = userEvent.setup();

    renderApp(`/app/contracts/${CONTRACT_ID}/kauce`);
    await screen.findByRole("heading", { name: "Kauce" });
    await user.click(screen.getByRole("button", { name: "Uzavřít kauci" }));
    const dialog = await screen.findByRole("dialog", { name: "Uzavřít kauci" });
    expect(within(dialog).getAllByText("29 000,00 Kč")).toHaveLength(2);
    await user.click(within(dialog).getByRole("button", { name: "Přidat srážku" }));
    await user.type(within(dialog).getByLabelText("Částka srážky 1"), "500");
    await user.type(within(dialog).getByLabelText("Důvod srážky 1"), "Poškozený zámek");
    expect(within(dialog).getByText("28 500,00 Kč")).toBeInTheDocument();
    await user.click(within(dialog).getByRole("button", { name: "Potvrdit uzavření" }));

    await waitFor(() => expect(capturedBody).toMatchObject({
      deductions: [{ amountMinor: 50_000, reason: "Poškozený zámek" }],
    }));
  });

  it("hides deposit closing until a terminated contract's effective end has passed", async () => {
    fetchSpy = mockFetchRoutesByMethod({
      ...baseAuthHandlers(),
      [contractUrl()]: {
        GET: () => jsonResponse(contractSummary({
          status: "terminated", temporalState: "terminated", terminatedOn: "2099-01-31",
        })),
      },
      [`${API_BASE_PATH}/rental-contracts/${CONTRACT_ID}/deposit-transactions`]: {
        GET: () => jsonResponse({
          requiredAmountMinor: 2_900_000, heldAmountMinor: 2_900_000, currencyCode: "CZK", transactions: [],
        }),
      },
    });

    renderApp(`/app/contracts/${CONTRACT_ID}/kauce`);
    await screen.findByRole("heading", { name: "Kauce" });
    expect(screen.queryByRole("button", { name: "Uzavřít kauci" })).not.toBeInTheDocument();
  });

  it("limits a guided closing to one hundred deductions", async () => {
    fetchSpy = mockFetchRoutesByMethod({
      ...baseAuthHandlers(),
      [contractUrl()]: {
        GET: () => jsonResponse(contractSummary({ temporalState: "ended", endsOn: "2020-12-31" })),
      },
      [`${API_BASE_PATH}/rental-contracts/${CONTRACT_ID}/deposit-transactions`]: {
        GET: () => jsonResponse({
          requiredAmountMinor: 2_900_000, heldAmountMinor: 2_900_000, currencyCode: "CZK", transactions: [],
        }),
      },
    });

    renderApp(`/app/contracts/${CONTRACT_ID}/kauce`);
    await screen.findByRole("heading", { name: "Kauce" });
    fireEvent.click(screen.getByRole("button", { name: "Uzavřít kauci" }));
    const dialog = await screen.findByRole("dialog", { name: "Uzavřít kauci" });
    const addDeduction = within(dialog).getByRole("button", { name: "Přidat srážku" });
    for (let index = 0; index < 100; index += 1) {
      fireEvent.click(addDeduction);
    }
    expect(within(dialog).getAllByLabelText(/Částka srážky/u)).toHaveLength(100);
    expect(addDeduction).toBeDisabled();
  }, 15_000);

  it("creates a deposit receipt from the Czech entry dialog", async () => {
    let capturedBody: Record<string, unknown> | undefined;
    fetchSpy = mockFetchRoutesByMethod({
      ...baseAuthHandlers(),
      [contractUrl()]: { GET: () => jsonResponse(contractSummary()) },
      [`${API_BASE_PATH}/rental-contracts/${CONTRACT_ID}/deposit-transactions`]: {
        GET: () => jsonResponse({ requiredAmountMinor: 2_900_000, heldAmountMinor: 0, currencyCode: "CZK", transactions: [] }),
        POST: (init) => {
          capturedBody = JSON.parse(init?.body as string) as Record<string, unknown>;
          return jsonResponse({ id: "d1", ...capturedBody }, 201);
        },
      },
    });
    const user = userEvent.setup();
    renderApp(`/app/contracts/${CONTRACT_ID}/kauce`);
    await screen.findByRole("heading", { name: "Kauce" });
    await user.click(screen.getByRole("button", { name: "Zapsat pohyb" }));
    const dialog = await screen.findByRole("dialog", { name: "Zapsat pohyb kauce" });
    await user.type(within(dialog).getByLabelText("Částka"), "29000");
    fireEvent.change(within(dialog).getByLabelText("Datum pohybu"), { target: { value: "2027-01-02" } });
    await user.click(within(dialog).getByRole("button", { name: "Uložit pohyb" }));
    await waitFor(() => expect(capturedBody).toMatchObject({ kind: "receipt", amountMinor: 2_900_000, occurredOn: "2027-01-02" }));
  });

  it("dismisses a valid deposit entry without submitting it", async () => {
    let postCalls = 0;
    fetchSpy = mockFetchRoutesByMethod({
      ...baseAuthHandlers(),
      [contractUrl()]: { GET: () => jsonResponse(contractSummary()) },
      [`${API_BASE_PATH}/rental-contracts/${CONTRACT_ID}/deposit-transactions`]: {
        GET: () => jsonResponse({ requiredAmountMinor: 2_900_000, heldAmountMinor: 0, currencyCode: "CZK", transactions: [] }),
        POST: () => { postCalls += 1; return jsonResponse({}, 201); },
      },
    });
    const user = userEvent.setup();
    renderApp(`/app/contracts/${CONTRACT_ID}/kauce`);
    await screen.findByRole("heading", { name: "Kauce" });
    await user.click(screen.getByRole("button", { name: "Zapsat pohyb" }));
    const dialog = await screen.findByRole("dialog", { name: "Zapsat pohyb kauce" });
    await user.type(within(dialog).getByLabelText("Částka"), "29000");
    await user.click(within(dialog).getByRole("button", { name: "Zrušit" }));

    expect(screen.queryByRole("dialog", { name: "Zapsat pohyb kauce" })).not.toBeInTheDocument();
    expect(postCalls).toBe(0);
  });

  it("excludes reversed transactions from category totals and explains the audit link", async () => {
    fetchSpy = mockFetchRoutesByMethod({
      ...baseAuthHandlers(),
      [contractUrl()]: { GET: () => jsonResponse(contractSummary()) },
      [`${API_BASE_PATH}/rental-contracts/${CONTRACT_ID}/deposit-transactions`]: { GET: () => jsonResponse({
        requiredAmountMinor: 2_900_000, heldAmountMinor: 0, currencyCode: "CZK", transactions: [
          { id: "d1", contractId: CONTRACT_ID, kind: "receipt", amountMinor: 2_900_000, balanceEffectMinor: 2_900_000, currencyCode: "CZK", occurredOn: "2027-01-02", reason: null, reversesTransactionId: null, createdAt: "2027-01-02T10:00:00Z" },
          { id: "d2", contractId: CONTRACT_ID, kind: "reversal", amountMinor: 2_900_000, balanceEffectMinor: -2_900_000, currencyCode: "CZK", occurredOn: "2027-01-03", reason: "Chybná platba", reversesTransactionId: "d1", createdAt: "2027-01-03T10:00:00Z" },
        ],
      }) },
    });
    renderApp(`/app/contracts/${CONTRACT_ID}/kauce`);
    await screen.findByRole("heading", { name: "Kauce" });
    expect(screen.getAllByText("0,00 Kč").length).toBeGreaterThanOrEqual(2);
    expect(screen.getByText("(stornováno)")).toBeInTheDocument();
    expect(screen.getByText("Storno: Přijetí z 2. 1. 2027")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /Stornovat přijetí/u })).not.toBeInTheDocument();
  });

  it("rejects a negative ordinary amount but accepts a signed correction", async () => {
    let capturedBody: Record<string, unknown> | undefined;
    fetchSpy = mockFetchRoutesByMethod({
      ...baseAuthHandlers(),
      [contractUrl()]: { GET: () => jsonResponse(contractSummary()) },
      [`${API_BASE_PATH}/rental-contracts/${CONTRACT_ID}/deposit-transactions`]: {
        GET: () => jsonResponse({ requiredAmountMinor: 2_900_000, heldAmountMinor: 0, currencyCode: "CZK", transactions: [] }),
        POST: (init) => { capturedBody = JSON.parse(init?.body as string) as Record<string, unknown>; return jsonResponse({ id: "d1", ...capturedBody }, 201); },
      },
    });
    const user = userEvent.setup();
    renderApp(`/app/contracts/${CONTRACT_ID}/kauce`);
    await screen.findByRole("heading", { name: "Kauce" });
    await user.click(screen.getByRole("button", { name: "Zapsat pohyb" }));
    const dialog = await screen.findByRole("dialog", { name: "Zapsat pohyb kauce" });
    await user.type(within(dialog).getByLabelText("Částka"), "-100");
    expect(within(dialog).getByRole("button", { name: "Uložit pohyb" })).toBeDisabled();
    await user.selectOptions(within(dialog).getByLabelText("Typ pohybu"), "correction");
    await user.type(within(dialog).getByLabelText("Důvod (povinný)"), "Oprava párování");
    await user.click(within(dialog).getByRole("button", { name: "Uložit pohyb" }));
    await waitFor(() => expect(capturedBody).toMatchObject({ kind: "correction", amountMinor: -10_000, reason: "Oprava párování" }));
  });

  it("submits an auditable reversal with no client-supplied amount", async () => {
    let capturedBody: Record<string, unknown> | undefined;
    fetchSpy = mockFetchRoutesByMethod({
      ...baseAuthHandlers(),
      [contractUrl()]: { GET: () => jsonResponse(contractSummary()) },
      [`${API_BASE_PATH}/rental-contracts/${CONTRACT_ID}/deposit-transactions`]: {
        GET: () => jsonResponse({ requiredAmountMinor: 2_900_000, heldAmountMinor: 2_900_000, currencyCode: "CZK", transactions: [
          { id: "d1", contractId: CONTRACT_ID, kind: "receipt", amountMinor: 2_900_000, balanceEffectMinor: 2_900_000, currencyCode: "CZK", occurredOn: "2027-01-02", reason: null, reversesTransactionId: null, createdAt: "2027-01-02T10:00:00Z" },
        ] }),
        POST: (init) => { capturedBody = JSON.parse(init?.body as string) as Record<string, unknown>; return jsonResponse({ id: "d2", ...capturedBody }, 201); },
      },
    });
    const user = userEvent.setup();
    renderApp(`/app/contracts/${CONTRACT_ID}/kauce`);
    await screen.findByRole("heading", { name: "Kauce" });
    await user.click(screen.getByRole("button", { name: /Stornovat přijetí/u }));
    const dialog = await screen.findByRole("dialog", { name: "Stornovat pohyb kauce?" });
    await user.type(within(dialog).getByLabelText("Důvod storna (povinný)"), "Duplicitní platba");
    await user.click(within(dialog).getByRole("button", { name: "Potvrdit storno" }));
    await waitFor(() => expect(capturedBody).toMatchObject({ kind: "reversal", amountMinor: null, reason: "Duplicitní platba", reversesTransactionId: "d1" }));
  });

  it("explains why correction activity can make held money differ from category cards", async () => {
    fetchSpy = mockFetchRoutesByMethod({
      ...baseAuthHandlers(),
      [contractUrl()]: { GET: () => jsonResponse(contractSummary()) },
      [`${API_BASE_PATH}/rental-contracts/${CONTRACT_ID}/deposit-transactions`]: { GET: () => jsonResponse({
        requiredAmountMinor: 2_900_000, heldAmountMinor: 100_000, currencyCode: "CZK", transactions: [
          { id: "d1", contractId: CONTRACT_ID, kind: "correction", amountMinor: 100_000, balanceEffectMinor: 100_000, currencyCode: "CZK", occurredOn: "2027-01-02", reason: "Počáteční oprava", reversesTransactionId: null, createdAt: "2027-01-02T10:00:00Z" },
        ],
      }) },
    });
    renderApp(`/app/contracts/${CONTRACT_ID}/kauce`);
    expect(await screen.findByText(/Aktuálně držená částka zahrnuje také jednu evidovanou opravu/u)).toBeInTheDocument();
  });

  it("keeps cancelled-contract deposit history read-only", async () => {
    fetchSpy = mockFetchRoutesByMethod({
      ...baseAuthHandlers(),
      [contractUrl()]: {
        GET: () => jsonResponse(contractSummary({ status: "cancelled", temporalState: "cancelled" })),
      },
      [`${API_BASE_PATH}/rental-contracts/${CONTRACT_ID}/deposit-transactions`]: {
        GET: () => jsonResponse({
          requiredAmountMinor: 2_900_000, heldAmountMinor: 2_900_000, currencyCode: "CZK",
          transactions: [
            { id: "d1", contractId: CONTRACT_ID, kind: "receipt", amountMinor: 2_900_000, balanceEffectMinor: 2_900_000, currencyCode: "CZK", occurredOn: "2027-01-02", reason: null, reversesTransactionId: null, createdAt: "2027-01-02T10:00:00Z" },
          ],
        }),
      },
    });

    renderApp(`/app/contracts/${CONTRACT_ID}/kauce`);

    await screen.findByRole("heading", { name: "Kauce" });
    expect(screen.queryByRole("button", { name: "Zapsat pohyb" })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /Stornovat přijetí/u })).not.toBeInTheDocument();
    expect(screen.getAllByText("29 000,00 Kč").length).toBeGreaterThan(0);
  });
});
