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

function contractUrl() {
  return `${API_BASE_PATH}/rental-contracts/${CONTRACT_ID}` as const;
}

function poplatkyUrl() {
  return `/app/contracts/${CONTRACT_ID}/poplatky`;
}

describe("ContractChargesTab", () => {
  let fetchSpy: ReturnType<typeof mockFetchRoutesByMethod> | undefined;

  afterEach(() => {
    fetchSpy?.mockRestore();
  });

  it("shows an empty state when a contract has no recurring charges yet", async () => {
    fetchSpy = mockFetchRoutesByMethod({
      ...baseAuthHandlers(),
      [contractUrl()]: { GET: () => jsonResponse(contractSummary()) },
      [`${API_BASE_PATH}/rental-contracts/${CONTRACT_ID}/recurring-charges`]: {
        GET: () => jsonResponse({ charges: [] }),
      },
    });

    renderApp(poplatkyUrl());
    await screen.findByRole("heading", { name: "Poplatky" });

    expect(await screen.findByText("Zatím žádné poplatky")).toBeInTheDocument();
  });

  it("splits the currently effective total into fixed and settleable amounts", async () => {
    fetchSpy = mockFetchRoutesByMethod({
      ...baseAuthHandlers(),
      [contractUrl()]: { GET: () => jsonResponse(contractSummary()) },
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

    renderApp(poplatkyUrl());
    await screen.findByRole("heading", { name: "Poplatky" });

    await screen.findAllByText("15 650,00 Kč");
    expect(amountFollowing("Pevné poplatky")).toBe("15 000,00 Kč");
    expect(amountFollowing("Zálohy k vyúčtování")).toBe("650,00 Kč");
    expect(amountFollowing("Aktuálně celkem měsíčně")).toBe("15 650,00 Kč");
    // Both the rent and waste rows are fixed.
    expect(screen.getAllByText("Pevná platba")).toHaveLength(2);
    expect(screen.getByText("Záloha")).toBeInTheDocument();
  });

  it("falls back to the contract's own rent when no rent charge is effective, even with no charges at all", async () => {
    fetchSpy = mockFetchRoutesByMethod({
      ...baseAuthHandlers(),
      [contractUrl()]: { GET: () => jsonResponse(contractSummary()) },
      [`${API_BASE_PATH}/rental-contracts/${CONTRACT_ID}/recurring-charges`]: {
        GET: () => jsonResponse({ charges: [] }),
      },
    });

    renderApp(poplatkyUrl());
    await screen.findByRole("heading", { name: "Poplatky" });

    // contractSummary()'s default monthlyRentAmountMinor is 1_450_000 —
    // the fallback total must still show it even though the charge list
    // is empty and renders the "Zatím žádné poplatky" empty state.
    expect(await screen.findByText("Zatím žádné poplatky")).toBeInTheDocument();
    expect(screen.getAllByText("14 500,00 Kč").length).toBeGreaterThanOrEqual(2);
    expect(
      screen.getByText(/Zahrnuje smluvní nájemné 14 500,00 Kč ze smlouvy/),
    ).toBeInTheDocument();
  });

  it("hides create/supersede actions on a cancelled contract, but still allows ending an open charge", async () => {
    fetchSpy = mockFetchRoutesByMethod({
      ...baseAuthHandlers(),
      [contractUrl()]: {
        GET: () => jsonResponse(contractSummary({ status: "cancelled", temporalState: "cancelled" })),
      },
      [`${API_BASE_PATH}/rental-contracts/${CONTRACT_ID}/recurring-charges`]: {
        GET: () => jsonResponse({ charges: [recurringChargeSummary()] }),
      },
    });

    renderApp(poplatkyUrl());
    await screen.findByText("Vodné a stočné", { selector: "td" });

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
      [contractUrl()]: {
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

    renderApp(poplatkyUrl());
    await screen.findByRole("heading", { name: "Poplatky" });

    expect(amountFollowing("Aktuálně celkem měsíčně")).toBe("0,00 Kč");
    expect(
      screen.getByText("Smlouva aktuálně neprobíhá, poplatky se momentálně neúčtují."),
    ).toBeInTheDocument();
  });

  it("keeps a charge's settlement classification visible after it has been ended", async () => {
    fetchSpy = mockFetchRoutesByMethod({
      ...baseAuthHandlers(),
      [contractUrl()]: { GET: () => jsonResponse(contractSummary()) },
      [`${API_BASE_PATH}/rental-contracts/${CONTRACT_ID}/recurring-charges`]: {
        GET: () =>
          jsonResponse({
            charges: [recurringChargeSummary({ participatesInSettlement: true, validTo: "2020-06-30" })],
          }),
      },
    });

    renderApp(poplatkyUrl());
    await screen.findByText("Vodné a stočné", { selector: "td" });

    // No open version remains, so `openVersion` is undefined — the row
    // must still reflect the ended version's own participatesInSettlement
    // rather than defaulting to "Pevná platba".
    expect(screen.getByText("Záloha")).toBeInTheDocument();
    expect(screen.queryByText("Pevná platba")).not.toBeInTheDocument();
  });

  it("defaults the supersede dialog to today, not the old version's own start, for a long-running charge", async () => {
    fetchSpy = mockFetchRoutesByMethod({
      ...baseAuthHandlers(),
      [contractUrl()]: { GET: () => jsonResponse(contractSummary()) },
      [`${API_BASE_PATH}/rental-contracts/${CONTRACT_ID}/recurring-charges`]: {
        GET: () => jsonResponse({ charges: [recurringChargeSummary({ validFrom: "2020-01-01" })] }),
      },
    });
    const user = userEvent.setup();

    renderApp(poplatkyUrl());
    await screen.findByText("Vodné a stočné", { selector: "td" });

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
      [contractUrl()]: { GET: () => jsonResponse(contractSummary()) },
      [`${API_BASE_PATH}/rental-contracts/${CONTRACT_ID}/recurring-charges`]: {
        GET: () => jsonResponse({ charges: [] }),
        POST: (init) => {
          createBody = init?.body ? (JSON.parse(init.body as string) as Record<string, unknown>) : undefined;
          return jsonResponse(recurringChargeSummary(), 201);
        },
      },
    });
    const user = userEvent.setup();

    renderApp(poplatkyUrl());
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
      [contractUrl()]: { GET: () => jsonResponse(contractSummary()) },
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

    renderApp(poplatkyUrl());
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

  it("supersedes a charge with a future validFrom as a scheduled change, not duplicated history", async () => {
    let charges: Record<string, unknown>[] = [recurringChargeSummary()];
    let supersedeBody: Record<string, unknown> | undefined;
    fetchSpy = mockFetchRoutesByMethod({
      ...baseAuthHandlers(),
      [contractUrl()]: { GET: () => jsonResponse(contractSummary()) },
      [`${API_BASE_PATH}/rental-contracts/${CONTRACT_ID}/recurring-charges`]: {
        GET: () => jsonResponse({ charges }),
      },
      [`${API_BASE_PATH}/rental-contracts/${CONTRACT_ID}/recurring-charges/${CHARGE_ID}/supersede`]: {
        POST: (init) => {
          supersedeBody = init?.body ? (JSON.parse(init.body as string) as Record<string, unknown>) : undefined;
          // Far enough in the future that "previous" stays effective (and
          // thus this test keeps exercising an actual scheduled-change
          // scenario) regardless of what date the suite happens to run on
          // — see this file's other fixtures' own "fixed safely in the
          // past" rationale, mirrored here for a fixed safely-far future.
          const previous = recurringChargeSummary({ validTo: "2098-12-31" });
          const current = recurringChargeSummary({
            id: "cccccccc-2222-4222-8222-222222222222",
            amountMinor: 70_000,
            validFrom: "2099-02-01",
            validTo: null,
          });
          charges = [previous, current];
          return jsonResponse({ previous, current });
        },
      },
    });
    const user = userEvent.setup();

    renderApp(poplatkyUrl());
    // Scoped by role: the "Přidat poplatek" dialog (always mounted, just
    // closed) has its own "Vodné a stočné" text in a hidden <option>, which
    // an unscoped query would ambiguously also match.
    await screen.findByRole("cell", { name: "Vodné a stočné" });

    await user.click(screen.getByRole("button", { name: "Upravit" }));
    const dialog = await screen.findByRole("dialog", { name: "Upravit poplatek: Vodné a stočné" });
    await user.clear(within(dialog).getByLabelText("Částka (Kč)"));
    await user.type(within(dialog).getByLabelText("Částka (Kč)"), "700");
    fireEvent.change(within(dialog).getByLabelText("Platí od"), { target: { value: "2099-02-01" } });
    await user.click(within(dialog).getByRole("button", { name: "Uložit změny" }));

    await waitFor(() =>
      expect(screen.queryByRole("dialog", { name: "Upravit poplatek: Vodné a stočné" })).not.toBeInTheDocument(),
    );
    expect(supersedeBody).toMatchObject({ amountMinor: 70_000, validFrom: "2099-02-01" });
    // A future-dated supersede shows as a scheduled change in the row
    // itself (old amount struck through, new amount, "změna od" qualifier)
    // rather than as a separate, duplicated "Zobrazit historii" entry.
    expect(await screen.findByText(/změna od 1\. 2\. 2099/)).toBeInTheDocument();
    // The struck-through old amount (650) appears once, in the row only —
    // without a currency suffix, since the new amount right next to it
    // already states the unit.
    expect(screen.getByText("650,00", { selector: "span" })).toBeInTheDocument();
    // The new amount (700) appears twice: the row's own cell, and the
    // totals card's "Zálohy k vyúčtování" figure — which must reconcile
    // with the projected (post-change) state the row already shows, not
    // today's, or the total below the table would silently disagree with
    // what the row above it displays.
    expect(screen.getAllByText("700,00 Kč")).toHaveLength(2);
    expect(screen.getByText(/Celkem měsíčně od 1\. 2\. 2099/)).toBeInTheDocument();
    expect(screen.queryByText(/Zobrazit historii/)).not.toBeInTheDocument();
  });

  it("ends a charge's open version with no replacement", async () => {
    let charges: Record<string, unknown>[] = [recurringChargeSummary()];
    let endBody: Record<string, unknown> | undefined;
    fetchSpy = mockFetchRoutesByMethod({
      ...baseAuthHandlers(),
      [contractUrl()]: { GET: () => jsonResponse(contractSummary()) },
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

    renderApp(poplatkyUrl());
    await screen.findByRole("cell", { name: "Vodné a stočné" });

    // Scoped to the charge's own row: the contract header also has an
    // "Ukončit" button (terminating the contract itself), so a page-wide
    // query would be ambiguous.
    const chargeRow = screen.getByRole("cell", { name: "Vodné a stočné" }).closest("tr") as HTMLElement;
    await user.click(within(chargeRow).getByRole("button", { name: "Ukončit" }));
    const dialog = await screen.findByRole("dialog", { name: "Ukončit poplatek: Vodné a stočné?" });
    fireEvent.change(within(dialog).getByLabelText("Platí do"), { target: { value: "2027-06-30" } });
    await user.click(within(dialog).getByRole("button", { name: "Ukončit poplatek" }));

    await waitFor(() =>
      expect(screen.queryByRole("dialog", { name: "Ukončit poplatek: Vodné a stočné?" })).not.toBeInTheDocument(),
    );
    expect(endBody).toEqual({ validTo: "2027-06-30" });
    // No open version remains, so there is nothing left to act on. Scoped
    // to the charge's own row — the contract header's own "Ukončit" button
    // stays on the page regardless.
    expect(within(chargeRow).queryByRole("button", { name: "Upravit" })).not.toBeInTheDocument();
    expect(within(chargeRow).queryByRole("button", { name: "Ukončit" })).not.toBeInTheDocument();
  });

  it("includes a brand-new not-yet-started charge in the total, labelling it 'od <date>' with no strikethrough", async () => {
    fetchSpy = mockFetchRoutesByMethod({
      ...baseAuthHandlers(),
      [contractUrl()]: { GET: () => jsonResponse(contractSummary()) },
      [`${API_BASE_PATH}/rental-contracts/${CONTRACT_ID}/recurring-charges`]: {
        GET: () =>
          jsonResponse({
            charges: [recurringChargeSummary({ validFrom: "2099-02-01", validTo: null, amountMinor: 70_000 })],
          }),
      },
    });

    renderApp(poplatkyUrl());
    const row = await screen.findByRole("row", { name: /Vodné a stočné/ });

    // No predecessor to replace, so this reads "od <date>" — not "změna
    // od <date>" — and the amount has nothing to strike through.
    expect(within(row).getByText(/^od 1\. 2\. 2099$/)).toBeInTheDocument();
    expect(within(row).queryByText(/změna od/)).not.toBeInTheDocument();
    expect(within(row).queryByText("line-through")).not.toBeInTheDocument();
    // The row's own amount is already shown as the current figure — the
    // total must include it, not just today's (nonexistent) charges.
    expect(screen.getByText(/Celkem měsíčně od 1\. 2\. 2099/)).toBeInTheDocument();
    expect(amountFollowing("Zálohy k vyúčtování")).toBe("700,00 Kč");
  });

  it("shows an 'ukončeno' indicator for a fully-ended charge and excludes it from the total", async () => {
    fetchSpy = mockFetchRoutesByMethod({
      ...baseAuthHandlers(),
      [contractUrl()]: { GET: () => jsonResponse(contractSummary()) },
      [`${API_BASE_PATH}/rental-contracts/${CONTRACT_ID}/recurring-charges`]: {
        GET: () =>
          jsonResponse({
            charges: [recurringChargeSummary({ validFrom: "2020-01-01", validTo: "2020-06-30" })],
          }),
      },
    });

    renderApp(poplatkyUrl());
    const row = await screen.findByRole("row", { name: /Vodné a stočné/ });

    expect(within(row).getByText(/ukončeno 30\. 6\. 2020/)).toBeInTheDocument();
    // No open version remains, so there is nothing left to act on.
    expect(within(row).queryByRole("button", { name: "Upravit" })).not.toBeInTheDocument();
    expect(within(row).queryByRole("button", { name: "Ukončit" })).not.toBeInTheDocument();
    // A charge that stopped costing anything years ago must not still be
    // summed into what's currently owed.
    expect(amountFollowing("Aktuálně celkem měsíčně")).toBe("14 500,00 Kč");
  });

  it("shows a future-dated closed version as upcoming, not history, in the disclosure", async () => {
    fetchSpy = mockFetchRoutesByMethod({
      ...baseAuthHandlers(),
      [contractUrl()]: { GET: () => jsonResponse(contractSummary()) },
      [`${API_BASE_PATH}/rental-contracts/${CONTRACT_ID}/recurring-charges`]: {
        GET: () =>
          jsonResponse({
            charges: [
              recurringChargeSummary({ id: "current", validFrom: "2020-01-01", validTo: null }),
              // A short-lived future version — both bounds already known,
              // so it's "closed" (validTo set) despite not having started.
              recurringChargeSummary({
                id: "future-closed",
                validFrom: "2099-01-01",
                validTo: "2099-06-30",
                amountMinor: 80_000,
              }),
            ],
          }),
      },
    });
    const user = userEvent.setup();

    renderApp(poplatkyUrl());
    await screen.findByRole("cell", { name: "Vodné a stočné" });
    // The disclosure is a native <details>/<summary> — clicking the
    // summary's own text toggles it open, same as a real user would.
    await user.click(screen.getByText(/Zobrazit historii/));

    expect(screen.getByText(/Od 1\. 1\. 2099/)).toBeInTheDocument();
    expect(screen.queryByText("Historie")).not.toBeInTheDocument();
  });

  it("shows an empty state for adjustments before any exist", async () => {
    fetchSpy = mockFetchRoutesByMethod({
      ...baseAuthHandlers(),
      [contractUrl()]: { GET: () => jsonResponse(contractSummary()) },
      [`${API_BASE_PATH}/rental-contracts/${CONTRACT_ID}/adjustments`]: {
        GET: () => jsonResponse({ adjustments: [] }),
      },
    });

    renderApp(poplatkyUrl());
    await screen.findByRole("heading", { name: "Jednorázové úpravy" });

    expect(screen.getByText("Zatím žádné úpravy")).toBeInTheDocument();
  });

  it("creates a one-off debit adjustment through the dialog", async () => {
    let capturedBody: Record<string, unknown> | undefined;
    let adjustments: Record<string, unknown>[] = [];
    fetchSpy = mockFetchRoutesByMethod({
      ...baseAuthHandlers(),
      [contractUrl()]: { GET: () => jsonResponse(contractSummary()) },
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

    renderApp(poplatkyUrl());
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
      [contractUrl()]: { GET: () => jsonResponse(contractSummary()) },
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

    renderApp(poplatkyUrl());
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
});
