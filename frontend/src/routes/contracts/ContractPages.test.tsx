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
    expect(screen.getByText("29 000,00 Kč")).toBeInTheDocument();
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
