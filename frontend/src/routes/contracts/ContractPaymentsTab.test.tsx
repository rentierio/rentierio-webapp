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

function contractUrl() {
  return `${API_BASE_PATH}/rental-contracts/${CONTRACT_ID}` as const;
}

function paymentsUrl() {
  return `${API_BASE_PATH}/rental-contracts/${CONTRACT_ID}/payments` as const;
}

describe("ContractPaymentsTab", () => {
  let fetchSpy: ReturnType<typeof mockFetchRoutesByMethod> | undefined;

  afterEach(() => {
    fetchSpy?.mockRestore();
  });

  it("shows the payment list and the net received total", async () => {
    fetchSpy = mockFetchRoutesByMethod({
      ...baseAuthHandlers(),
      [contractUrl()]: { GET: () => jsonResponse(contractSummary()) },
      [paymentsUrl()]: {
        GET: () =>
          jsonResponse({
            payments: [
              {
                id: "p1",
                contractId: CONTRACT_ID,
                kind: "receipt",
                amountMinor: 1_450_000,
                currencyCode: "CZK",
                receivedOn: "2027-01-15",
                method: "bank_transfer",
                reference: "VS 2027001",
                source: "manual",
                note: null,
                reversesPaymentId: null,
                allocations: [],
                createdAt: "2027-01-15T10:00:00Z",
              },
            ],
          }),
      },
    });

    renderApp(`/app/contracts/${CONTRACT_ID}/predpisy-a-platby`);
    expect(await screen.findByRole("heading", { name: "Platby" })).toBeInTheDocument();
    expect(screen.getByText("14 500,00 Kč")).toBeInTheDocument();
    expect(screen.getByText("Bankovní převod")).toBeInTheDocument();
    expect(screen.getByText("VS/ref.: VS 2027001")).toBeInTheDocument();
  });

  it("records a manual payment from the Czech entry dialog", async () => {
    let capturedBody: Record<string, unknown> | undefined;
    fetchSpy = mockFetchRoutesByMethod({
      ...baseAuthHandlers(),
      [contractUrl()]: { GET: () => jsonResponse(contractSummary()) },
      [paymentsUrl()]: {
        GET: () => jsonResponse({ payments: [] }),
        POST: (init) => {
          capturedBody = JSON.parse(init?.body as string) as Record<string, unknown>;
          return jsonResponse(
            { id: "p1", contractId: CONTRACT_ID, kind: "receipt", allocations: [], ...capturedBody },
            201,
          );
        },
      },
    });
    const user = userEvent.setup();
    renderApp(`/app/contracts/${CONTRACT_ID}/predpisy-a-platby`);
    await screen.findByRole("heading", { name: "Platby" });
    await user.click(screen.getByRole("button", { name: "Zapsat platbu" }));
    const dialog = await screen.findByRole("dialog", { name: "Zapsat přijatou platbu" });
    await user.type(within(dialog).getByLabelText("Částka"), "14500");
    // A past date relative to the real clock, not the fixture contract's own
    // 2027 dates — the dialog's own `receivedOn <= today` check (mirroring
    // the server's `in_the_future` validation) is against the actual clock.
    fireEvent.change(within(dialog).getByLabelText("Datum přijetí"), { target: { value: "2026-01-15" } });
    await user.selectOptions(within(dialog).getByLabelText("Způsob platby"), "cash");
    await user.click(within(dialog).getByRole("button", { name: "Uložit platbu" }));

    await waitFor(() =>
      expect(capturedBody).toMatchObject({
        amountMinor: 1_450_000,
        currencyCode: "CZK",
        receivedOn: "2026-01-15",
        method: "cash",
      }),
    );
  });

  it("sends the contract's own currency, not a hardcoded one, when recording a payment", async () => {
    let capturedBody: Record<string, unknown> | undefined;
    fetchSpy = mockFetchRoutesByMethod({
      ...baseAuthHandlers(),
      [contractUrl()]: { GET: () => jsonResponse(contractSummary({ currencyCode: "EUR" })) },
      [paymentsUrl()]: {
        GET: () => jsonResponse({ payments: [] }),
        POST: (init) => {
          capturedBody = JSON.parse(init?.body as string) as Record<string, unknown>;
          return jsonResponse(
            { id: "p1", contractId: CONTRACT_ID, kind: "receipt", allocations: [], ...capturedBody },
            201,
          );
        },
      },
    });
    const user = userEvent.setup();
    renderApp(`/app/contracts/${CONTRACT_ID}/predpisy-a-platby`);
    await screen.findByRole("heading", { name: "Platby" });
    await user.click(screen.getByRole("button", { name: "Zapsat platbu" }));
    const dialog = await screen.findByRole("dialog", { name: "Zapsat přijatou platbu" });
    expect(within(dialog).getByText("Měna se přebírá ze smlouvy (EUR).")).toBeInTheDocument();
    await user.type(within(dialog).getByLabelText("Částka"), "500");
    fireEvent.change(within(dialog).getByLabelText("Datum přijetí"), { target: { value: "2026-01-15" } });
    await user.click(within(dialog).getByRole("button", { name: "Uložit platbu" }));

    await waitFor(() => expect(capturedBody).toMatchObject({ currencyCode: "EUR" }));
  });

  it("dismisses a valid payment entry without submitting it", async () => {
    let postCalls = 0;
    fetchSpy = mockFetchRoutesByMethod({
      ...baseAuthHandlers(),
      [contractUrl()]: { GET: () => jsonResponse(contractSummary()) },
      [paymentsUrl()]: {
        GET: () => jsonResponse({ payments: [] }),
        POST: () => {
          postCalls += 1;
          return jsonResponse({}, 201);
        },
      },
    });
    const user = userEvent.setup();
    renderApp(`/app/contracts/${CONTRACT_ID}/predpisy-a-platby`);
    await screen.findByRole("heading", { name: "Platby" });
    await user.click(screen.getByRole("button", { name: "Zapsat platbu" }));
    const dialog = await screen.findByRole("dialog", { name: "Zapsat přijatou platbu" });
    await user.type(within(dialog).getByLabelText("Částka"), "14500");
    await user.click(within(dialog).getByRole("button", { name: "Zrušit" }));

    expect(screen.queryByRole("dialog", { name: "Zapsat přijatou platbu" })).not.toBeInTheDocument();
    expect(postCalls).toBe(0);
  });

  it("excludes a reversed payment from the net total and explains the audit link", async () => {
    fetchSpy = mockFetchRoutesByMethod({
      ...baseAuthHandlers(),
      [contractUrl()]: { GET: () => jsonResponse(contractSummary()) },
      [paymentsUrl()]: {
        GET: () =>
          jsonResponse({
            payments: [
              {
                id: "p1",
                contractId: CONTRACT_ID,
                kind: "receipt",
                amountMinor: 1_450_000,
                currencyCode: "CZK",
                receivedOn: "2027-01-15",
                method: "bank_transfer",
                reference: null,
                source: "manual",
                note: null,
                reversesPaymentId: null,
                allocations: [],
                createdAt: "2027-01-15T10:00:00Z",
              },
              {
                id: "p2",
                contractId: CONTRACT_ID,
                kind: "reversal",
                amountMinor: -1_450_000,
                currencyCode: "CZK",
                receivedOn: "2027-01-16",
                method: null,
                reference: null,
                source: "manual",
                note: "Chybná platba",
                reversesPaymentId: "p1",
                allocations: [],
                createdAt: "2027-01-16T10:00:00Z",
              },
            ],
          }),
      },
    });

    renderApp(`/app/contracts/${CONTRACT_ID}/predpisy-a-platby`);
    await screen.findByRole("heading", { name: "Platby" });
    expect(screen.getByText("0,00 Kč")).toBeInTheDocument();
    expect(screen.getByText("(stornováno)")).toBeInTheDocument();
    expect(screen.getByText("Storno platby z 15. 1. 2027")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /Stornovat platbu/u })).not.toBeInTheDocument();
  });

  it("submits an auditable reversal with the required reason", async () => {
    let capturedBody: Record<string, unknown> | undefined;
    fetchSpy = mockFetchRoutesByMethod({
      ...baseAuthHandlers(),
      [contractUrl()]: { GET: () => jsonResponse(contractSummary()) },
      [paymentsUrl()]: {
        GET: () =>
          jsonResponse({
            payments: [
              {
                id: "p1",
                contractId: CONTRACT_ID,
                kind: "receipt",
                amountMinor: 1_450_000,
                currencyCode: "CZK",
                receivedOn: "2027-01-15",
                method: "bank_transfer",
                reference: null,
                source: "manual",
                note: null,
                reversesPaymentId: null,
                allocations: [],
                createdAt: "2027-01-15T10:00:00Z",
              },
            ],
          }),
      },
      [`${paymentsUrl()}/p1/reverse`]: {
        POST: (init) => {
          capturedBody = JSON.parse(init?.body as string) as Record<string, unknown>;
          return jsonResponse(
            {
              id: "p2",
              contractId: CONTRACT_ID,
              kind: "reversal",
              amountMinor: -1_450_000,
              currencyCode: "CZK",
              receivedOn: "2027-01-16",
              method: null,
              reference: null,
              source: "manual",
              note: capturedBody?.reason ?? null,
              reversesPaymentId: "p1",
              allocations: [],
              createdAt: "2027-01-16T10:00:00Z",
            },
            201,
          );
        },
      },
    });
    const user = userEvent.setup();
    renderApp(`/app/contracts/${CONTRACT_ID}/predpisy-a-platby`);
    await screen.findByRole("heading", { name: "Platby" });
    await user.click(screen.getByRole("button", { name: /Stornovat platbu/u }));
    const dialog = await screen.findByRole("dialog", { name: "Stornovat platbu?" });
    await user.type(within(dialog).getByLabelText("Důvod storna (povinný)"), "Duplicitní platba");
    await user.click(within(dialog).getByRole("button", { name: "Potvrdit storno" }));
    await waitFor(() => expect(capturedBody).toMatchObject({ reason: "Duplicitní platba" }));
  });

  it("keeps a cancelled contract's payment history read-only", async () => {
    fetchSpy = mockFetchRoutesByMethod({
      ...baseAuthHandlers(),
      [contractUrl()]: {
        GET: () => jsonResponse(contractSummary({ status: "cancelled", temporalState: "cancelled" })),
      },
      [paymentsUrl()]: {
        GET: () =>
          jsonResponse({
            payments: [
              {
                id: "p1",
                contractId: CONTRACT_ID,
                kind: "receipt",
                amountMinor: 1_450_000,
                currencyCode: "CZK",
                receivedOn: "2027-01-15",
                method: "cash",
                reference: null,
                source: "manual",
                note: null,
                reversesPaymentId: null,
                allocations: [],
                createdAt: "2027-01-15T10:00:00Z",
              },
            ],
          }),
      },
    });

    renderApp(`/app/contracts/${CONTRACT_ID}/predpisy-a-platby`);
    await screen.findByRole("heading", { name: "Platby" });
    expect(screen.queryByRole("button", { name: "Zapsat platbu" })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /Stornovat platbu/u })).not.toBeInTheDocument();
    expect(screen.getByText("14 500,00 Kč")).toBeInTheDocument();
  });
});
