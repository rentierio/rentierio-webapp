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
import { utcTodayIsoDate } from "@/lib/date";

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

function accountSummaryUrl(asOf: string = utcTodayIsoDate()) {
  return `${API_BASE_PATH}/rental-contracts/${CONTRACT_ID}/account-summary?asOf=${asOf}` as const;
}

function zeroAccountSummary(overrides: Record<string, unknown> = {}) {
  return {
    asOf: utcTodayIsoDate(),
    expectedAmountMinor: 0,
    paidAmountMinor: 0,
    overdueAmountMinor: 0,
    prepaidAmountMinor: 0,
    unallocatedAmountMinor: 0,
    periods: [],
    ...overrides,
  };
}

/** `baseAuthHandlers()` plus a default all-zero account summary — every
 * test on this tab renders `AccountSummarySection` alongside
 * `PaymentsSection` now, so every one of them needs *some* mock for its
 * `GET .../account-summary` request, not just the tests that actually
 * assert something about it. */
function commonHandlers() {
  return {
    ...baseAuthHandlers(),
    [accountSummaryUrl()]: { GET: () => jsonResponse(zeroAccountSummary()) },
  };
}

function contractUrl() {
  return `${API_BASE_PATH}/rental-contracts/${CONTRACT_ID}` as const;
}

function paymentsUrl() {
  return `${API_BASE_PATH}/rental-contracts/${CONTRACT_ID}/payments` as const;
}

function reallocateUrl(paymentId: string) {
  return `${paymentsUrl()}/${paymentId}/reallocate` as const;
}

function reallocationsUrl(paymentId: string) {
  return `${paymentsUrl()}/${paymentId}/reallocations` as const;
}

function allocationPeriodsUrl(paymentId: string) {
  return `${API_BASE_PATH}/rental-contracts/${CONTRACT_ID}/payment-allocation-periods?paymentId=${paymentId}` as const;
}

