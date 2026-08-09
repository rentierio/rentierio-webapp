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

/** A pending-change row's own text ("Návrh …") is split across a `<span>`
 * (the bold "Návrh" word) and plain sibling text — `getByText`'s default
 * matcher can't match text split across elements, so this checks each
 * element's own full (whitespace-normalized) `textContent` instead. Only
 * the row's own `<p>` has exactly this text; its wrapping `<div>` also
 * contains the Upravit/Zrušit buttons' text, so it never falsely matches. */
function pendingRowText(text: string) {
  return (_content: string, element: Element | null) =>
    (element?.textContent ?? "").replace(/\s+/g, " ").trim() === text;
}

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
    pendingEndsOnChange: null,
    pendingPaymentDueDayChange: null,
    pendingMonthlyRentAmountChange: null,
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

  it("never offers a way to edit a signed contract's own terms", async () => {
    fetchSpy = mockFetchRoutesByMethod({
      ...baseAuthHandlers(),
      [`${API_BASE_PATH}/rental-contracts/${CONTRACT_ID}`]: {
        GET: () => jsonResponse(contractSummary()),
      },
    });

    renderApp(`/app/contracts/${CONTRACT_ID}`);

    await screen.findByRole("heading", { name: "Dům Křižíkova · Byt 1" });
    // A confirmed (signed) contract's contractNumber/startsOn/
    // requiredDepositAmountMinor/note can no longer be edited at all —
    // there is no "Upravit smlouvu" link or route anymore. Only the
    // pending-change proposals for doba nájmu/den splatnosti remain.
    expect(screen.queryByRole("link", { name: "Upravit" })).not.toBeInTheDocument();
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

  it("offers a single 'Navrhnout změnu' in the card header, opening a picker for doba nájmu/nájemné/den splatnosti", async () => {
    fetchSpy = mockFetchRoutesByMethod({
      ...baseAuthHandlers(),
      [`${API_BASE_PATH}/rental-contracts/${CONTRACT_ID}`]: { GET: () => jsonResponse(contractSummary()) },
    });
    const user = userEvent.setup();

    renderApp(`/app/contracts/${CONTRACT_ID}`);
    await screen.findByRole("heading", { name: "Dům Křižíkova · Byt 1" });

    // Exactly one "Navrhnout změnu" link in the header — never one glued
    // under the last field in the grid — even though three independent
    // conditions can each have a proposal.
    expect(screen.getAllByRole("button", { name: "Navrhnout změnu" })).toHaveLength(1);
    await user.click(screen.getByRole("button", { name: "Navrhnout změnu" }));
    expect(screen.getByRole("button", { name: "Doba nájmu" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Nájemné" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Den splatnosti" })).toBeInTheDocument();
    // No card-wide footer without any live proposal.
    expect(screen.queryByText(/navržená změna|navržené změny|navržených změn/)).not.toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Vytvořit dodatek v Dokumentech" })).not.toBeInTheDocument();
  });

  it("hides 'Navrhnout změnu' once a contract is cancelled or terminated", async () => {
    fetchSpy = mockFetchRoutesByMethod({
      ...baseAuthHandlers(),
      [`${API_BASE_PATH}/rental-contracts/${CONTRACT_ID}`]: {
        GET: () => jsonResponse(contractSummary({ status: "cancelled", temporalState: "cancelled" })),
      },
    });

    renderApp(`/app/contracts/${CONTRACT_ID}`);
    await screen.findByRole("heading", { name: "Dům Křižíkova · Byt 1" });

    expect(screen.queryAllByRole("button", { name: "Navrhnout změnu" })).toHaveLength(0);
  });

  it("skips the picker and opens the dialog directly when exactly one condition still has no pending change", async () => {
    fetchSpy = mockFetchRoutesByMethod({
      ...baseAuthHandlers(),
      [`${API_BASE_PATH}/rental-contracts/${CONTRACT_ID}`]: {
        GET: () =>
          jsonResponse(
            contractSummary({
              pendingEndsOnChange: { endsOn: "2028-12-31", proposedAt: "2027-01-02T00:00:00Z" },
              pendingMonthlyRentAmountChange: {
                monthlyRentAmountMinor: 1_600_000,
                proposedAt: "2027-01-02T00:00:00Z",
              },
            }),
          ),
      },
    });
    const user = userEvent.setup();

    renderApp(`/app/contracts/${CONTRACT_ID}`);
    await screen.findByRole("heading", { name: "Dům Křižíkova · Byt 1" });

    await user.click(screen.getByRole("button", { name: "Navrhnout změnu" }));
    expect(await screen.findByRole("dialog", { name: "Navrhnout změnu dne splatnosti" })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Den splatnosti" })).not.toBeInTheDocument();
  });

  it("proposes an ends_on change, showing the amber preview, then edits and cancels it", async () => {
    let contract = contractSummary();
    let capturedBody: Record<string, unknown> | undefined;
    fetchSpy = mockFetchRoutesByMethod({
      ...baseAuthHandlers(),
      [`${API_BASE_PATH}/rental-contracts/${CONTRACT_ID}`]: { GET: () => jsonResponse(contract) },
      [`${API_BASE_PATH}/rental-contracts/${CONTRACT_ID}/pending-ends-on-change`]: {
        POST: (init) => {
          capturedBody = init?.body ? (JSON.parse(init.body as string) as Record<string, unknown>) : undefined;
          contract = contractSummary({
            pendingEndsOnChange: { ...capturedBody, proposedAt: "2027-01-02T00:00:00Z" },
          });
          return jsonResponse(contract);
        },
        DELETE: () => {
          contract = contractSummary();
          return jsonResponse(contract);
        },
      },
    });
    const user = userEvent.setup();

    renderApp(`/app/contracts/${CONTRACT_ID}`);
    await screen.findByRole("heading", { name: "Dům Křižíkova · Byt 1" });

    await user.click(screen.getByRole("button", { name: "Navrhnout změnu" }));
    await user.click(screen.getByRole("button", { name: "Doba nájmu" }));
    const dialog = await screen.findByRole("dialog", { name: "Navrhnout změnu doby nájmu" });
    fireEvent.change(within(dialog).getByLabelText("Nové datum ukončení"), {
      target: { value: "2028-12-31" },
    });
    await user.click(within(dialog).getByRole("button", { name: "Navrhnout změnu" }));

    await waitFor(() =>
      expect(screen.queryByRole("dialog", { name: "Navrhnout změnu doby nájmu" })).not.toBeInTheDocument(),
    );
    expect(capturedBody).toMatchObject({ endsOn: "2028-12-31" });
    // The original "Doba nájmu" value is untouched — still shown — and the
    // proposal renders as its own inline "Návrh" line, not a card-wide
    // amber banner, right under the condition it targets.
    expect(screen.getByText("1. 1. 2027 – 31. 12. 2027")).toBeInTheDocument();
    expect(
      await screen.findByText(pendingRowText("Návrh do 31. 12. 2028 · prodloužení nájmu")),
    ).toBeInTheDocument();
    // The picker no longer offers a fresh "Doba nájmu" proposal while one
    // is already pending — only the two remaining conditions.
    await user.click(screen.getByRole("button", { name: "Navrhnout změnu" }));
    expect(screen.queryByRole("button", { name: "Doba nájmu" })).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Nájemné" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Den splatnosti" })).toBeInTheDocument();
    await user.keyboard("{Escape}");
    // The card footer only appears once a proposal exists.
    expect(screen.getByText(/^1 navržená změna ·/)).toBeInTheDocument();
    expect(
      screen.getByRole("link", { name: "Vytvořit dodatek v Dokumentech" }),
    ).toHaveAttribute("href", `/app/contracts/${CONTRACT_ID}/dokumenty`);

    // Editing reopens the dialog pre-filled and cancelling from inside it
    // opens the confirm dialog.
    await user.click(screen.getByRole("button", { name: "Upravit navrženou změnu doby nájmu" }));
    const editDialog = await screen.findByRole("dialog", { name: "Upravit navrženou změnu doby nájmu" });
    expect(within(editDialog).getByLabelText("Nové datum ukončení")).toHaveValue("2028-12-31");
    await user.click(within(editDialog).getByRole("button", { name: "Zrušit navrženou změnu" }));

    const confirmDialog = await screen.findByRole("dialog", { name: "Zrušit navrženou změnu doby nájmu?" });
    await user.click(within(confirmDialog).getByRole("button", { name: "Zrušit návrh" }));

    await waitFor(() =>
      expect(screen.queryByText(pendingRowText("Návrh do 31. 12. 2028 · prodloužení nájmu"))).not.toBeInTheDocument(),
    );
    // "Doba nájmu" is back among the picker's own items once its proposal
    // is gone, and the footer disappears entirely.
    await user.click(screen.getByRole("button", { name: "Navrhnout změnu" }));
    expect(screen.getByRole("button", { name: "Doba nájmu" })).toBeInTheDocument();
    await user.keyboard("{Escape}");
    expect(screen.queryByText(/navržená změna|navržené změny|navržených změn/)).not.toBeInTheDocument();
  });

  it("proposes and cancels a pending payment_due_day change", async () => {
    let contract = contractSummary();
    fetchSpy = mockFetchRoutesByMethod({
      ...baseAuthHandlers(),
      [`${API_BASE_PATH}/rental-contracts/${CONTRACT_ID}`]: { GET: () => jsonResponse(contract) },
      [`${API_BASE_PATH}/rental-contracts/${CONTRACT_ID}/pending-payment-due-day-change`]: {
        POST: () => {
          contract = contractSummary({
            pendingPaymentDueDayChange: {
              paymentDueDay: 20,
              proposedAt: "2027-01-02T00:00:00Z",
            },
          });
          return jsonResponse(contract);
        },
        DELETE: () => {
          contract = contractSummary();
          return jsonResponse(contract);
        },
      },
    });
    const user = userEvent.setup();

    renderApp(`/app/contracts/${CONTRACT_ID}`);
    await screen.findByRole("heading", { name: "Dům Křižíkova · Byt 1" });

    await user.click(screen.getByRole("button", { name: "Navrhnout změnu" }));
    await user.click(screen.getByRole("button", { name: "Den splatnosti" }));
    const dialog = await screen.findByRole("dialog", { name: "Navrhnout změnu dne splatnosti" });
    await user.clear(within(dialog).getByLabelText("Nový den splatnosti"));
    await user.type(within(dialog).getByLabelText("Nový den splatnosti"), "20");
    await user.click(within(dialog).getByRole("button", { name: "Navrhnout změnu" }));

    expect(await screen.findByText(pendingRowText("Návrh 20. den v měsíci · změna dne splatnosti"))).toBeInTheDocument();
    // The original "Den splatnosti" value is untouched.
    expect(screen.getByText("15. den v měsíci")).toBeInTheDocument();
    expect(screen.getByText(/^1 navržená změna ·/)).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "Zrušit navrženou změnu dne splatnosti" }));
    const confirmDialog = await screen.findByRole("dialog", {
      name: "Zrušit navrženou změnu dne splatnosti?",
    });
    await user.click(within(confirmDialog).getByRole("button", { name: "Zrušit návrh" }));

    await waitFor(() =>
      expect(screen.queryByText(pendingRowText("Návrh 20. den v měsíci · změna dne splatnosti"))).not.toBeInTheDocument(),
    );
    expect(screen.queryByText(/navržená změna|navržené změny|navržených změn/)).not.toBeInTheDocument();
  });

  it("proposes, edits, and cancels a pending monthly rent amount change", async () => {
    let contract = contractSummary();
    let capturedBody: Record<string, unknown> | undefined;
    fetchSpy = mockFetchRoutesByMethod({
      ...baseAuthHandlers(),
      [`${API_BASE_PATH}/rental-contracts/${CONTRACT_ID}`]: { GET: () => jsonResponse(contract) },
      [`${API_BASE_PATH}/rental-contracts/${CONTRACT_ID}/pending-monthly-rent-amount-change`]: {
        POST: (init) => {
          capturedBody = init?.body ? (JSON.parse(init.body as string) as Record<string, unknown>) : undefined;
          contract = contractSummary({
            pendingMonthlyRentAmountChange: { ...capturedBody, proposedAt: "2027-01-02T00:00:00Z" },
          });
          return jsonResponse(contract);
        },
        DELETE: () => {
          contract = contractSummary();
          return jsonResponse(contract);
        },
      },
    });
    const user = userEvent.setup();

    renderApp(`/app/contracts/${CONTRACT_ID}`);
    await screen.findByRole("heading", { name: "Dům Křižíkova · Byt 1" });

    await user.click(screen.getByRole("button", { name: "Navrhnout změnu" }));
    await user.click(screen.getByRole("button", { name: "Nájemné" }));
    const dialog = await screen.findByRole("dialog", { name: "Navrhnout změnu nájemného" });
    await user.clear(within(dialog).getByLabelText("Nové měsíční nájemné (CZK)"));
    await user.type(within(dialog).getByLabelText("Nové měsíční nájemné (CZK)"), "16000");
    await user.click(within(dialog).getByRole("button", { name: "Navrhnout změnu" }));

    await waitFor(() =>
      expect(screen.queryByRole("dialog", { name: "Navrhnout změnu nájemného" })).not.toBeInTheDocument(),
    );
    expect(capturedBody).toMatchObject({ monthlyRentAmountMinor: 1_600_000 });
    // The original "Smluvní měsíční nájemné" value is untouched.
    expect(screen.getByText("14 500,00 Kč")).toBeInTheDocument();
    expect(
      await screen.findByText(pendingRowText("Návrh 16 000,00 Kč · navýšení nájemného")),
    ).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "Upravit navrženou změnu nájemného" }));
    const editDialog = await screen.findByRole("dialog", { name: "Upravit navrženou změnu nájemného" });
    expect(within(editDialog).getByLabelText("Nové měsíční nájemné (CZK)")).toHaveValue("16000,00");
    await user.click(within(editDialog).getByRole("button", { name: "Zrušit navrženou změnu" }));

    const confirmDialog = await screen.findByRole("dialog", { name: "Zrušit navrženou změnu nájemného?" });
    await user.click(within(confirmDialog).getByRole("button", { name: "Zrušit návrh" }));

    await waitFor(() =>
      expect(screen.queryByText(pendingRowText("Návrh 16 000,00 Kč · navýšení nájemného"))).not.toBeInTheDocument(),
    );
  });

  it("shows the correct plural form and the nearest effective date with two pending proposals, and Zrušit removes only one", async () => {
    let contract = contractSummary({
      pendingEndsOnChange: { endsOn: "2028-12-31", proposedAt: "2027-01-05T00:00:00Z" },
      pendingPaymentDueDayChange: { paymentDueDay: 20, proposedAt: "2027-01-02T00:00:00Z" },
    });
    fetchSpy = mockFetchRoutesByMethod({
      ...baseAuthHandlers(),
      [`${API_BASE_PATH}/rental-contracts/${CONTRACT_ID}`]: { GET: () => jsonResponse(contract) },
      [`${API_BASE_PATH}/rental-contracts/${CONTRACT_ID}/pending-ends-on-change`]: {
        DELETE: () => {
          contract = contractSummary({
            pendingPaymentDueDayChange: { paymentDueDay: 20, proposedAt: "2027-01-02T00:00:00Z" },
          });
          return jsonResponse(contract);
        },
      },
    });
    const user = userEvent.setup();

    renderApp(`/app/contracts/${CONTRACT_ID}`);
    await screen.findByRole("heading", { name: "Dům Křižíkova · Byt 1" });

    expect(await screen.findByText(pendingRowText("Návrh do 31. 12. 2028 · prodloužení nájmu"))).toBeInTheDocument();
    expect(screen.getByText(pendingRowText("Návrh 20. den v měsíci · změna dne splatnosti"))).toBeInTheDocument();
    // 2027-01-02 (paymentDueDay) is earlier than 2027-01-05 (endsOn) — the
    // footer shows the nearest of the two proposedAt dates.
    expect(screen.getByText("2 navržené změny · účinnost od 2. 1. 2027. Schválí je až podepsaný dodatek.")).toBeInTheDocument();
    // Only "nájemné" has no pending change here, so the single header
    // trigger opens its dialog directly — no picker needed for one item.
    await user.click(screen.getByRole("button", { name: "Navrhnout změnu" }));
    expect(await screen.findByRole("dialog", { name: "Navrhnout změnu nájemného" })).toBeInTheDocument();
    await user.keyboard("{Escape}");

    await user.click(screen.getByRole("button", { name: "Zrušit navrženou změnu doby nájmu" }));
    const confirmDialog = await screen.findByRole("dialog", { name: "Zrušit navrženou změnu doby nájmu?" });
    await user.click(within(confirmDialog).getByRole("button", { name: "Zrušit návrh" }));

    // Cancelling one proposal leaves the other untouched.
    await waitFor(() =>
      expect(screen.queryByText(pendingRowText("Návrh do 31. 12. 2028 · prodloužení nájmu"))).not.toBeInTheDocument(),
    );
    expect(screen.getByText(pendingRowText("Návrh 20. den v měsíci · změna dne splatnosti"))).toBeInTheDocument();
    expect(screen.getByText(/^1 navržená změna ·/)).toBeInTheDocument();
  });
});
