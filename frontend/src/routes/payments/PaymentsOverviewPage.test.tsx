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

function baseAuthHandlers() {
  const auth = authenticatedSessionHandlers();
  return {
    [`${API_BASE_PATH}/auth/refresh`]: { POST: auth[`${API_BASE_PATH}/auth/refresh`] },
    [`${API_BASE_PATH}/auth/me`]: { GET: auth[`${API_BASE_PATH}/auth/me`] },
  };
}

function scheduleUrl() {
  return `${API_BASE_PATH}/payment-schedule` as const;
}

function scheduleEntry(overrides: Record<string, unknown> = {}) {
  return {
    contractId: CONTRACT_ID,
    propertyName: "Dům Křižíkova",
    unitName: "Byt 1",
    tenantName: "Jan Novák",
    periodStart: "2026-08-01",
    dueOn: "2026-08-15",
    expectedAmountMinor: 1_450_000,
    paidAmountMinor: 0,
    currencyCode: "CZK",
    status: "upcoming",
    ...overrides,
  };
}

describe("PaymentsOverviewPage", () => {
  let fetchSpy: ReturnType<typeof mockFetchRoutesByMethod> | undefined;

  afterEach(() => {
    fetchSpy?.mockRestore();
  });

  it("shows the empty state when there are no current contracts", async () => {
    fetchSpy = mockFetchRoutesByMethod({
      ...baseAuthHandlers(),
      [scheduleUrl()]: { GET: () => jsonResponse({ entries: [] }) },
    });

    renderApp("/app/platby");
    await screen.findByRole("heading", { name: "Platby" });
    expect(await screen.findByText("Zatím žádné aktuální smlouvy")).toBeInTheDocument();
  });

  it("lists a schedule entry with its expected amount and status", async () => {
    fetchSpy = mockFetchRoutesByMethod({
      ...baseAuthHandlers(),
      [scheduleUrl()]: { GET: () => jsonResponse({ entries: [scheduleEntry()] }) },
    });

    renderApp("/app/platby");
    await screen.findByRole("heading", { name: "Platby" });
    expect(await screen.findByText("Dům Křižíkova · Byt 1")).toBeInTheDocument();
    expect(screen.getByText("Jan Novák")).toBeInTheDocument();
    expect(screen.getByText("14 500,00 Kč")).toBeInTheDocument();
    expect(screen.getByText("Čeká se")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Přišlo dnes" })).toBeInTheDocument();
  });

  it("hides the confirm actions once a period is paid", async () => {
    fetchSpy = mockFetchRoutesByMethod({
      ...baseAuthHandlers(),
      [scheduleUrl()]: {
        GET: () =>
          jsonResponse({
            entries: [scheduleEntry({ status: "paid", paidAmountMinor: 1_450_000 })],
          }),
      },
    });

    renderApp("/app/platby");
    await screen.findByRole("heading", { name: "Platby" });
    expect(await screen.findByText("Zaplaceno")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Přišlo dnes" })).not.toBeInTheDocument();
  });

  it("shows how much was already received for a partially paid period", async () => {
    fetchSpy = mockFetchRoutesByMethod({
      ...baseAuthHandlers(),
      [scheduleUrl()]: {
        GET: () =>
          jsonResponse({ entries: [scheduleEntry({ paidAmountMinor: 500_000 })] }),
      },
    });

    renderApp("/app/platby");
    await screen.findByRole("heading", { name: "Platby" });
    expect(await screen.findByText("Přijato 5 000,00 Kč")).toBeInTheDocument();
  });

  it("marks an overdue entry as overdue", async () => {
    fetchSpy = mockFetchRoutesByMethod({
      ...baseAuthHandlers(),
      [scheduleUrl()]: {
        GET: () => jsonResponse({ entries: [scheduleEntry({ status: "overdue" })] }),
      },
    });

    renderApp("/app/platby");
    await screen.findByRole("heading", { name: "Platby" });
    expect(await screen.findByText("Po splatnosti")).toBeInTheDocument();
  });

  it("confirms a payment as arrived today with one click", async () => {
    let capturedBody: Record<string, unknown> | undefined;
    fetchSpy = mockFetchRoutesByMethod({
      ...baseAuthHandlers(),
      [scheduleUrl()]: { GET: () => jsonResponse({ entries: [scheduleEntry()] }) },
      [`${API_BASE_PATH}/rental-contracts/${CONTRACT_ID}/payment-schedule/2026-08-01/confirm`]: {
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
    renderApp("/app/platby");
    await screen.findByRole("heading", { name: "Platby" });
    await user.click(await screen.findByRole("button", { name: "Přišlo dnes" }));

    await waitFor(() => expect(capturedBody).toBeDefined());
    expect(capturedBody?.receivedOn).toMatch(/^\d{4}-\d{2}-\d{2}$/u);
  });

  it("confirms a payment with a chosen date via the dialog", async () => {
    let capturedBody: Record<string, unknown> | undefined;
    fetchSpy = mockFetchRoutesByMethod({
      ...baseAuthHandlers(),
      [scheduleUrl()]: { GET: () => jsonResponse({ entries: [scheduleEntry()] }) },
      [`${API_BASE_PATH}/rental-contracts/${CONTRACT_ID}/payment-schedule/2026-08-01/confirm`]: {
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
    renderApp("/app/platby");
    await screen.findByRole("heading", { name: "Platby" });
    await user.click(await screen.findByRole("button", { name: "Přišlo…" }));
    const dialog = await screen.findByRole("dialog", { name: "Přišlo — kdy?" });
    fireEvent.change(within(dialog).getByLabelText("Datum přijetí"), {
      target: { value: "2026-08-10" },
    });
    await user.click(within(dialog).getByRole("button", { name: "Potvrdit" }));

    await waitFor(() => expect(capturedBody).toMatchObject({ receivedOn: "2026-08-10" }));
  });

  it("shows an explanatory error and refetches when a period was already confirmed", async () => {
    let getCalls = 0;
    fetchSpy = mockFetchRoutesByMethod({
      ...baseAuthHandlers(),
      [scheduleUrl()]: {
        GET: () => {
          getCalls += 1;
          return jsonResponse({ entries: [scheduleEntry()] });
        },
      },
      [`${API_BASE_PATH}/rental-contracts/${CONTRACT_ID}/payment-schedule/2026-08-01/confirm`]: {
        POST: () =>
          jsonResponse(
            { error: { code: "payment_schedule_period_already_paid", message: "Already paid." } },
            409,
          ),
      },
    });
    const user = userEvent.setup();
    renderApp("/app/platby");
    await screen.findByRole("heading", { name: "Platby" });
    await user.click(await screen.findByRole("button", { name: "Přišlo dnes" }));

    await screen.findByText(/už je potvrzené jako zaplacené/u);
    await waitFor(() => expect(getCalls).toBeGreaterThanOrEqual(2));
  });
});
