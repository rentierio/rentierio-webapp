import { afterEach, describe, expect, it } from "vitest";
import { fireEvent, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

import { API_BASE_PATH } from "@/api/config";
import {
  authenticatedSessionHandlers,
  jsonResponse,
  mockFetchRoutesByMethod,
} from "@/test/authMocks";
import { renderApp } from "@/test/renderApp";

const PROPERTY_ID = "88888888-8888-4888-8888-888888888888";
const UNIT_ID = "99999999-9999-4999-8999-999999999999";
const PERSON_ID = "77777777-7777-4777-8777-777777777777";
const CONTRACT_ID = "aaaaaaaa-2222-4222-8222-222222222222";

function propertySummary(overrides: Record<string, unknown> = {}) {
  return {
    id: PROPERTY_ID,
    name: "Dům Křižíkova",
    formattedAddress: "Křižíkova 18, 18600 Praha",
    activeUnitCount: 1,
    status: "active",
    ...overrides,
  };
}

function unitSummary(overrides: Record<string, unknown> = {}) {
  return {
    id: UNIT_ID,
    propertyId: PROPERTY_ID,
    name: "Byt 1",
    unitNumber: null,
    unitType: "apartment",
    floorNumber: 0,
    floorLabel: "Přízemí",
    disposition: "2+kk",
    areaM2: 48.5,
    note: null,
    status: "active",
    createdAt: "2026-01-01T00:00:00Z",
    updatedAt: "2026-01-01T00:00:00Z",
    ...overrides,
  };
}

function propertyDetail(overrides: Record<string, unknown> = {}) {
  return {
    id: PROPERTY_ID,
    name: "Dům Křižíkova",
    street: "Křižíkova",
    houseNumber: "18",
    addressLine2: null,
    city: "Praha",
    postalCode: "18600",
    countryCode: "CZ",
    note: null,
    status: "active",
    formattedAddress: "Křižíkova 18, 18600 Praha",
    createdAt: "2026-01-01T00:00:00Z",
    updatedAt: "2026-01-01T00:00:00Z",
    units: [unitSummary()],
    ...overrides,
  };
}

function contractSummary(overrides: Record<string, unknown> = {}) {
  return {
    id: CONTRACT_ID,
    propertyId: PROPERTY_ID,
    propertyName: "Dům Křižíkova",
    unitId: UNIT_ID,
    unitName: "Byt 1",
    contractNumber: null,
    status: "confirmed",
    temporalState: "active",
    startsOn: "2027-01-01",
    endsOn: null,
    terminatedOn: null,
    monthlyRentAmountMinor: 1_450_000,
    currencyCode: "CZK",
    paymentDueDay: 15,
    requiredDepositAmountMinor: 0,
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

async function fillNewTenantStep(
  user: ReturnType<typeof userEvent.setup>,
  firstName: string,
  lastName: string,
) {
  await screen.findByRole("heading", { name: "Nájemníci" });
  await user.type(screen.getByLabelText("Jméno"), firstName);
  await user.type(screen.getByLabelText("Příjmení"), lastName);
  await user.click(screen.getByRole("button", { name: "Pokračovat" }));
}

async function fillPeriodStep(user: ReturnType<typeof userEvent.setup>, startsOn = "2027-01-01") {
  await screen.findByRole("heading", { name: "Doba nájmu" });
  // `userEvent.type` simulates individual keystrokes, which a native
  // `type="date"` input rejects at every intermediate (invalid) partial
  // value in jsdom — `fireEvent.change` sets the final value directly,
  // the same way a real browser's date picker UI would.
  fireEvent.change(screen.getByLabelText("Datum zahájení"), { target: { value: startsOn } });
  await user.click(screen.getByLabelText("Smlouva na dobu neurčitou"));
  await user.click(screen.getByRole("button", { name: "Pokračovat" }));
}

async function fillFinancialStep(user: ReturnType<typeof userEvent.setup>, monthlyRent = "14500") {
  await screen.findByRole("heading", { name: "Finanční podmínky" });
  await user.type(screen.getByLabelText("Měsíční nájemné (Kč)"), monthlyRent);
  // "Den splatnosti nájemného" already defaults to "1" — clear it first, or
  // `user.type` would append onto that default instead of replacing it.
  const paymentDueDayInput = screen.getByLabelText("Den splatnosti nájemného");
  await user.clear(paymentDueDayInput);
  await user.type(paymentDueDayInput, "15");
  await user.click(screen.getByRole("button", { name: "Pokračovat" }));
}

describe("NewUnitContractPage (pre-scoped to a unit)", () => {
  let fetchSpy: ReturnType<typeof mockFetchRoutesByMethod> | undefined;

  afterEach(() => {
    fetchSpy?.mockRestore();
  });

  it("creates a contract with an inline new tenant and navigates to the contract detail page", async () => {
    fetchSpy = mockFetchRoutesByMethod({
      ...baseAuthHandlers(),
      [`${API_BASE_PATH}/units/${UNIT_ID}`]: { GET: () => jsonResponse(unitSummary()) },
      [`${API_BASE_PATH}/properties/${PROPERTY_ID}`]: { GET: () => jsonResponse(propertyDetail()) },
      [`${API_BASE_PATH}/rental-contracts`]: {
        POST: () => jsonResponse(contractSummary(), 201),
      },
    });
    const user = userEvent.setup();
    const { router } = renderApp(`/app/units/${UNIT_ID}/contracts/new`);

    // The wizard opens straight on the tenants step since the unit is
    // already known.
    await screen.findByRole("heading", { name: "Nájemníci" });
    await user.type(screen.getByLabelText("Jméno"), "Jan");
    await user.type(screen.getByLabelText("Příjmení"), "Novák");
    await user.click(screen.getByRole("button", { name: "Pokračovat" }));

    await fillPeriodStep(user);
    await fillFinancialStep(user);

    await screen.findByRole("heading", { name: "Kontrola a uložení" });
    expect(screen.getByText("Dům Křižíkova · Byt 1")).toBeInTheDocument();
    expect(screen.getByText("Jan Novák")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Uložit smlouvu" }));

    await waitFor(() =>
      expect(router.state.location.pathname).toBe(`/app/contracts/${CONTRACT_ID}`),
    );
  });

  it("blocks advancing past the tenants step without a tenant", async () => {
    fetchSpy = mockFetchRoutesByMethod({
      ...baseAuthHandlers(),
      [`${API_BASE_PATH}/units/${UNIT_ID}`]: { GET: () => jsonResponse(unitSummary()) },
      [`${API_BASE_PATH}/properties/${PROPERTY_ID}`]: { GET: () => jsonResponse(propertyDetail()) },
    });
    const user = userEvent.setup();
    renderApp(`/app/units/${UNIT_ID}/contracts/new`);

    await screen.findByRole("heading", { name: "Nájemníci" });
    // No tenant has been added yet — "Přidat nájemníka" was never clicked
    // in this pre-scoped flow, so the array starts empty here.
    await user.click(screen.getByRole("button", { name: "Odebrat nájemníka 1" }));
    await user.click(screen.getByRole("button", { name: "Pokračovat" }));

    expect(await screen.findByText("Přidejte alespoň jednoho nájemníka.")).toBeInTheDocument();
  });

  it("requires a primary contact once the only primary tenant row is removed", async () => {
    fetchSpy = mockFetchRoutesByMethod({
      ...baseAuthHandlers(),
      [`${API_BASE_PATH}/units/${UNIT_ID}`]: { GET: () => jsonResponse(unitSummary()) },
      [`${API_BASE_PATH}/properties/${PROPERTY_ID}`]: { GET: () => jsonResponse(propertyDetail()) },
    });
    const user = userEvent.setup();
    renderApp(`/app/units/${UNIT_ID}/contracts/new`);

    await screen.findByRole("heading", { name: "Nájemníci" });
    // The wizard's default first row is the primary contact — add a
    // second row (not primary) and remove the first, leaving a party
    // list with no primary contact at all.
    await user.click(screen.getByRole("button", { name: "Přidat nájemníka" }));
    await user.type(screen.getAllByLabelText("Jméno")[1] as HTMLElement, "Druhý");
    await user.type(screen.getAllByLabelText("Příjmení")[1] as HTMLElement, "Nájemník");
    await user.click(screen.getByRole("button", { name: "Odebrat nájemníka 1" }));
    await user.click(screen.getByRole("button", { name: "Pokračovat" }));

    expect(await screen.findByText("Označte hlavní kontaktní osobu.")).toBeInTheDocument();
    expect(screen.queryByRole("heading", { name: "Doba nájmu" })).not.toBeInTheDocument();
  });

  it("rejects selecting the same existing person for two tenant rows", async () => {
    fetchSpy = mockFetchRoutesByMethod({
      ...baseAuthHandlers(),
      [`${API_BASE_PATH}/units/${UNIT_ID}`]: { GET: () => jsonResponse(unitSummary()) },
      [`${API_BASE_PATH}/properties/${PROPERTY_ID}`]: { GET: () => jsonResponse(propertyDetail()) },
      [`${API_BASE_PATH}/people?status=active`]: {
        GET: () =>
          jsonResponse({
            people: [
              {
                id: PERSON_ID,
                firstName: "Jan",
                lastName: "Novák",
                email: null,
                phone: null,
                status: "active",
                currentPropertyName: null,
                currentUnitName: null,
              },
            ],
          }),
      },
    });
    const user = userEvent.setup();
    renderApp(`/app/units/${UNIT_ID}/contracts/new`);

    await screen.findByRole("heading", { name: "Nájemníci" });
    await user.click(screen.getByLabelText("Existující osoba"));
    await screen.findByRole("option", { name: "Jan Novák" });
    await user.selectOptions(screen.getByLabelText("Osoba"), PERSON_ID);

    await user.click(screen.getByRole("button", { name: "Přidat nájemníka" }));
    const sourceRadios = screen.getAllByLabelText("Existující osoba");
    await user.click(sourceRadios[1] as HTMLElement);
    const personSelects = screen.getAllByLabelText("Osoba");
    await user.selectOptions(personSelects[1] as HTMLElement, PERSON_ID);

    await user.click(screen.getByRole("button", { name: "Pokračovat" }));

    expect(
      await screen.findByText("Tato osoba je již mezi nájemníky vybrána."),
    ).toBeInTheDocument();
    expect(screen.queryByRole("heading", { name: "Doba nájmu" })).not.toBeInTheDocument();
  });

  it("shows an error and does not advance when the unit is archived", async () => {
    fetchSpy = mockFetchRoutesByMethod({
      ...baseAuthHandlers(),
      [`${API_BASE_PATH}/units/${UNIT_ID}`]: {
        GET: () => jsonResponse(unitSummary({ status: "archived" })),
      },
      [`${API_BASE_PATH}/properties/${PROPERTY_ID}`]: { GET: () => jsonResponse(propertyDetail()) },
    });
    renderApp(`/app/units/${UNIT_ID}/contracts/new`);

    expect(
      await screen.findByText("K archivované jednotce nelze sjednat novou smlouvu."),
    ).toBeInTheDocument();
  });
});

describe("NewContractPage (standalone)", () => {
  let fetchSpy: ReturnType<typeof mockFetchRoutesByMethod> | undefined;

  afterEach(() => {
    fetchSpy?.mockRestore();
  });

  it("lets the user pick a property and unit, then an existing tenant", async () => {
    fetchSpy = mockFetchRoutesByMethod({
      ...baseAuthHandlers(),
      [`${API_BASE_PATH}/properties`]: { GET: () => jsonResponse({ properties: [propertySummary()] }) },
      [`${API_BASE_PATH}/properties/${PROPERTY_ID}`]: { GET: () => jsonResponse(propertyDetail()) },
      [`${API_BASE_PATH}/people?status=active`]: {
        GET: () =>
          jsonResponse({
            people: [
              {
                id: PERSON_ID,
                firstName: "Jan",
                lastName: "Novák",
                email: null,
                phone: null,
                status: "active",
                currentPropertyName: null,
                currentUnitName: null,
              },
            ],
          }),
      },
      [`${API_BASE_PATH}/rental-contracts`]: { POST: () => jsonResponse(contractSummary(), 201) },
    });
    const user = userEvent.setup();
    const { router } = renderApp("/app/contracts/new");

    await screen.findByRole("heading", { name: "Jednotka" });
    await screen.findByRole("option", { name: "Dům Křižíkova" });
    await user.selectOptions(screen.getByLabelText("Nemovitost"), "Dům Křižíkova");
    await screen.findByRole("option", { name: "Byt 1" });
    await user.selectOptions(screen.getByLabelText("Jednotka"), "Byt 1");
    await user.click(screen.getByRole("button", { name: "Pokračovat" }));

    await screen.findByRole("heading", { name: "Nájemníci" });
    // The wizard already seeds one default (new-person) tenant row —
    // switch it to "existing" rather than adding a second one.
    await user.click(screen.getByLabelText("Existující osoba"));
    await screen.findByRole("option", { name: "Jan Novák" });
    await user.selectOptions(screen.getByLabelText("Osoba"), PERSON_ID);
    await user.click(screen.getByRole("button", { name: "Pokračovat" }));

    await fillPeriodStep(user);
    await fillFinancialStep(user);

    await screen.findByRole("heading", { name: "Kontrola a uložení" });
    await user.click(screen.getByRole("button", { name: "Uložit smlouvu" }));

    await waitFor(() =>
      expect(router.state.location.pathname).toBe(`/app/contracts/${CONTRACT_ID}`),
    );
  });

  it("maps a period-conflict error from the server back to the period step", async () => {
    fetchSpy = mockFetchRoutesByMethod({
      ...baseAuthHandlers(),
      [`${API_BASE_PATH}/units/${UNIT_ID}`]: { GET: () => jsonResponse(unitSummary()) },
      [`${API_BASE_PATH}/properties/${PROPERTY_ID}`]: { GET: () => jsonResponse(propertyDetail()) },
      [`${API_BASE_PATH}/rental-contracts`]: {
        POST: () =>
          jsonResponse(
            { error: { code: "contract_period_conflict", message: "overlaps" } },
            409,
          ),
      },
    });
    const user = userEvent.setup();
    renderApp(`/app/units/${UNIT_ID}/contracts/new`);

    await screen.findByRole("heading", { name: "Nájemníci" });
    await user.type(screen.getByLabelText("Jméno"), "Jan");
    await user.type(screen.getByLabelText("Příjmení"), "Novák");
    await user.click(screen.getByRole("button", { name: "Pokračovat" }));

    await fillPeriodStep(user);
    await fillFinancialStep(user);

    await screen.findByRole("heading", { name: "Kontrola a uložení" });
    await user.click(screen.getByRole("button", { name: "Uložit smlouvu" }));

    // The conflict is about the chosen period, so the wizard must return
    // there rather than staying on the review step or resetting entirely.
    await screen.findByRole("heading", { name: "Doba nájmu" });
    expect(
      screen.getByText("Zvolené období se překrývá s jinou smlouvou na této jednotce."),
    ).toBeInTheDocument();
  });

  it("maps a server-side validation error for the financial terms back to the financial step", async () => {
    fetchSpy = mockFetchRoutesByMethod({
      ...baseAuthHandlers(),
      [`${API_BASE_PATH}/units/${UNIT_ID}`]: { GET: () => jsonResponse(unitSummary()) },
      [`${API_BASE_PATH}/properties/${PROPERTY_ID}`]: { GET: () => jsonResponse(propertyDetail()) },
      [`${API_BASE_PATH}/rental-contracts`]: {
        POST: () =>
          jsonResponse(
            {
              error: {
                code: "validation_failed",
                message: "The request contains invalid fields.",
                details: {
                  fields: [
                    {
                      field: "monthlyRentAmountMinor",
                      code: "out_of_range",
                      message: "monthlyRentAmountMinor must be a positive amount.",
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
    renderApp(`/app/units/${UNIT_ID}/contracts/new`);

    await fillNewTenantStep(user, "Jan", "Novák");
    await fillPeriodStep(user);
    await fillFinancialStep(user);

    await screen.findByRole("heading", { name: "Kontrola a uložení" });
    await user.click(screen.getByRole("button", { name: "Uložit smlouvu" }));

    // The invalid field belongs to the financial step, not the review step
    // it was submitted from, and the already-entered tenant/period data
    // must not be reset.
    await screen.findByRole("heading", { name: "Finanční podmínky" });
    expect(screen.getByText("Uložení se nezdařilo")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Zpět" }));
    await screen.findByRole("heading", { name: "Doba nájmu" });
    await user.click(screen.getByRole("button", { name: "Zpět" }));
    await screen.findByRole("heading", { name: "Nájemníci" });
    expect(screen.getByLabelText("Jméno")).toHaveValue("Jan");
  });
});