describe("ContractPaymentsTab", () => {
  let fetchSpy: ReturnType<typeof mockFetchRoutesByMethod> | undefined;

  afterEach(() => {
    fetchSpy?.mockRestore();
  });

  it("shows the payment list and the net received total", async () => {
    fetchSpy = mockFetchRoutesByMethod({
      ...commonHandlers(),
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
      ...commonHandlers(),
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
      ...commonHandlers(),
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
      ...commonHandlers(),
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
      ...commonHandlers(),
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
    // Scoped to "Celkem přijato" specifically — the account summary above
    // it (all-zero here, via `commonHandlers()`'s default) also renders
    // several "0,00 Kč" stat tiles of its own.
    expect(screen.getByText("Celkem přijato").nextElementSibling).toHaveTextContent("0,00 Kč");
    expect(screen.getByText("(stornováno)")).toBeInTheDocument();
    expect(screen.getByText("Storno platby z 15. 1. 2027")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /Stornovat platbu/u })).not.toBeInTheDocument();
  });

  it("submits an auditable reversal with the required reason", async () => {
    let capturedBody: Record<string, unknown> | undefined;
    fetchSpy = mockFetchRoutesByMethod({
      ...commonHandlers(),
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
      ...commonHandlers(),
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

  it("shows a payment's allocated period and unallocated remainder", async () => {
    fetchSpy = mockFetchRoutesByMethod({
      ...commonHandlers(),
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
                receivedOn: "2027-03-15",
                method: "bank_transfer",
                reference: null,
                source: "manual",
                note: null,
                reversesPaymentId: null,
                allocations: [{ periodStart: "2027-03-01", amountMinor: 500_000 }],
                createdAt: "2027-03-15T10:00:00Z",
              },
            ],
          }),
      },
    });

    renderApp(`/app/contracts/${CONTRACT_ID}/predpisy-a-platby`);
    await screen.findByRole("heading", { name: "Platby" });
    expect(screen.getByText("Alokace: 1. 3. 2027: 5 000,00 Kč")).toBeInTheDocument();
    expect(screen.getByText("Nealokováno: 9 500,00 Kč")).toBeInTheDocument();
  });

  it("reallocates a payment to a different period via the dialog", async () => {
    let capturedBody: Record<string, unknown> | undefined;
    fetchSpy = mockFetchRoutesByMethod({
      ...commonHandlers(),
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
                receivedOn: "2027-03-15",
                method: "bank_transfer",
                reference: null,
                source: "manual",
                note: null,
                reversesPaymentId: null,
                allocations: [{ periodStart: "2027-03-01", amountMinor: 1_450_000 }],
                createdAt: "2027-03-15T10:00:00Z",
              },
            ],
          }),
      },
      [allocationPeriodsUrl("p1")]: {
        GET: () =>
          jsonResponse({
            periods: [
              { periodStart: "2027-03-01", expectedAmountMinor: 1_450_000, allocatedAmountMinor: 1_450_000 },
              { periodStart: "2027-04-01", expectedAmountMinor: 1_450_000, allocatedAmountMinor: 0 },
            ],
          }),
      },
      [reallocateUrl("p1")]: {
        POST: (init) => {
          capturedBody = JSON.parse(init?.body as string) as Record<string, unknown>;
          return jsonResponse({
            id: "p1",
            contractId: CONTRACT_ID,
            kind: "receipt",
            amountMinor: 1_450_000,
            currencyCode: "CZK",
            receivedOn: "2027-03-15",
            method: "bank_transfer",
            reference: null,
            source: "manual",
            note: null,
            reversesPaymentId: null,
            allocations: [{ periodStart: "2027-04-01", amountMinor: 1_450_000 }],
            createdAt: "2027-03-15T10:00:00Z",
          });
        },
      },
    });

    const user = userEvent.setup();
    renderApp(`/app/contracts/${CONTRACT_ID}/predpisy-a-platby`);
    await screen.findByRole("heading", { name: "Platby" });
    await user.click(screen.getByRole("button", { name: /Přealokovat platbu/u }));
    const dialog = await screen.findByRole("dialog", { name: "Přealokovat platbu" });

    const marchInput = within(dialog).getByLabelText("Období od 1. 3. 2027");
    expect(marchInput).toHaveValue("14500,00");
    await user.clear(marchInput);
    const aprilInput = within(dialog).getByLabelText("Období od 1. 4. 2027");
    await user.type(aprilInput, "14500,00");
    await user.type(within(dialog).getByLabelText("Důvod přealokace (povinný)"), "Bylo to za duben");
    await user.click(within(dialog).getByRole("button", { name: "Uložit přealokaci" }));

    await waitFor(() =>
      expect(capturedBody).toMatchObject({
        reason: "Bylo to za duben",
        allocations: [{ periodStart: "2027-04-01", amountMinor: 1_450_000 }],
      }),
    );
    await waitFor(() =>
      expect(screen.queryByRole("dialog", { name: "Přealokovat platbu" })).not.toBeInTheDocument(),
    );
  });

  it("shows a server error when a reallocation would not change anything", async () => {
    fetchSpy = mockFetchRoutesByMethod({
      ...commonHandlers(),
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
                receivedOn: "2027-03-15",
                method: "bank_transfer",
                reference: null,
                source: "manual",
                note: null,
                reversesPaymentId: null,
                allocations: [{ periodStart: "2027-03-01", amountMinor: 1_450_000 }],
                createdAt: "2027-03-15T10:00:00Z",
              },
            ],
          }),
      },
      [allocationPeriodsUrl("p1")]: {
        GET: () =>
          jsonResponse({
            periods: [
              { periodStart: "2027-03-01", expectedAmountMinor: 1_450_000, allocatedAmountMinor: 1_450_000 },
            ],
          }),
      },
      [reallocateUrl("p1")]: {
        POST: () =>
          jsonResponse(
            { error: { code: "payment_reallocation_unchanged", message: "This reallocation would not change anything." } },
            409,
          ),
      },
    });

    const user = userEvent.setup();
    renderApp(`/app/contracts/${CONTRACT_ID}/predpisy-a-platby`);
    await screen.findByRole("heading", { name: "Platby" });
    await user.click(screen.getByRole("button", { name: /Přealokovat platbu/u }));
    const dialog = await screen.findByRole("dialog", { name: "Přealokovat platbu" });
    await user.type(within(dialog).getByLabelText("Důvod přealokace (povinný)"), "Zkouška");
    await user.click(within(dialog).getByRole("button", { name: "Uložit přealokaci" }));

    expect(await screen.findByText("Zvolené rozdělení je stejné jako současné.")).toBeInTheDocument();
  });

  it("shows a payment's reallocation history once the disclosure is opened", async () => {
    fetchSpy = mockFetchRoutesByMethod({
      ...commonHandlers(),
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
                receivedOn: "2027-03-15",
                method: "bank_transfer",
                reference: null,
                source: "manual",
                note: null,
                reversesPaymentId: null,
                allocations: [{ periodStart: "2027-04-01", amountMinor: 1_450_000 }],
                createdAt: "2027-03-15T10:00:00Z",
              },
            ],
          }),
      },
      [reallocationsUrl("p1")]: {
        GET: () =>
          jsonResponse({
            reallocations: [
              {
                id: "r1",
                reason: "Bylo to za duben",
                before: [{ periodStart: "2027-03-01", amountMinor: 1_450_000 }],
                after: [{ periodStart: "2027-04-01", amountMinor: 1_450_000 }],
                createdAt: "2027-03-20T10:00:00Z",
              },
            ],
          }),
      },
    });

    const user = userEvent.setup();
    renderApp(`/app/contracts/${CONTRACT_ID}/predpisy-a-platby`);
    await screen.findByRole("heading", { name: "Platby" });
    await user.click(
      screen.getByRole("button", { name: "Historie přealokací platby ze dne 15. 3. 2027" }),
    );

    const entry = await screen.findByText(/Bylo to za duben/u);
    expect(entry.closest("li")?.textContent).toBe(
      "20. 3. 2027 — Bylo to za duben (1. 3. 2027: 14 500,00 Kč → 1. 4. 2027: 14 500,00 Kč)",
    );
  });

  it("shows a retry option when the reallocation dialog's periods fail to load", async () => {
    let periodsCallCount = 0;
    fetchSpy = mockFetchRoutesByMethod({
      ...commonHandlers(),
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
                receivedOn: "2027-03-15",
                method: "bank_transfer",
                reference: null,
                source: "manual",
                note: null,
                reversesPaymentId: null,
                allocations: [{ periodStart: "2027-03-01", amountMinor: 1_450_000 }],
                createdAt: "2027-03-15T10:00:00Z",
              },
            ],
          }),
      },
      [allocationPeriodsUrl("p1")]: {
        GET: () => {
          periodsCallCount += 1;
          if (periodsCallCount === 1) {
            return jsonResponse(
              { error: { code: "unknown_error", message: "Request failed." } },
              500,
            );
          }
          return jsonResponse({
            periods: [
              { periodStart: "2027-03-01", expectedAmountMinor: 1_450_000, allocatedAmountMinor: 1_450_000 },
            ],
          });
        },
      },
    });

    const user = userEvent.setup();
    renderApp(`/app/contracts/${CONTRACT_ID}/predpisy-a-platby`);
    await screen.findByRole("heading", { name: "Platby" });
    await user.click(screen.getByRole("button", { name: /Přealokovat platbu/u }));
    const dialog = await screen.findByRole("dialog", { name: "Přealokovat platbu" });

    expect(
      await within(dialog).findByText("Dostupná období se nepodařilo načíst."),
    ).toBeInTheDocument();
    const retryButton = within(dialog).getByRole("button", { name: "Zkusit znovu" });
    await user.click(retryButton);

    expect(await within(dialog).findByLabelText("Období od 1. 3. 2027")).toBeInTheDocument();
    expect(periodsCallCount).toBe(2);
  });

  it("shows the account summary's headline figures and period ledger", async () => {
    fetchSpy = mockFetchRoutesByMethod({
      ...baseAuthHandlers(),
      [contractUrl()]: { GET: () => jsonResponse(contractSummary()) },
      [paymentsUrl()]: { GET: () => jsonResponse({ payments: [] }) },
      [accountSummaryUrl()]: {
        GET: () =>
          jsonResponse(
            zeroAccountSummary({
              expectedAmountMinor: 1_450_000,
              paidAmountMinor: 500_000,
              overdueAmountMinor: 950_000,
              periods: [
                {
                  periodStart: "2027-03-01",
                  dueOn: "2027-03-15",
                  currencyCode: "CZK",
                  expectedAmountMinor: 1_450_000,
                  paidAmountMinor: 500_000,
                  status: "overdue",
                },
              ],
            }),
          ),
      },
    });

    renderApp(`/app/contracts/${CONTRACT_ID}/predpisy-a-platby`);
    // The "Stav účtu" heading itself renders immediately (the date picker
    // above it stays visible and interactive while data loads/reloads),
    // so waiting on it alone would race the account-summary fetch — wait
    // on the period ledger table (data-dependent) instead.
    const table = await screen.findByRole("table", { name: "Přehled období" });
    expect(within(screen.getByRole("group", { name: "Očekáváno" })).getByText("14 500,00 Kč")).toBeInTheDocument();
    expect(within(screen.getByRole("group", { name: "Přijato" })).getByText("5 000,00 Kč")).toBeInTheDocument();
    expect(
      within(screen.getByRole("group", { name: "Po splatnosti" })).getByText("9 500,00 Kč"),
    ).toBeInTheDocument();
    expect(within(table).getByText("15. 3. 2027")).toBeInTheDocument();
    expect(within(table).getByText("Po splatnosti")).toBeInTheDocument();
  });

  it("refetches the account summary when a different date is chosen", async () => {
    const requestedAsOf: string[] = [];
    fetchSpy = mockFetchRoutesByMethod({
      ...baseAuthHandlers(),
      [contractUrl()]: { GET: () => jsonResponse(contractSummary()) },
      [paymentsUrl()]: { GET: () => jsonResponse({ payments: [] }) },
      [accountSummaryUrl()]: {
        GET: () => {
          requestedAsOf.push(utcTodayIsoDate());
          return jsonResponse(zeroAccountSummary());
        },
      },
      [accountSummaryUrl("2027-01-01")]: {
        GET: () => {
          requestedAsOf.push("2027-01-01");
          return jsonResponse(zeroAccountSummary({ asOf: "2027-01-01" }));
        },
      },
    });

    renderApp(`/app/contracts/${CONTRACT_ID}/predpisy-a-platby`);
    await screen.findByRole("heading", { name: "Stav účtu" });
    fireEvent.change(screen.getByLabelText("Ke dni"), { target: { value: "2027-01-01" } });

    await waitFor(() => expect(requestedAsOf).toContain("2027-01-01"));
  });

  it("prompts for a date instead of erroring when the date picker is cleared", async () => {
    let accountSummaryCallCount = 0;
    fetchSpy = mockFetchRoutesByMethod({
      ...baseAuthHandlers(),
      [contractUrl()]: { GET: () => jsonResponse(contractSummary()) },
      [paymentsUrl()]: { GET: () => jsonResponse({ payments: [] }) },
      [accountSummaryUrl()]: {
        GET: () => {
          accountSummaryCallCount += 1;
          return jsonResponse(zeroAccountSummary());
        },
      },
    });

    renderApp(`/app/contracts/${CONTRACT_ID}/predpisy-a-platby`);
    await screen.findByRole("heading", { name: "Stav účtu" });
    await waitFor(() => expect(accountSummaryCallCount).toBe(1));

    fireEvent.change(screen.getByLabelText("Ke dni"), { target: { value: "" } });

    expect(await screen.findByText("Zadejte platné datum.")).toBeInTheDocument();
    expect(screen.queryByText("Stav účtu se nepodařilo načíst.")).not.toBeInTheDocument();
    // No second request fired for the empty value — the query is disabled,
    // not retried against an invalid `asOf`.
    expect(accountSummaryCallCount).toBe(1);
  });
});
