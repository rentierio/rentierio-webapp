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
import { todayIsoDate } from "@/lib/date";

const CONTRACT_ID = "aaaaaaaa-2222-4222-8222-222222222222";
const PERSON_ID = "77777777-7777-4777-8777-777777777777";
const CHARGE_ID = "cccccccc-1111-4111-8111-111111111111";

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

// `validFrom` is fixed safely in the past (with no `validTo`) so this
// fixture reads as "currently effective" regardless of the real date the
// test suite happens to run on — mirroring `contractSummary`'s own use of
// fixed dates rather than the real `todayIsoDate()`.
function recurringChargeSummary(overrides: Record<string, unknown> = {}) {
  return {
    id: CHARGE_ID,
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
    ...overrides,
  };
}

function monthlyObligationSummary(overrides: Record<string, unknown> = {}) {
  return {
    id: "dddddddd-1111-4111-8111-111111111111",
    contractId: CONTRACT_ID,
    recurringChargeId: null,
    category: "rent",
    customLabel: null,
    periodStart: "2027-08-01",
    amountMinor: 1_450_000,
    currencyCode: "CZK",
    dueOn: "2027-08-15",
    participatesInSettlement: false,
    isProrated: false,
    createdAt: "2027-08-01T00:00:00Z",
    updatedAt: "2027-08-01T00:00:00Z",
    ...overrides,
  };
}

function adjustmentSummary(overrides: Record<string, unknown> = {}) {
  return {
    id: "eeeeeeee-1111-4111-8111-111111111111",
    contractId: CONTRACT_ID,
    kind: "debit",
    amountMinor: 50_000,
    currencyCode: "CZK",
    effectiveOn: "2027-08-20",
    reason: "Pokuta za pozdní platbu",
    createdAt: "2027-08-20T00:00:00Z",
    ...overrides,
  };
}

