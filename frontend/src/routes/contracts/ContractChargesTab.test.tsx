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
import { nextPeriodStart, periodEndFor, periodStartContaining } from "@/lib/billingPeriods";
import { formatIsoDate, todayIsoDate } from "@/lib/date";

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

// The current-charges table's own footer row — scoped via the "Celkem
// měsíčně" label's own grid row (rather than an unscoped `getByText(amount)`)
// so a footer/row total mismatch actually fails the assertion instead of
// just relocating a string that's still present somewhere else on the page.
function chargesFooterTotal(): string | null {
  const footerRow = screen.getByText("Celkem měsíčně", { exact: true }).closest('[role="row"]');
  return within(footerRow as HTMLElement).getAllByRole("cell")[2]?.textContent ?? null;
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

function recurringChargesUrl() {
  return `${API_BASE_PATH}/rental-contracts/${CONTRACT_ID}/recurring-charges` as const;
}

function adjustmentsUrl() {
  return `${API_BASE_PATH}/rental-contracts/${CONTRACT_ID}/adjustments` as const;
}

// RecurringChargesSection now fetches both recurring charges and
// adjustments together — the merged "Historie změn" log needs both — so
// every test needs both requests to resolve or the whole section renders
// its shared error state instead of any of the content a test actually
// wants to assert on. This default pair (both empty) is mixed into every
// test's handlers; a test that cares about one or the other overrides just
// that key afterward (a later duplicate object key wins).
function basePageHandlers() {
  return {
    ...baseAuthHandlers(),
    [recurringChargesUrl()]: { GET: () => jsonResponse({ charges: [] }) },
    [adjustmentsUrl()]: { GET: () => jsonResponse({ adjustments: [] }) },
  };
}

describe("ContractChargesTab", () => {
  let fetchSpy: ReturnType<typeof mockFetchRoutesByMethod> | undefined;

  afterEach(() => {
    fetchSpy?.mockRestore();
  });

  it("shows an empty state when a contract has no recurring charges yet", async () => {
    fetchSpy = mockFetchRoutesByMethod({
      ...basePageHandlers(),
      [contractUrl()]: { GET: () => jsonResponse(contractSummary()) },
      [`${API_BASE_PATH}/rental-contracts/${CONTRACT_ID}/recurring-charges`]: {
        GET: () => jsonResponse({ charges: [] }),
      },
    });

    renderApp(poplatkyUrl());
    await screen.findByRole("heading", { name: "Poplatky" });

    expect(await screen.findByText("Zatím žádné poplatky")).toBeInTheDocument();
  });

  it("shows each charge's type and amount, summing to the footer total and header caption", async () => {
    // startsOn fixed safely in the past (unlike this file's usual
    // 2027-01-01 default) so all three charges, dated to match it exactly,
    // are genuinely effective today regardless of the real date the suite
    // happens to run on — a startsOn in the future would otherwise also
    // trigger the contractual-rent fallback on top of the (not-yet-
    // effective) rent charge itself, double-counting rent.
    const startsOn = "2020-01-01";
    fetchSpy = mockFetchRoutesByMethod({
      ...basePageHandlers(),
      [contractUrl()]: { GET: () => jsonResponse(contractSummary({ startsOn })) },
      [`${API_BASE_PATH}/rental-contracts/${CONTRACT_ID}/recurring-charges`]: {
        GET: () =>
          jsonResponse({
            charges: [
              // All three start exactly at the contract's own startsOn, so
              // this is a clean "inception only" change log — the fixed/
              // settleable split is entirely about the table/footer here,
              // not about the log's own content.
              recurringChargeSummary({
                id: "cccccccc-0000-4000-8000-000000000000",
                category: "rent",
                amountMinor: 1_000_000,
                validFrom: startsOn,
                participatesInSettlement: false,
              }),
              recurringChargeSummary({
                id: "cccccccc-1111-4111-8111-111111111111",
                category: "waste",
                amountMinor: 500_000,
                validFrom: startsOn,
                participatesInSettlement: false,
              }),
              recurringChargeSummary({
                id: "cccccccc-2222-4222-8222-222222222222",
                category: "water",
                amountMinor: 65_000,
                validFrom: startsOn,
                participatesInSettlement: true,
              }),
            ],
          }),
      },
    });

    renderApp(poplatkyUrl());
    await screen.findByRole("heading", { name: "Poplatky" });

    await screen.findAllByText("15 650,00 Kč");
    expect(screen.getByText("Platné od 1. 1. 2020 · 15 650,00 Kč měsíčně")).toBeInTheDocument();
    expect(chargesFooterTotal()).toBe("15 650,00 Kč");
    // Both the rent and waste rows are fixed.
    expect(screen.getAllByText("Pevná platba")).toHaveLength(2);
    expect(screen.getByText("Záloha")).toBeInTheDocument();
    expect(screen.getByText("Zahájení nájmu · 3 poplatky")).toBeInTheDocument();
  });

  it("falls back to the contract's own rent when no rent charge is effective, even with no charges at all", async () => {
    fetchSpy = mockFetchRoutesByMethod({
      ...basePageHandlers(),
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
    expect(screen.getByText("Platné od 1. 1. 2027 · 14 500,00 Kč měsíčně")).toBeInTheDocument();
    expect(screen.getByText("Zahájení nájmu · 0 poplatků")).toBeInTheDocument();
  });

  it("hides create/supersede actions on a cancelled contract, but still allows ending an open charge", async () => {
    fetchSpy = mockFetchRoutesByMethod({
      ...basePageHandlers(),
      [contractUrl()]: {
        GET: () => jsonResponse(contractSummary({ status: "cancelled", temporalState: "cancelled" })),
      },
      [`${API_BASE_PATH}/rental-contracts/${CONTRACT_ID}/recurring-charges`]: {
        GET: () => jsonResponse({ charges: [recurringChargeSummary()] }),
      },
    });

    renderApp(poplatkyUrl());
    await screen.findByRole("cell", { name: "Vodné a stočné" });

    // A cancelled contract can never receive a new charge — `create` and
    // `supersede` both reject it outright — but `end` stays allowed
    // (closing out a charge that predates a since-cancelled contract).
    expect(screen.queryByRole("button", { name: "Přidat poplatek" })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Změnit" })).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Ukončit" })).toBeInTheDocument();
  });

  it("shows a zero total for a contract that already ended, even with an open-ended charge", async () => {
    fetchSpy = mockFetchRoutesByMethod({
      ...basePageHandlers(),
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
        GET: () => jsonResponse({ charges: [recurringChargeSummary({ validFrom: "2020-01-01" })] }),
      },
    });

    renderApp(poplatkyUrl());
    await screen.findByRole("heading", { name: "Poplatky" });

    expect(chargesFooterTotal()).toBe("0,00 Kč");
    expect(
      screen.getByText("Smlouva aktuálně neprobíhá, poplatky se momentálně neúčtují."),
    ).toBeInTheDocument();
  });

  it("shows a fully-ended charge's classification in the change log, not the current-charges table", async () => {
    fetchSpy = mockFetchRoutesByMethod({
      ...basePageHandlers(),
      [contractUrl()]: { GET: () => jsonResponse(contractSummary()) },
      [`${API_BASE_PATH}/rental-contracts/${CONTRACT_ID}/recurring-charges`]: {
        GET: () =>
          jsonResponse({
            charges: [
              // Fixed safely in the past (rather than this file's usual
              // 2027-01-01) so the charge is genuinely, unambiguously ended
              // relative to today — a future validTo would instead read as
              // "not started yet" (still future-dated, so still included in
              // the current-charges table), the scenario the dedicated
              // "brand-new not-yet-started charge" test already covers.
              recurringChargeSummary({
                participatesInSettlement: true,
                validFrom: "2020-01-01",
                validTo: "2020-06-30",
              }),
            ],
          }),
      },
    });

    renderApp(poplatkyUrl());
    await screen.findByRole("heading", { name: "Poplatky" });

    // A fully-ended definition with no successor no longer belongs in the
    // current-charges table — the whole table is replaced by the empty
    // state, and its own classification only survives in the change log.
    expect(screen.getByText("Zatím žádné poplatky")).toBeInTheDocument();
    expect(screen.getByText(/Vodné a stočné \(záloha\) ukončeno/)).toBeInTheDocument();
  });

  it("defaults the supersede dialog to the nearest period that hasn't started yet, not the old version's own start", async () => {
    fetchSpy = mockFetchRoutesByMethod({
      ...basePageHandlers(),
      [contractUrl()]: { GET: () => jsonResponse(contractSummary({ startsOn: "2020-01-01" })) },
      [`${API_BASE_PATH}/rental-contracts/${CONTRACT_ID}/recurring-charges`]: {
        GET: () =>
          jsonResponse({
            charges: [
              // A currently-effective predecessor, so the definition's row
              // still shows in the table — the fixed, comfortably-future
              // 2099-01-01 open version below is what "Změnit" actually
              // targets, even though the row itself displays this one's
              // amount (see the "only what's effective today" fix).
              recurringChargeSummary({ id: "old", validFrom: "2020-01-01", validTo: "2098-12-31" }),
              recurringChargeSummary({ validFrom: "2099-01-01", validTo: null }),
            ],
          }),
      },
    });
    const user = userEvent.setup();

    renderApp(poplatkyUrl());
    await screen.findByRole("cell", { name: "Vodné a stočné" });

    await user.click(screen.getByRole("button", { name: "Změnit" }));
    const dialog = await screen.findByRole("dialog", { name: "Upravit poplatek: Vodné a stočné" });

    // The existing open version already starts 2099-01-01 (itself already
    // scheduled ahead) — the "nearest period that hasn't started yet" is
    // deterministically the period right after it, regardless of the real
    // date this suite happens to run on.
    expect(within(dialog).getByLabelText("Platí od")).toHaveValue("2099-02-01");
  });

  it("adds a new recurring charge through the dialog", async () => {
    let createBody: Record<string, unknown> | undefined;
    fetchSpy = mockFetchRoutesByMethod({
      ...basePageHandlers(),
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

  it("surfaces a Czech message when the server rejects a new charge's validFrom", async () => {
    fetchSpy = mockFetchRoutesByMethod({
      ...basePageHandlers(),
      [contractUrl()]: { GET: () => jsonResponse(contractSummary()) },
      [`${API_BASE_PATH}/rental-contracts/${CONTRACT_ID}/recurring-charges`]: {
        GET: () => jsonResponse({ charges: [] }),
        // The period `<select>` only ever offers period-aligned, on-or-after
        // dates, so a "before_contract_start"/"not_period_start" rejection
        // can't actually be triggered through the UI itself anymore — this
        // test exists purely to verify the FIELD_ERROR_MESSAGES mapping
        // still renders correct Czech text if the server ever disagrees for
        // some other reason (e.g. the contract changed between page load
        // and submit), regardless of what was actually submitted.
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
    await user.click(within(dialog).getByRole("button", { name: "Přidat poplatek" }));

    expect(
      await within(dialog).findByText("Datum nesmí předcházet datu zahájení nájmu."),
    ).toBeInTheDocument();
    expect(
      screen.queryByText("validFrom must not be before the contract's startsOn."),
    ).not.toBeInTheDocument();
  });

  it("supersedes a charge from a future period: the log shows it, but the table keeps the old amount until it takes effect", async () => {
    const startsOn = "2020-01-01";
    const today = todayIsoDate();
    const currentPeriodStart = periodStartContaining(startsOn, today);
    const nextPeriod = nextPeriodStart(startsOn, currentPeriodStart);
    const currentPeriodEnd = periodEndFor(startsOn, currentPeriodStart);
    let charges: Record<string, unknown>[] = [recurringChargeSummary({ validFrom: startsOn, validTo: null })];
    let supersedeBody: Record<string, unknown> | undefined;
    fetchSpy = mockFetchRoutesByMethod({
      ...basePageHandlers(),
      [contractUrl()]: { GET: () => jsonResponse(contractSummary({ startsOn })) },
      [`${API_BASE_PATH}/rental-contracts/${CONTRACT_ID}/recurring-charges`]: {
        GET: () => jsonResponse({ charges }),
      },
      [`${API_BASE_PATH}/rental-contracts/${CONTRACT_ID}/recurring-charges/${CHARGE_ID}/supersede`]: {
        POST: (init) => {
          supersedeBody = init?.body ? (JSON.parse(init.body as string) as Record<string, unknown>) : undefined;
          const previous = recurringChargeSummary({ validFrom: startsOn, validTo: currentPeriodEnd });
          const current = recurringChargeSummary({
            id: "cccccccc-2222-4222-8222-222222222222",
            amountMinor: 70_000,
            validFrom: nextPeriod,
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

    await user.click(screen.getByRole("button", { name: "Změnit" }));
    const dialog = await screen.findByRole("dialog", { name: "Upravit poplatek: Vodné a stočné" });
    await user.clear(within(dialog).getByLabelText("Částka (Kč)"));
    await user.type(within(dialog).getByLabelText("Částka (Kč)"), "700");
    // The default "Platí od" is already the next period after today's own
    // — submitting as-is already exercises "a future period".
    await user.click(within(dialog).getByRole("button", { name: "Uložit změny" }));

    await waitFor(() =>
      expect(screen.queryByRole("dialog", { name: "Upravit poplatek: Vodné a stočné" })).not.toBeInTheDocument(),
    );
    expect(supersedeBody).toMatchObject({ amountMinor: 70_000, validFrom: nextPeriod });
    // The current-charges table still shows the *old* amount: the new
    // version hasn't taken effect yet, so it must not appear here — only
    // the change log below carries a not-yet-effective change.
    const waterRow = screen.getByRole("cell", { name: "Vodné a stočné" }).closest('[role="row"]') as HTMLElement;
    expect(await within(waterRow).findByText("650,00 Kč")).toBeInTheDocument();
    expect(within(waterRow).queryByText("700,00 Kč")).not.toBeInTheDocument();
    // The change log shows the transition with both amounts, dated to the
    // new period. Scoped to the log's own list: the (always-mounted, just
    // closed) create-charge dialog has the same date text in a hidden
    // <option>, which an unscoped query would ambiguously also match.
    const changeLog = screen.getByRole("table", { name: "Historie změn" });
    expect(within(changeLog).getByText(/Vodné a stočné \(záloha\) 650,00 → 700,00 Kč/)).toBeInTheDocument();
    expect(within(changeLog).getByText(`od ${formatIsoDate(nextPeriod)}`)).toBeInTheDocument();
  });

  it("ends a charge's open version with no replacement", async () => {
    const startsOn = "2020-01-01";
    const currentPeriodEnd = periodEndFor(startsOn, periodStartContaining(startsOn, todayIsoDate()));
    let charges: Record<string, unknown>[] = [recurringChargeSummary({ validFrom: startsOn, validTo: null })];
    let endBody: Record<string, unknown> | undefined;
    fetchSpy = mockFetchRoutesByMethod({
      ...basePageHandlers(),
      [contractUrl()]: { GET: () => jsonResponse(contractSummary({ startsOn })) },
      [`${API_BASE_PATH}/rental-contracts/${CONTRACT_ID}/recurring-charges`]: {
        GET: () => jsonResponse({ charges }),
      },
      [`${API_BASE_PATH}/rental-contracts/${CONTRACT_ID}/recurring-charges/${CHARGE_ID}/end`]: {
        POST: (init) => {
          endBody = init?.body ? (JSON.parse(init.body as string) as Record<string, unknown>) : undefined;
          const ended = recurringChargeSummary({ validFrom: startsOn, validTo: currentPeriodEnd });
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
    const chargeRow = screen.getByRole("cell", { name: "Vodné a stočné" }).closest('[role="row"]') as HTMLElement;
    await user.click(within(chargeRow).getByRole("button", { name: "Ukončit" }));
    const dialog = await screen.findByRole("dialog", { name: "Ukončit poplatek: Vodné a stočné?" });
    // The first (soonest) option is already the end of today's own period
    // — the dialog's own default, so no selection change is needed here.
    await user.click(within(dialog).getByRole("button", { name: "Ukončit poplatek" }));

    await waitFor(() =>
      expect(screen.queryByRole("dialog", { name: "Ukončit poplatek: Vodné a stočné?" })).not.toBeInTheDocument(),
    );
    expect(endBody).toEqual({ validTo: currentPeriodEnd });
    // No open version remains, so there is nothing left to act on. Scoped
    // to the charge's own row — the contract header's own "Ukončit" button
    // stays on the page regardless.
    expect(within(chargeRow).queryByRole("button", { name: "Změnit" })).not.toBeInTheDocument();
    expect(within(chargeRow).queryByRole("button", { name: "Ukončit" })).not.toBeInTheDocument();
  });

  it("excludes a brand-new not-yet-started charge from the table until it takes effect, but keeps its change-log entry", async () => {
    fetchSpy = mockFetchRoutesByMethod({
      ...basePageHandlers(),
      [contractUrl()]: { GET: () => jsonResponse(contractSummary({ startsOn: "2020-01-01" })) },
      [`${API_BASE_PATH}/rental-contracts/${CONTRACT_ID}/recurring-charges`]: {
        GET: () =>
          jsonResponse({
            charges: [recurringChargeSummary({ validFrom: "2027-02-01", validTo: null, amountMinor: 70_000 })],
          }),
      },
    });

    renderApp(poplatkyUrl());
    await screen.findByRole("heading", { name: "Poplatky" });

    // Nothing is effective yet, so the table shows the empty state, and
    // the header caption reflects only the contract's own rent fallback —
    // the not-yet-started charge must not count toward either.
    expect(screen.getByText("Zatím žádné poplatky")).toBeInTheDocument();
    expect(screen.getByText(/^Platné od .+ · 14 500,00 Kč měsíčně$/)).toBeInTheDocument();

    // The change log still carries a "new" (no predecessor) entry for it —
    // that context lives here now, not in the (empty) current-charges table.
    const changeLog = screen.getByRole("table", { name: "Historie změn" });
    expect(within(changeLog).getByText(/Vodné a stočné \(záloha\) nově 700,00 Kč/)).toBeInTheDocument();
    expect(within(changeLog).getByText("od 1. 2. 2027")).toBeInTheDocument();
  });

  it("splits the change log at today, showing Naplánováno actions only above the divider", async () => {
    fetchSpy = mockFetchRoutesByMethod({
      ...basePageHandlers(),
      [contractUrl()]: { GET: () => jsonResponse(contractSummary({ startsOn: "2020-01-01" })) },
      [`${API_BASE_PATH}/rental-contracts/${CONTRACT_ID}/recurring-charges`]: {
        GET: () =>
          jsonResponse({
            charges: [
              recurringChargeSummary({ id: "old", validFrom: "2020-01-01", validTo: "2098-12-31" }),
              recurringChargeSummary({
                id: "scheduled",
                validFrom: "2099-01-01",
                validTo: null,
                amountMinor: 70_000,
              }),
            ],
          }),
      },
    });

    renderApp(poplatkyUrl());
    await screen.findByRole("heading", { name: "Poplatky" });

    const changeLog = screen.getByRole("table", { name: "Historie změn" });
    const plannedRow = within(changeLog).getByText(/650,00 → 700,00 Kč/).closest('[role="row"]') as HTMLElement;
    expect(within(plannedRow).getByText("Naplánováno")).toBeInTheDocument();
    expect(within(plannedRow).getByRole("button", { name: "Upravit" })).toBeInTheDocument();
    expect(within(plannedRow).getByRole("button", { name: "Zrušit" })).toBeInTheDocument();

    const inceptionRow = within(changeLog).getByText("Zahájení nájmu · 1 poplatek").closest('[role="row"]') as HTMLElement;
    expect(within(inceptionRow).queryByText("Naplánováno")).not.toBeInTheDocument();
    expect(within(inceptionRow).queryByRole("button", { name: "Upravit" })).not.toBeInTheDocument();

    expect(within(changeLog).getByText(/^Dnes /)).toBeInTheDocument();
    expect(within(changeLog).getByText("níže už začalo platit")).toBeInTheDocument();
    expect(
      screen.getByText(
        "Nad čarou jde změna přepsat nebo zrušit beze stopy. Pod čarou už se opravuje jen novou změnou od dalšího období.",
      ),
    ).toBeInTheDocument();
  });

  it("opens the planned-edit dialog pre-filled, saves via PATCH, and closes it", async () => {
    let patchBody: Record<string, unknown> | undefined;
    fetchSpy = mockFetchRoutesByMethod({
      ...basePageHandlers(),
      [contractUrl()]: { GET: () => jsonResponse(contractSummary({ startsOn: "2020-01-01" })) },
      [`${API_BASE_PATH}/rental-contracts/${CONTRACT_ID}/recurring-charges`]: {
        GET: () =>
          jsonResponse({
            charges: [
              recurringChargeSummary({ id: "old", validFrom: "2020-01-01", validTo: "2098-12-31" }),
              recurringChargeSummary({
                id: "scheduled",
                validFrom: "2099-01-01",
                validTo: null,
                amountMinor: 70_000,
              }),
            ],
          }),
      },
      [`${API_BASE_PATH}/rental-contracts/${CONTRACT_ID}/recurring-charges/scheduled`]: {
        PATCH: (init) => {
          patchBody = init?.body ? (JSON.parse(init.body as string) as Record<string, unknown>) : undefined;
          return jsonResponse(
            recurringChargeSummary({ id: "scheduled", validFrom: "2099-01-01", validTo: null, amountMinor: 72_000 }),
          );
        },
      },
    });
    const user = userEvent.setup();

    renderApp(poplatkyUrl());
    const changeLog = await screen.findByRole("table", { name: "Historie změn" });
    await user.click(within(changeLog).getByRole("button", { name: "Upravit" }));

    const dialog = await screen.findByRole("dialog", { name: "Upravit naplánovanou změnu" });
    expect(within(dialog).getByText("Vodné a stočné · zatím nezačala platit")).toBeInTheDocument();
    expect(within(dialog).getByLabelText("Nová částka")).toHaveValue("700,00");

    await user.clear(within(dialog).getByLabelText("Nová částka"));
    await user.type(within(dialog).getByLabelText("Nová částka"), "720");
    await user.click(within(dialog).getByRole("button", { name: "Uložit změnu" }));

    await waitFor(() =>
      expect(screen.queryByRole("dialog", { name: "Upravit naplánovanou změnu" })).not.toBeInTheDocument(),
    );
    expect(patchBody).toMatchObject({ amountMinor: 72_000 });
  });

  it("shows a Czech message in the dialog when the version already became effective", async () => {
    fetchSpy = mockFetchRoutesByMethod({
      ...basePageHandlers(),
      [contractUrl()]: { GET: () => jsonResponse(contractSummary({ startsOn: "2020-01-01" })) },
      [`${API_BASE_PATH}/rental-contracts/${CONTRACT_ID}/recurring-charges`]: {
        GET: () =>
          jsonResponse({
            charges: [
              recurringChargeSummary({ id: "old", validFrom: "2020-01-01", validTo: "2098-12-31" }),
              recurringChargeSummary({
                id: "scheduled",
                validFrom: "2099-01-01",
                validTo: null,
                amountMinor: 70_000,
              }),
            ],
          }),
      },
      [`${API_BASE_PATH}/rental-contracts/${CONTRACT_ID}/recurring-charges/scheduled`]: {
        PATCH: () =>
          jsonResponse(
            {
              error: {
                code: "recurring_charge_version_already_effective",
                message: "already effective",
              },
            },
            409,
          ),
      },
    });
    const user = userEvent.setup();

    renderApp(poplatkyUrl());
    const changeLog = await screen.findByRole("table", { name: "Historie změn" });
    await user.click(within(changeLog).getByRole("button", { name: "Upravit" }));
    const dialog = await screen.findByRole("dialog", { name: "Upravit naplánovanou změnu" });
    await user.click(within(dialog).getByRole("button", { name: "Uložit změnu" }));

    expect(
      await within(dialog).findByText(
        "Tato změna už mezitím začala platit. Upravit ji jde jen novou změnou od dalšího období.",
      ),
    ).toBeInTheDocument();
  });

  it("cancels a planned change via the row's Zrušit link, calling DELETE and clearing the log entry", async () => {
    let charges: Record<string, unknown>[] = [
      recurringChargeSummary({ id: "old", validFrom: "2020-01-01", validTo: "2098-12-31" }),
      recurringChargeSummary({ id: "scheduled", validFrom: "2099-01-01", validTo: null, amountMinor: 70_000 }),
    ];
    let deleteCalls = 0;
    fetchSpy = mockFetchRoutesByMethod({
      ...basePageHandlers(),
      [contractUrl()]: { GET: () => jsonResponse(contractSummary({ startsOn: "2020-01-01" })) },
      [`${API_BASE_PATH}/rental-contracts/${CONTRACT_ID}/recurring-charges`]: {
        GET: () => jsonResponse({ charges }),
      },
      [`${API_BASE_PATH}/rental-contracts/${CONTRACT_ID}/recurring-charges/scheduled`]: {
        DELETE: () => {
          deleteCalls += 1;
          charges = [recurringChargeSummary({ id: "old", validFrom: "2020-01-01", validTo: null })];
          return new Response(null, { status: 204 });
        },
      },
    });
    const user = userEvent.setup();

    renderApp(poplatkyUrl());
    const changeLog = await screen.findByRole("table", { name: "Historie změn" });
    await user.click(within(changeLog).getByRole("button", { name: "Zrušit" }));

    const confirmDialog = await screen.findByRole("dialog", { name: "Zrušit naplánovanou změnu?" });
    await user.click(within(confirmDialog).getByRole("button", { name: "Zrušit změnu" }));

    await waitFor(() => expect(deleteCalls).toBe(1));
    await waitFor(() =>
      expect(screen.queryByRole("dialog", { name: "Zrušit naplánovanou změnu?" })).not.toBeInTheDocument(),
    );
    expect(await screen.findByText("Zahájení nájmu · 1 poplatek")).toBeInTheDocument();
  });

  it("opens the confirm dialog from inside the edit dialog's own Zrušit naplánovanou změnu link", async () => {
    fetchSpy = mockFetchRoutesByMethod({
      ...basePageHandlers(),
      [contractUrl()]: { GET: () => jsonResponse(contractSummary({ startsOn: "2020-01-01" })) },
      [`${API_BASE_PATH}/rental-contracts/${CONTRACT_ID}/recurring-charges`]: {
        GET: () =>
          jsonResponse({
            charges: [
              recurringChargeSummary({ id: "old", validFrom: "2020-01-01", validTo: "2098-12-31" }),
              recurringChargeSummary({
                id: "scheduled",
                validFrom: "2099-01-01",
                validTo: null,
                amountMinor: 70_000,
              }),
            ],
          }),
      },
    });
    const user = userEvent.setup();

    renderApp(poplatkyUrl());
    const changeLog = await screen.findByRole("table", { name: "Historie změn" });
    await user.click(within(changeLog).getByRole("button", { name: "Upravit" }));
    const dialog = await screen.findByRole("dialog", { name: "Upravit naplánovanou změnu" });
    await user.click(within(dialog).getByRole("button", { name: "Zrušit naplánovanou změnu" }));

    expect(screen.queryByRole("dialog", { name: "Upravit naplánovanou změnu" })).not.toBeInTheDocument();
    expect(await screen.findByRole("dialog", { name: "Zrušit naplánovanou změnu?" })).toBeInTheDocument();
  });

  it("shows the Přidat úpravu button beside Historie změn, with no separate adjustments section", async () => {
    fetchSpy = mockFetchRoutesByMethod({
      ...basePageHandlers(),
      [contractUrl()]: { GET: () => jsonResponse(contractSummary()) },
    });

    renderApp(poplatkyUrl());
    await screen.findByRole("heading", { name: "Historie změn" });

    expect(screen.queryByRole("heading", { name: "Jednorázové úpravy" })).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Přidat úpravu" })).toBeInTheDocument();
  });

  it("creates a one-off debit adjustment through the dialog, appearing merged into the change log", async () => {
    let capturedBody: Record<string, unknown> | undefined;
    let adjustments: Record<string, unknown>[] = [];
    fetchSpy = mockFetchRoutesByMethod({
      ...basePageHandlers(),
      [contractUrl()]: { GET: () => jsonResponse(contractSummary()) },
      [adjustmentsUrl()]: {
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
    await screen.findByRole("heading", { name: "Historie změn" });

    await user.click(screen.getByRole("button", { name: "Přidat úpravu" }));
    const dialog = await screen.findByRole("dialog", { name: "Přidat jednorázovou úpravu" });
    await user.type(within(dialog).getByLabelText("Částka"), "500");
    // "Datum účinnosti" is a period `<select>`, like the recurring-charge
    // dialogs — not a free date; pick a period a few months out from the
    // default (the one containing today, or the contract's own start).
    await user.selectOptions(within(dialog).getByLabelText("Datum účinnosti"), "2027-08-01");
    await user.type(within(dialog).getByLabelText("Důvod (povinný)"), "Pokuta za pozdní platbu");
    await user.click(within(dialog).getByRole("button", { name: "Uložit úpravu" }));

    await waitFor(() =>
      expect(capturedBody).toMatchObject({
        kind: "debit",
        amountMinor: 50_000,
        currencyCode: "CZK",
        effectiveOn: "2027-08-01",
        reason: "Pokuta za pozdní platbu",
      }),
    );
    expect(screen.queryByRole("dialog", { name: "Přidat jednorázovou úpravu" })).not.toBeInTheDocument();

    // The new adjustment shows up as its own line in the merged change log
    // — never blended into the log entry's "celkem" recurring total, which
    // a one-time debit/credit must not look like it permanently raised.
    const changeLog = await screen.findByRole("table", { name: "Historie změn" });
    expect(
      within(changeLog).getByText(/Jednorázová úprava \(debet\): Pokuta za pozdní platbu \+500,00 Kč/),
    ).toBeInTheDocument();
    expect(within(changeLog).getByText("od 1. 8. 2027")).toBeInTheDocument();
  });

  it("surfaces a Czech message when a new adjustment's effectiveOn precedes the contract's start", async () => {
    // "Datum účinnosti" is now a period `<select>` that only ever offers
    // dates on or after the contract's own start, so this rejection can't
    // actually be triggered through the UI itself anymore — this test
    // exists purely to verify the FIELD_ERROR_MESSAGES mapping still
    // renders correct Czech text if the server ever disagrees for some
    // other reason, regardless of what was actually submitted (mirroring
    // "surfaces a Czech message when the server rejects a new charge's
    // validFrom" above).
    fetchSpy = mockFetchRoutesByMethod({
      ...basePageHandlers(),
      [contractUrl()]: { GET: () => jsonResponse(contractSummary()) },
      [adjustmentsUrl()]: {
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
    await screen.findByRole("heading", { name: "Historie změn" });

    await user.click(screen.getByRole("button", { name: "Přidat úpravu" }));
    const dialog = await screen.findByRole("dialog", { name: "Přidat jednorázovou úpravu" });
    await user.type(within(dialog).getByLabelText("Částka"), "500");
    await user.type(within(dialog).getByLabelText("Důvod (povinný)"), "Test");
    await user.click(within(dialog).getByRole("button", { name: "Uložit úpravu" }));

    expect(
      await within(dialog).findByText("Datum účinnosti nesmí předcházet datu zahájení nájmu."),
    ).toBeInTheDocument();
    expect(
      screen.queryByText("effectiveOn must not be before the contract's startsOn."),
    ).not.toBeInTheDocument();
  });

  it("opens the planned-adjustment edit dialog pre-filled, saves via PATCH, and closes it", async () => {
    let patchBody: Record<string, unknown> | undefined;
    const future = "2099-01-01";
    fetchSpy = mockFetchRoutesByMethod({
      ...basePageHandlers(),
      [contractUrl()]: { GET: () => jsonResponse(contractSummary()) },
      [adjustmentsUrl()]: {
        GET: () => jsonResponse({ adjustments: [adjustmentSummary({ id: "planned", effectiveOn: future })] }),
      },
      [`${adjustmentsUrl()}/planned`]: {
        PATCH: (init) => {
          patchBody = init?.body ? (JSON.parse(init.body as string) as Record<string, unknown>) : undefined;
          return jsonResponse(adjustmentSummary({ id: "planned", effectiveOn: future, amountMinor: 60_000 }));
        },
      },
    });
    const user = userEvent.setup();

    renderApp(poplatkyUrl());
    const changeLog = await screen.findByRole("table", { name: "Historie změn" });
    await user.click(within(changeLog).getByRole("button", { name: "Upravit" }));

    const dialog = await screen.findByRole("dialog", { name: "Upravit naplánovanou úpravu" });
    expect(within(dialog).getByLabelText("Částka")).toHaveValue("500,00");

    await user.clear(within(dialog).getByLabelText("Částka"));
    await user.type(within(dialog).getByLabelText("Částka"), "600");
    await user.click(within(dialog).getByRole("button", { name: "Uložit úpravu" }));

    await waitFor(() =>
      expect(screen.queryByRole("dialog", { name: "Upravit naplánovanou úpravu" })).not.toBeInTheDocument(),
    );
    expect(patchBody).toMatchObject({
      kind: "debit",
      amountMinor: 60_000,
      currencyCode: "CZK",
      reason: "Pokuta za pozdní platbu",
    });
  });

  it("cancels a planned adjustment via the log's Zrušit link, calling DELETE and clearing the entry", async () => {
    let adjustments: Record<string, unknown>[] = [adjustmentSummary({ id: "planned", effectiveOn: "2099-01-01" })];
    let deleteCalls = 0;
    fetchSpy = mockFetchRoutesByMethod({
      ...basePageHandlers(),
      [contractUrl()]: { GET: () => jsonResponse(contractSummary()) },
      [adjustmentsUrl()]: { GET: () => jsonResponse({ adjustments }) },
      [`${adjustmentsUrl()}/planned`]: {
        DELETE: () => {
          deleteCalls += 1;
          adjustments = [];
          return new Response(null, { status: 204 });
        },
      },
    });
    const user = userEvent.setup();

    renderApp(poplatkyUrl());
    const changeLog = await screen.findByRole("table", { name: "Historie změn" });
    await user.click(within(changeLog).getByRole("button", { name: "Zrušit" }));

    const confirmDialog = await screen.findByRole("dialog", { name: "Zrušit naplánovanou úpravu?" });
    await user.click(within(confirmDialog).getByRole("button", { name: "Zrušit úpravu" }));

    await waitFor(() => expect(deleteCalls).toBe(1));
    await waitFor(() =>
      expect(screen.queryByRole("dialog", { name: "Zrušit naplánovanou úpravu?" })).not.toBeInTheDocument(),
    );
    expect(within(changeLog).queryByText(/Jednorázová úprava/)).not.toBeInTheDocument();
  });

  it("shows an already-effective adjustment read-only in the log, with no actions", async () => {
    const today = todayIsoDate();
    fetchSpy = mockFetchRoutesByMethod({
      ...basePageHandlers(),
      [contractUrl()]: { GET: () => jsonResponse(contractSummary({ startsOn: "2020-01-01" })) },
      [adjustmentsUrl()]: {
        GET: () => jsonResponse({ adjustments: [adjustmentSummary({ id: "past", effectiveOn: today })] }),
      },
    });

    renderApp(poplatkyUrl());
    const changeLog = await screen.findByRole("table", { name: "Historie změn" });

    const row = within(changeLog)
      .getByText(/Jednorázová úprava \(debet\)/)
      .closest('[role="row"]') as HTMLElement;
    expect(within(row).queryByText("Naplánováno")).not.toBeInTheDocument();
    expect(within(row).queryByRole("button", { name: "Upravit" })).not.toBeInTheDocument();
    expect(within(row).queryByRole("button", { name: "Zrušit" })).not.toBeInTheDocument();
  });
});