// The totals card renders each label immediately followed by its own
// amount in the same `<div>` — scoping this way (rather than an unscoped
// `getByText(amount)`) means a fixed/settleable swap bug actually fails
// the assertion instead of just relocating a string that's still present
// somewhere else on the page.
function amountFollowing(labelText: string): string | null {
  return screen.getByText(labelText, { exact: true }).nextElementSibling?.textContent ?? null;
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

describe("ContractDetailPage", () => {
  let fetchSpy: ReturnType<typeof mockFetchRoutesByMethod> | undefined;

  afterEach(() => {
    fetchSpy?.mockRestore();
  });

  it("renders full contract details and its tenant list", async () => {
    fetchSpy = mockFetchRoutesByMethod({
      ...baseAuthHandlers(),
      [`${API_BASE_PATH}/rental-contracts/${CONTRACT_ID}`]: {
        GET: () => jsonResponse(contractSummary()),
      },
    });

    renderApp(`/app/contracts/${CONTRACT_ID}`);

    expect(await screen.findByRole("heading", { name: "Dům Křižíkova · Byt 1" })).toBeInTheDocument();
    expect(screen.getByText("Číslo smlouvy: 2027-001")).toBeInTheDocument();
    expect(screen.getByText("14 500,00 Kč")).toBeInTheDocument();
    expect(screen.getAllByText("29 000,00 Kč").length).toBeGreaterThan(0);
    expect(screen.getByRole("link", { name: "Jan Novák" })).toBeInTheDocument();
    expect(screen.getByText("Hlavní kontakt")).toBeInTheDocument();
  });

  it("shows the deposit summary and immutable transaction history", async () => {
    fetchSpy = mockFetchRoutesByMethod({
      ...baseAuthHandlers(),
      [`${API_BASE_PATH}/rental-contracts/${CONTRACT_ID}`]: { GET: () => jsonResponse(contractSummary()) },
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

    renderApp(`/app/contracts/${CONTRACT_ID}`);
    expect(await screen.findByRole("heading", { name: "Kauce" })).toBeInTheDocument();
    expect(screen.getByText("24 000,00 Kč")).toBeInTheDocument();
    expect(screen.getByText("Poškozené dveře")).toBeInTheDocument();
    expect(screen.getByText("Srážka")).toBeInTheDocument();
  });

  it("guides an ended contract through deductions and the calculated final return", async () => {
    let capturedBody: Record<string, unknown> | undefined;
    fetchSpy = mockFetchRoutesByMethod({
      ...baseAuthHandlers(),
      [`${API_BASE_PATH}/rental-contracts/${CONTRACT_ID}`]: {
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

    renderApp(`/app/contracts/${CONTRACT_ID}`);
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
      [`${API_BASE_PATH}/rental-contracts/${CONTRACT_ID}`]: {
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

    renderApp(`/app/contracts/${CONTRACT_ID}`);
    await screen.findByRole("heading", { name: "Kauce" });
    expect(screen.queryByRole("button", { name: "Uzavřít kauci" })).not.toBeInTheDocument();
  });

  it("limits a guided closing to one hundred deductions", async () => {
    fetchSpy = mockFetchRoutesByMethod({
      ...baseAuthHandlers(),
      [`${API_BASE_PATH}/rental-contracts/${CONTRACT_ID}`]: {
        GET: () => jsonResponse(contractSummary({ temporalState: "ended", endsOn: "2020-12-31" })),
      },
      [`${API_BASE_PATH}/rental-contracts/${CONTRACT_ID}/deposit-transactions`]: {
        GET: () => jsonResponse({
          requiredAmountMinor: 2_900_000, heldAmountMinor: 2_900_000, currencyCode: "CZK", transactions: [],
        }),
      },
    });

    renderApp(`/app/contracts/${CONTRACT_ID}`);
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
      [`${API_BASE_PATH}/rental-contracts/${CONTRACT_ID}`]: { GET: () => jsonResponse(contractSummary()) },
      [`${API_BASE_PATH}/rental-contracts/${CONTRACT_ID}/deposit-transactions`]: {
        GET: () => jsonResponse({ requiredAmountMinor: 2_900_000, heldAmountMinor: 0, currencyCode: "CZK", transactions: [] }),
        POST: (init) => {
          capturedBody = JSON.parse(init?.body as string) as Record<string, unknown>;
          return jsonResponse({ id: "d1", ...capturedBody }, 201);
        },
      },
    });
    const user = userEvent.setup();
    renderApp(`/app/contracts/${CONTRACT_ID}`);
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
      [`${API_BASE_PATH}/rental-contracts/${CONTRACT_ID}`]: { GET: () => jsonResponse(contractSummary()) },
      [`${API_BASE_PATH}/rental-contracts/${CONTRACT_ID}/deposit-transactions`]: {
        GET: () => jsonResponse({ requiredAmountMinor: 2_900_000, heldAmountMinor: 0, currencyCode: "CZK", transactions: [] }),
        POST: () => { postCalls += 1; return jsonResponse({}, 201); },
      },
    });
    const user = userEvent.setup();
    renderApp(`/app/contracts/${CONTRACT_ID}`);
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
      [`${API_BASE_PATH}/rental-contracts/${CONTRACT_ID}`]: { GET: () => jsonResponse(contractSummary()) },
      [`${API_BASE_PATH}/rental-contracts/${CONTRACT_ID}/deposit-transactions`]: { GET: () => jsonResponse({
        requiredAmountMinor: 2_900_000, heldAmountMinor: 0, currencyCode: "CZK", transactions: [
          { id: "d1", contractId: CONTRACT_ID, kind: "receipt", amountMinor: 2_900_000, balanceEffectMinor: 2_900_000, currencyCode: "CZK", occurredOn: "2027-01-02", reason: null, reversesTransactionId: null, createdAt: "2027-01-02T10:00:00Z" },
          { id: "d2", contractId: CONTRACT_ID, kind: "reversal", amountMinor: 2_900_000, balanceEffectMinor: -2_900_000, currencyCode: "CZK", occurredOn: "2027-01-03", reason: "Chybná platba", reversesTransactionId: "d1", createdAt: "2027-01-03T10:00:00Z" },
        ],
      }) },
    });
    renderApp(`/app/contracts/${CONTRACT_ID}`);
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
      [`${API_BASE_PATH}/rental-contracts/${CONTRACT_ID}`]: { GET: () => jsonResponse(contractSummary()) },
      [`${API_BASE_PATH}/rental-contracts/${CONTRACT_ID}/deposit-transactions`]: {
        GET: () => jsonResponse({ requiredAmountMinor: 2_900_000, heldAmountMinor: 0, currencyCode: "CZK", transactions: [] }),
        POST: (init) => { capturedBody = JSON.parse(init?.body as string) as Record<string, unknown>; return jsonResponse({ id: "d1", ...capturedBody }, 201); },
      },
    });
    const user = userEvent.setup();
    renderApp(`/app/contracts/${CONTRACT_ID}`);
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
      [`${API_BASE_PATH}/rental-contracts/${CONTRACT_ID}`]: { GET: () => jsonResponse(contractSummary()) },
      [`${API_BASE_PATH}/rental-contracts/${CONTRACT_ID}/deposit-transactions`]: {
        GET: () => jsonResponse({ requiredAmountMinor: 2_900_000, heldAmountMinor: 2_900_000, currencyCode: "CZK", transactions: [
          { id: "d1", contractId: CONTRACT_ID, kind: "receipt", amountMinor: 2_900_000, balanceEffectMinor: 2_900_000, currencyCode: "CZK", occurredOn: "2027-01-02", reason: null, reversesTransactionId: null, createdAt: "2027-01-02T10:00:00Z" },
        ] }),
        POST: (init) => { capturedBody = JSON.parse(init?.body as string) as Record<string, unknown>; return jsonResponse({ id: "d2", ...capturedBody }, 201); },
      },
    });
    const user = userEvent.setup();
    renderApp(`/app/contracts/${CONTRACT_ID}`);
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
      [`${API_BASE_PATH}/rental-contracts/${CONTRACT_ID}`]: { GET: () => jsonResponse(contractSummary()) },
      [`${API_BASE_PATH}/rental-contracts/${CONTRACT_ID}/deposit-transactions`]: { GET: () => jsonResponse({
        requiredAmountMinor: 2_900_000, heldAmountMinor: 100_000, currencyCode: "CZK", transactions: [
          { id: "d1", contractId: CONTRACT_ID, kind: "correction", amountMinor: 100_000, balanceEffectMinor: 100_000, currencyCode: "CZK", occurredOn: "2027-01-02", reason: "Počáteční oprava", reversesTransactionId: null, createdAt: "2027-01-02T10:00:00Z" },
        ],
      }) },
    });
    renderApp(`/app/contracts/${CONTRACT_ID}`);
    expect(await screen.findByText(/Aktuálně držená částka zahrnuje také jednu evidovanou opravu/u)).toBeInTheDocument();
  });

  it("keeps cancelled-contract deposit history read-only", async () => {
    fetchSpy = mockFetchRoutesByMethod({
      ...baseAuthHandlers(),
      [`${API_BASE_PATH}/rental-contracts/${CONTRACT_ID}`]: {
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

    renderApp(`/app/contracts/${CONTRACT_ID}`);

    await screen.findByRole("heading", { name: "Kauce" });
    expect(screen.queryByRole("button", { name: "Zapsat pohyb" })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /Stornovat přijetí/u })).not.toBeInTheDocument();
    expect(screen.getAllByText("29 000,00 Kč").length).toBeGreaterThan(0);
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

  it("shows an empty state when a contract has no recurring charges yet", async () => {
    fetchSpy = mockFetchRoutesByMethod({
      ...baseAuthHandlers(),
      [`${API_BASE_PATH}/rental-contracts/${CONTRACT_ID}`]: { GET: () => jsonResponse(contractSummary()) },
      [`${API_BASE_PATH}/rental-contracts/${CONTRACT_ID}/recurring-charges`]: {
        GET: () => jsonResponse({ charges: [] }),
      },
    });

    renderApp(`/app/contracts/${CONTRACT_ID}`);
    await screen.findByRole("heading", { name: "Poplatky" });

    expect(await screen.findByText("Zatím žádné poplatky")).toBeInTheDocument();
  });

  it("splits the currently effective total into fixed and settleable amounts", async () => {
    fetchSpy = mockFetchRoutesByMethod({
      ...baseAuthHandlers(),
      [`${API_BASE_PATH}/rental-contracts/${CONTRACT_ID}`]: { GET: () => jsonResponse(contractSummary()) },
      [`${API_BASE_PATH}/rental-contracts/${CONTRACT_ID}/recurring-charges`]: {
        GET: () =>
          jsonResponse({
            charges: [
              // An effective `rent` charge is included so this test only
              // exercises the fixed/settleable split, not the contractual
              // rent fallback — see the dedicated fallback test below.
              recurringChargeSummary({
                id: "cccccccc-0000-4000-8000-000000000000",
                category: "rent",
                amountMinor: 1_000_000,
                participatesInSettlement: false,
              }),
              recurringChargeSummary({
                id: "cccccccc-1111-4111-8111-111111111111",
                category: "waste",
                amountMinor: 500_000,
                participatesInSettlement: false,
              }),
              recurringChargeSummary({
                id: "cccccccc-2222-4222-8222-222222222222",
                category: "water",
                amountMinor: 65_000,
                participatesInSettlement: true,
              }),
            ],
          }),
      },
    });

    renderApp(`/app/contracts/${CONTRACT_ID}`);
    await screen.findByRole("heading", { name: "Poplatky" });

    await screen.findByText("15 650,00 Kč");
    expect(amountFollowing("Pevné poplatky")).toBe("15 000,00 Kč");
    expect(amountFollowing("Zálohy k vyúčtování")).toBe("650,00 Kč");
    expect(amountFollowing("Aktuálně celkem měsíčně")).toBe("15 650,00 Kč");
    // Both the rent and waste groups are fixed.
    expect(screen.getAllByText("Pevná platba")).toHaveLength(2);
    expect(screen.getByText("Zálohová platba")).toBeInTheDocument();
  });

  it("falls back to the contract's own rent when no rent charge is effective, even with no charges at all", async () => {
    fetchSpy = mockFetchRoutesByMethod({
      ...baseAuthHandlers(),
      [`${API_BASE_PATH}/rental-contracts/${CONTRACT_ID}`]: { GET: () => jsonResponse(contractSummary()) },
      [`${API_BASE_PATH}/rental-contracts/${CONTRACT_ID}/recurring-charges`]: {
        GET: () => jsonResponse({ charges: [] }),
      },
    });

    renderApp(`/app/contracts/${CONTRACT_ID}`);
    await screen.findByRole("heading", { name: "Poplatky" });

    // contractSummary()'s default monthlyRentAmountMinor is 1_450_000 —
    // the fallback total must still show it even though the charge list
    // is empty and renders the "Zatím žádné poplatky" empty state. It
    // shows up three times: the contract card's own "Měsíční nájemné"
    // field, and the fallback-driven "Pevné poplatky" and "Aktuálně
    // celkem měsíčně" totals (settleableTotal is 0, so the grand total
    // equals the fixed one here).
    expect(await screen.findByText("Zatím žádné poplatky")).toBeInTheDocument();
    expect(screen.getAllByText("14 500,00 Kč")).toHaveLength(3);
    expect(
      screen.getByText(/Zahrnuje smluvní nájemné 14 500,00 Kč ze smlouvy/),
    ).toBeInTheDocument();
  });

  it("hides create/supersede actions on a cancelled contract, but still allows ending an open charge", async () => {
    fetchSpy = mockFetchRoutesByMethod({
      ...baseAuthHandlers(),
      [`${API_BASE_PATH}/rental-contracts/${CONTRACT_ID}`]: {
        GET: () => jsonResponse(contractSummary({ status: "cancelled", temporalState: "cancelled" })),
      },
      [`${API_BASE_PATH}/rental-contracts/${CONTRACT_ID}/recurring-charges`]: {
        GET: () => jsonResponse({ charges: [recurringChargeSummary()] }),
      },
    });

    renderApp(`/app/contracts/${CONTRACT_ID}`);
    await screen.findByText("Vodné a stočné", { selector: "span" });

    // A cancelled contract can never receive a new charge — `create` and
    // `supersede` both reject it outright — but `end` stays allowed
    // (closing out a charge that predates a since-cancelled contract).
    expect(screen.queryByRole("button", { name: "Přidat poplatek" })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Upravit" })).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Ukončit" })).toBeInTheDocument();
  });

  it("shows a zero total for a contract that already ended, even with an open-ended charge", async () => {
    fetchSpy = mockFetchRoutesByMethod({
      ...baseAuthHandlers(),
      [`${API_BASE_PATH}/rental-contracts/${CONTRACT_ID}`]: {
        GET: () =>
          jsonResponse(
            contractSummary({
              status: "terminated",
              temporalState: "terminated",
              startsOn: "2020-01-01",
              terminatedOn: "2020-06-30",
            }),
          ),
      },
      [`${API_BASE_PATH}/rental-contracts/${CONTRACT_ID}/recurring-charges`]: {
        // validFrom "2020-01-01", validTo null — "effective by date" forever
        // if the contract's own temporal state weren't consulted too.
        GET: () => jsonResponse({ charges: [recurringChargeSummary()] }),
      },
    });

    renderApp(`/app/contracts/${CONTRACT_ID}`);
    await screen.findByRole("heading", { name: "Poplatky" });

    expect(amountFollowing("Aktuálně celkem měsíčně")).toBe("0,00 Kč");
    expect(
      screen.getByText("Smlouva aktuálně neprobíhá, poplatky se momentálně neúčtují."),
    ).toBeInTheDocument();
  });

  it("keeps a charge's settlement classification visible after it has been ended", async () => {
    fetchSpy = mockFetchRoutesByMethod({
      ...baseAuthHandlers(),
      [`${API_BASE_PATH}/rental-contracts/${CONTRACT_ID}`]: { GET: () => jsonResponse(contractSummary()) },
      [`${API_BASE_PATH}/rental-contracts/${CONTRACT_ID}/recurring-charges`]: {
        GET: () =>
          jsonResponse({
            charges: [recurringChargeSummary({ participatesInSettlement: true, validTo: "2020-06-30" })],
          }),
      },
    });

    renderApp(`/app/contracts/${CONTRACT_ID}`);
    await screen.findByText("Vodné a stočné", { selector: "span" });

    // No open version remains, so `openVersion` is undefined — the badge
    // must still reflect the ended version's own participatesInSettlement
    // rather than defaulting to "Pevná platba".
    expect(screen.getByText("Zálohová platba")).toBeInTheDocument();
    expect(screen.queryByText("Pevná platba")).not.toBeInTheDocument();
  });

  it("defaults the supersede dialog to today, not the old version's own start, for a long-running charge", async () => {
    fetchSpy = mockFetchRoutesByMethod({
      ...baseAuthHandlers(),
      [`${API_BASE_PATH}/rental-contracts/${CONTRACT_ID}`]: { GET: () => jsonResponse(contractSummary()) },
      [`${API_BASE_PATH}/rental-contracts/${CONTRACT_ID}/recurring-charges`]: {
        GET: () => jsonResponse({ charges: [recurringChargeSummary({ validFrom: "2020-01-01" })] }),
      },
    });
    const user = userEvent.setup();

    renderApp(`/app/contracts/${CONTRACT_ID}`);
    await screen.findByText("Vodné a stočné", { selector: "span" });

    await user.click(screen.getByRole("button", { name: "Upravit" }));
    const dialog = await screen.findByRole("dialog", { name: "Upravit poplatek: Vodné a stočné" });

    // Defaulting to validFrom + 1 day (2020-01-02) would retroactively
    // backdate nearly the entire history the moment a user accepts the
    // default — today is the only genuinely forward-looking choice here.
    expect(within(dialog).getByLabelText("Platí od")).toHaveValue(todayIsoDate());
  });

  it("adds a new recurring charge through the dialog", async () => {
    let createBody: Record<string, unknown> | undefined;
    fetchSpy = mockFetchRoutesByMethod({
      ...baseAuthHandlers(),
      [`${API_BASE_PATH}/rental-contracts/${CONTRACT_ID}`]: { GET: () => jsonResponse(contractSummary()) },
      [`${API_BASE_PATH}/rental-contracts/${CONTRACT_ID}/recurring-charges`]: {
        GET: () => jsonResponse({ charges: [] }),
        POST: (init) => {
          createBody = init?.body ? (JSON.parse(init.body as string) as Record<string, unknown>) : undefined;
          return jsonResponse(recurringChargeSummary(), 201);
        },
      },
    });
    const user = userEvent.setup();

    renderApp(`/app/contracts/${CONTRACT_ID}`);
    await screen.findByText("Zatím žádné poplatky");

    await user.click(screen.getByRole("button", { name: "Přidat poplatek" }));
    const dialog = await screen.findByRole("dialog", { name: "Přidat poplatek" });
    await user.selectOptions(within(dialog).getByLabelText("Kategorie poplatku"), "water");
    await user.type(within(dialog).getByLabelText("Částka (Kč)"), "650");
    fireEvent.change(within(dialog).getByLabelText("Platí od"), { target: { value: "2027-01-01" } });
    await user.click(within(dialog).getByRole("button", { name: "Přidat poplatek" }));

    await waitFor(() =>
      expect(screen.queryByRole("dialog", { name: "Přidat poplatek" })).not.toBeInTheDocument(),
    );
    expect(createBody).toMatchObject({
      category: "water",
      customLabel: null,
      amountMinor: 65_000,
      currencyCode: "CZK",
      validFrom: "2027-01-01",
    });
  });

  it("surfaces a Czech message when a new charge's validFrom precedes the contract's start", async () => {
    fetchSpy = mockFetchRoutesByMethod({
      ...baseAuthHandlers(),
      [`${API_BASE_PATH}/rental-contracts/${CONTRACT_ID}`]: { GET: () => jsonResponse(contractSummary()) },
      [`${API_BASE_PATH}/rental-contracts/${CONTRACT_ID}/recurring-charges`]: {
        GET: () => jsonResponse({ charges: [] }),
        POST: () =>
          jsonResponse(
            {
              error: {
                code: "validation_failed",
                message: "invalid",
                details: {
                  fields: [
                    {
                      field: "validFrom",
                      code: "before_contract_start",
                      message: "validFrom must not be before the contract's startsOn.",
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
    await screen.findByText("Zatím žádné poplatky");

    await user.click(screen.getByRole("button", { name: "Přidat poplatek" }));
    const dialog = await screen.findByRole("dialog", { name: "Přidat poplatek" });
    await user.selectOptions(within(dialog).getByLabelText("Kategorie poplatku"), "water");
    await user.type(within(dialog).getByLabelText("Částka (Kč)"), "650");
    fireEvent.change(within(dialog).getByLabelText("Platí od"), { target: { value: "2026-01-01" } });
    await user.click(within(dialog).getByRole("button", { name: "Přidat poplatek" }));

    expect(
      await within(dialog).findByText("Datum nesmí předcházet datu zahájení nájmu."),
    ).toBeInTheDocument();
    expect(
      screen.queryByText("validFrom must not be before the contract's startsOn."),
    ).not.toBeInTheDocument();
  });

  it("supersedes a charge's open version, keeping the closed one visible in history", async () => {
    let charges: Record<string, unknown>[] = [recurringChargeSummary()];
    let supersedeBody: Record<string, unknown> | undefined;
    fetchSpy = mockFetchRoutesByMethod({
      ...baseAuthHandlers(),
      [`${API_BASE_PATH}/rental-contracts/${CONTRACT_ID}`]: { GET: () => jsonResponse(contractSummary()) },
      [`${API_BASE_PATH}/rental-contracts/${CONTRACT_ID}/recurring-charges`]: {
        GET: () => jsonResponse({ charges }),
      },
      [`${API_BASE_PATH}/rental-contracts/${CONTRACT_ID}/recurring-charges/${CHARGE_ID}/supersede`]: {
        POST: (init) => {
          supersedeBody = init?.body ? (JSON.parse(init.body as string) as Record<string, unknown>) : undefined;
          const previous = recurringChargeSummary({ validTo: "2027-01-31" });
          const current = recurringChargeSummary({
            id: "cccccccc-2222-4222-8222-222222222222",
            amountMinor: 70_000,
            validFrom: "2027-02-01",
            validTo: null,
          });
          charges = [previous, current];
          return jsonResponse({ previous, current });
        },
      },
    });
    const user = userEvent.setup();

    renderApp(`/app/contracts/${CONTRACT_ID}`);
    // Scoped to a <span>: the "Přidat poplatek" dialog (always mounted,
    // just closed) has its own "Vodné a stočné" text in a hidden <option>,
    // which an unscoped query would ambiguously also match.
    await screen.findByText("Vodné a stočné", { selector: "span" });

    await user.click(screen.getByRole("button", { name: "Upravit" }));
    const dialog = await screen.findByRole("dialog", { name: "Upravit poplatek: Vodné a stočné" });
    await user.clear(within(dialog).getByLabelText("Částka (Kč)"));
    await user.type(within(dialog).getByLabelText("Částka (Kč)"), "700");
    fireEvent.change(within(dialog).getByLabelText("Platí od"), { target: { value: "2027-02-01" } });
    await user.click(within(dialog).getByRole("button", { name: "Uložit změny" }));

    await waitFor(() =>
      expect(screen.queryByRole("dialog", { name: "Upravit poplatek: Vodné a stočné" })).not.toBeInTheDocument(),
    );
    expect(supersedeBody).toMatchObject({ amountMinor: 70_000, validFrom: "2027-02-01" });
    // Matched with the " ·" delimiter that follows the amount in a version
    // row (unlike the totals card's bare "650,00 Kč", which the closed
    // version still contributes to since it remains effective today).
    expect(await screen.findByText(/700,00 Kč ·/)).toBeInTheDocument();
    expect(screen.getByText(/650,00 Kč ·/)).toBeInTheDocument();
    expect(screen.getByText("Historie")).toBeInTheDocument();
  });

  it("ends a charge's open version with no replacement", async () => {
    let charges: Record<string, unknown>[] = [recurringChargeSummary()];
    let endBody: Record<string, unknown> | undefined;
    fetchSpy = mockFetchRoutesByMethod({
      ...baseAuthHandlers(),
      [`${API_BASE_PATH}/rental-contracts/${CONTRACT_ID}`]: { GET: () => jsonResponse(contractSummary()) },
      [`${API_BASE_PATH}/rental-contracts/${CONTRACT_ID}/recurring-charges`]: {
        GET: () => jsonResponse({ charges }),
      },
      [`${API_BASE_PATH}/rental-contracts/${CONTRACT_ID}/recurring-charges/${CHARGE_ID}/end`]: {
        POST: (init) => {
          endBody = init?.body ? (JSON.parse(init.body as string) as Record<string, unknown>) : undefined;
          const ended = recurringChargeSummary({ validTo: "2027-06-30" });
          charges = [ended];
          return jsonResponse(ended);
        },
      },
    });
    const user = userEvent.setup();

    renderApp(`/app/contracts/${CONTRACT_ID}`);
    // Scoped to a <span>: the "Přidat poplatek" dialog (always mounted,
    // just closed) has its own "Vodné a stočné" text in a hidden <option>,
    // which an unscoped query would ambiguously also match.
    await screen.findByText("Vodné a stočné", { selector: "span" });

    // Scoped to the charge's own card: the contract detail page's header
    // also has an "Ukončit" button (terminating the contract itself), so a
    // page-wide query would be ambiguous.
    const chargeCard = screen
      .getByText("Vodné a stočné", { selector: "span" })
      .closest("li") as HTMLElement;
    await user.click(within(chargeCard).getByRole("button", { name: "Ukončit" }));
    const dialog = await screen.findByRole("dialog", { name: "Ukončit poplatek: Vodné a stočné?" });
    fireEvent.change(within(dialog).getByLabelText("Platí do"), { target: { value: "2027-06-30" } });
    await user.click(within(dialog).getByRole("button", { name: "Ukončit poplatek" }));

    await waitFor(() =>
      expect(screen.queryByRole("dialog", { name: "Ukončit poplatek: Vodné a stočné?" })).not.toBeInTheDocument(),
    );
    expect(endBody).toEqual({ validTo: "2027-06-30" });
    // No open version remains, so there is nothing left to act on.
    expect(within(chargeCard).queryByRole("button", { name: "Upravit" })).not.toBeInTheDocument();
    expect(within(chargeCard).queryByRole("button", { name: "Ukončit" })).not.toBeInTheDocument();
  });

  it("shows empty states for the obligation timeline and adjustments before anything exists", async () => {
    fetchSpy = mockFetchRoutesByMethod({
      ...baseAuthHandlers(),
      [`${API_BASE_PATH}/rental-contracts/${CONTRACT_ID}`]: { GET: () => jsonResponse(contractSummary()) },
      [`${API_BASE_PATH}/rental-contracts/${CONTRACT_ID}/obligations`]: {
        GET: () => jsonResponse({ obligations: [] }),
      },
      [`${API_BASE_PATH}/rental-contracts/${CONTRACT_ID}/adjustments`]: {
        GET: () => jsonResponse({ adjustments: [] }),
      },
    });

    renderApp(`/app/contracts/${CONTRACT_ID}`);
    await screen.findByRole("heading", { name: "Časová osa poplatků" });

    expect(screen.getByText("Zatím žádné úpravy")).toBeInTheDocument();
    expect(screen.getByText("Zatím bez dat", { exact: false })).toBeInTheDocument();
  });

  it("generates monthly obligations for the chosen month and shows the breakdown", async () => {
    let capturedBody: Record<string, unknown> | undefined;
    let generated: Record<string, unknown>[] = [];
    fetchSpy = mockFetchRoutesByMethod({
      ...baseAuthHandlers(),
      [`${API_BASE_PATH}/rental-contracts/${CONTRACT_ID}`]: { GET: () => jsonResponse(contractSummary()) },
      [`${API_BASE_PATH}/rental-contracts/${CONTRACT_ID}/adjustments`]: {
        GET: () => jsonResponse({ adjustments: [] }),
      },
      [`${API_BASE_PATH}/rental-contracts/${CONTRACT_ID}/obligations`]: {
        GET: () => jsonResponse({ obligations: generated }),
      },
      [`${API_BASE_PATH}/rental-contracts/${CONTRACT_ID}/obligations/generate`]: {
        POST: (init) => {
          capturedBody = JSON.parse(init?.body as string) as Record<string, unknown>;
          generated = [monthlyObligationSummary()];
          return jsonResponse({ obligations: generated });
        },
      },
    });
    const user = userEvent.setup();

    renderApp(`/app/contracts/${CONTRACT_ID}`);
    await screen.findByRole("heading", { name: "Časová osa poplatků" });

    fireEvent.change(screen.getByLabelText("Měsíc"), { target: { value: "2027-08" } });
    await user.click(screen.getByRole("button", { name: "Vygenerovat" }));

    await waitFor(() => expect(capturedBody).toEqual({ period: "2027-08-01" }));
    expect(await screen.findByText("Nájemné")).toBeInTheDocument();
    expect(screen.getByText("Smluvní nájemné")).toBeInTheDocument();
    expect(screen.getAllByText("14 500,00 Kč").length).toBeGreaterThan(0);
  });

  it("creates a one-off debit adjustment through the dialog", async () => {
    let capturedBody: Record<string, unknown> | undefined;
    let adjustments: Record<string, unknown>[] = [];
    fetchSpy = mockFetchRoutesByMethod({
      ...baseAuthHandlers(),
      [`${API_BASE_PATH}/rental-contracts/${CONTRACT_ID}`]: { GET: () => jsonResponse(contractSummary()) },
      [`${API_BASE_PATH}/rental-contracts/${CONTRACT_ID}/obligations`]: {
        GET: () => jsonResponse({ obligations: [] }),
      },
      [`${API_BASE_PATH}/rental-contracts/${CONTRACT_ID}/adjustments`]: {
        GET: () => jsonResponse({ adjustments }),
        POST: (init) => {
          capturedBody = JSON.parse(init?.body as string) as Record<string, unknown>;
          const created = adjustmentSummary({ id: "new-adjustment", ...capturedBody });
          adjustments = [created];
          return jsonResponse(created, 201);
        },
      },
    });
    const user = userEvent.setup();

    renderApp(`/app/contracts/${CONTRACT_ID}`);
    await screen.findByRole("heading", { name: "Jednorázové úpravy" });
    await screen.findByText("Zatím žádné úpravy");

    await user.click(screen.getByRole("button", { name: "Přidat úpravu" }));
    const dialog = await screen.findByRole("dialog", { name: "Přidat jednorázovou úpravu" });
    await user.type(within(dialog).getByLabelText("Částka"), "500");
    fireEvent.change(within(dialog).getByLabelText("Datum účinnosti"), {
      target: { value: "2027-08-20" },
    });
    await user.type(within(dialog).getByLabelText("Důvod (povinný)"), "Pokuta za pozdní platbu");
    await user.click(within(dialog).getByRole("button", { name: "Uložit úpravu" }));

    await waitFor(() =>
      expect(capturedBody).toMatchObject({
        kind: "debit",
        amountMinor: 50_000,
        currencyCode: "CZK",
        effectiveOn: "2027-08-20",
        reason: "Pokuta za pozdní platbu",
      }),
    );
    // Scoped to a <p>: the "Přidat úpravu" dialog stays mounted (just
    // closed) with its textarea still holding the typed reason, which an
    // unscoped query would ambiguously also match.
    expect(await screen.findByText("Pokuta za pozdní platbu", { selector: "p" })).toBeInTheDocument();
    expect(screen.queryByRole("dialog", { name: "Přidat jednorázovou úpravu" })).not.toBeInTheDocument();
  });

  it("surfaces a Czech message when a new adjustment's effectiveOn precedes the contract's start", async () => {
    fetchSpy = mockFetchRoutesByMethod({
      ...baseAuthHandlers(),
      [`${API_BASE_PATH}/rental-contracts/${CONTRACT_ID}`]: { GET: () => jsonResponse(contractSummary()) },
      [`${API_BASE_PATH}/rental-contracts/${CONTRACT_ID}/obligations`]: {
        GET: () => jsonResponse({ obligations: [] }),
      },
      [`${API_BASE_PATH}/rental-contracts/${CONTRACT_ID}/adjustments`]: {
        GET: () => jsonResponse({ adjustments: [] }),
        POST: () =>
          jsonResponse(
            {
              error: {
                code: "validation_failed",
                message: "invalid",
                details: {
                  fields: [
                    {
                      field: "effectiveOn",
                      code: "before_contract_start",
                      message: "effectiveOn must not be before the contract's startsOn.",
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
    await screen.findByRole("heading", { name: "Jednorázové úpravy" });

    await user.click(screen.getByRole("button", { name: "Přidat úpravu" }));
    const dialog = await screen.findByRole("dialog", { name: "Přidat jednorázovou úpravu" });
    await user.type(within(dialog).getByLabelText("Částka"), "500");
    fireEvent.change(within(dialog).getByLabelText("Datum účinnosti"), {
      target: { value: "2026-12-31" },
    });
    await user.type(within(dialog).getByLabelText("Důvod (povinný)"), "Test");
    await user.click(within(dialog).getByRole("button", { name: "Uložit úpravu" }));

    expect(
      await within(dialog).findByText("Datum účinnosti nesmí předcházet datu zahájení nájmu."),
    ).toBeInTheDocument();
    expect(
      screen.queryByText("effectiveOn must not be before the contract's startsOn."),
    ).not.toBeInTheDocument();
  });

  it("shows expected totals by month combining generated obligations and adjustments", async () => {
    fetchSpy = mockFetchRoutesByMethod({
      ...baseAuthHandlers(),
      [`${API_BASE_PATH}/rental-contracts/${CONTRACT_ID}`]: { GET: () => jsonResponse(contractSummary()) },
      [`${API_BASE_PATH}/rental-contracts/${CONTRACT_ID}/obligations`]: {
        GET: () => jsonResponse({ obligations: [monthlyObligationSummary()] }),
      },
      [`${API_BASE_PATH}/rental-contracts/${CONTRACT_ID}/adjustments`]: {
        GET: () =>
          jsonResponse({
            adjustments: [
              adjustmentSummary({ kind: "debit", amountMinor: 50_000, effectiveOn: "2027-08-10" }),
              adjustmentSummary({
                id: "eeeeeeee-2222-4222-8222-222222222222",
                kind: "credit",
                amountMinor: 20_000,
                effectiveOn: "2027-08-20",
              }),
            ],
          }),
      },
    });

    renderApp(`/app/contracts/${CONTRACT_ID}`);
    await screen.findByRole("heading", { name: "Očekávané celkové částky" });

    // 1 450 000 minor (rent fallback) + 50 000 (debit) - 20 000 (credit)
    // = 1 480 000 minor = 14 800,00 Kč.
    expect(await screen.findByText("14 800,00 Kč")).toBeInTheDocument();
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
