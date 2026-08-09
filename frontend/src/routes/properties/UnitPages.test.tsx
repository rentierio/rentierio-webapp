import { afterEach, describe, expect, it } from "vitest";
import { screen, waitFor } from "@testing-library/react";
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
    units: [],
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

function baseAuthHandlers() {
  const auth = authenticatedSessionHandlers();
  return {
    [`${API_BASE_PATH}/auth/refresh`]: { POST: auth[`${API_BASE_PATH}/auth/refresh`] },
    [`${API_BASE_PATH}/auth/me`]: { GET: auth[`${API_BASE_PATH}/auth/me`] },
  };
}

// Both `AddUnitPage` and `EditUnitPage` are now redirect-only routes: the
// actual add/edit UI is `UnitEditDialog`, opened over `PropertyDetailPage`
// via `?addUnit=1`/`?editUnit=<unitId>`. These tests exercise the redirect
// landing on that dialog, not a standalone page — see UnitEditDialog.test.tsx
// for dialog behavior exercised directly from PropertyDetailPage.
describe("AddUnitPage", () => {
  let fetchSpy: ReturnType<typeof mockFetchRoutesByMethod> | undefined;

  afterEach(() => {
    fetchSpy?.mockRestore();
  });

  it("redirects to the property detail page and opens the add-unit dialog there", async () => {
    let capturedUrl: string | undefined;
    fetchSpy = mockFetchRoutesByMethod({
      ...baseAuthHandlers(),
      [`${API_BASE_PATH}/properties/${PROPERTY_ID}`]: { GET: () => jsonResponse(propertyDetail()) },
      [`${API_BASE_PATH}/properties/${PROPERTY_ID}/units`]: {
        POST: () => {
          capturedUrl = `${API_BASE_PATH}/properties/${PROPERTY_ID}/units`;
          return jsonResponse(unitSummary({ name: "Garáž" }));
        },
      },
    });
    const user = userEvent.setup();
    const { router } = renderApp(`/app/properties/${PROPERTY_ID}/units/new`);

    await screen.findByRole("heading", { name: "Přidat jednotku" });
    await waitFor(() => expect(router.state.location.pathname).toBe(`/app/properties/${PROPERTY_ID}`));
    expect(router.state.location.search).toMatchObject({ addUnit: true });

    await user.type(screen.getByLabelText("Název jednotky"), "Garáž");
    await user.click(screen.getByRole("button", { name: "Přidat jednotku" }));

    await waitFor(() =>
      expect(screen.queryByRole("heading", { name: "Přidat jednotku" })).not.toBeInTheDocument(),
    );
    expect(capturedUrl).toBe(`${API_BASE_PATH}/properties/${PROPERTY_ID}/units`);
  });

  it("shows a Czech message when the unit name is already used in this property", async () => {
    fetchSpy = mockFetchRoutesByMethod({
      ...baseAuthHandlers(),
      [`${API_BASE_PATH}/properties/${PROPERTY_ID}`]: { GET: () => jsonResponse(propertyDetail()) },
      [`${API_BASE_PATH}/properties/${PROPERTY_ID}/units`]: {
        POST: () =>
          jsonResponse(
            { error: { code: "duplicate_unit_name", message: "duplicate" } },
            409,
          ),
      },
    });
    const user = userEvent.setup();
    renderApp(`/app/properties/${PROPERTY_ID}/units/new`);

    await screen.findByRole("heading", { name: "Přidat jednotku" });
    await user.type(screen.getByLabelText("Název jednotky"), "Byt 1");
    await user.click(screen.getByRole("button", { name: "Přidat jednotku" }));

    expect(
      await screen.findByText("Název jednotky se v této nemovitosti již používá."),
    ).toBeInTheDocument();
  });
});

describe("EditUnitPage", () => {
  let fetchSpy: ReturnType<typeof mockFetchRoutesByMethod> | undefined;

  afterEach(() => {
    fetchSpy?.mockRestore();
  });

  it("redirects to the unit's property and opens the edit-unit dialog pre-filled", async () => {
    fetchSpy = mockFetchRoutesByMethod({
      ...baseAuthHandlers(),
      [`${API_BASE_PATH}/properties/${PROPERTY_ID}`]: {
        GET: () => jsonResponse(propertyDetail({ units: [unitSummary()] })),
      },
      [`${API_BASE_PATH}/units/${UNIT_ID}`]: {
        GET: () => jsonResponse(unitSummary()),
        PATCH: () => jsonResponse(unitSummary({ name: "Byt 1 (renovovaný)" })),
      },
    });
    const user = userEvent.setup();
    const { router } = renderApp(`/app/units/${UNIT_ID}/edit`);

    const nameInput = await screen.findByLabelText("Název jednotky");
    await waitFor(() => expect(router.state.location.pathname).toBe(`/app/properties/${PROPERTY_ID}`));
    expect(router.state.location.search).toMatchObject({ editUnit: UNIT_ID });
    expect(nameInput).toHaveValue("Byt 1");
    expect(screen.getByLabelText("Dispozice (nepovinné)")).toHaveValue("2+kk");

    await user.clear(nameInput);
    await user.type(nameInput, "Byt 1 (renovovaný)");
    await user.click(screen.getByRole("button", { name: "Uložit změny" }));

    await waitFor(() =>
      expect(screen.queryByRole("heading", { name: "Upravit jednotku" })).not.toBeInTheDocument(),
    );
  });

  it("shows a not-found message for a unit that doesn't exist in this workspace", async () => {
    fetchSpy = mockFetchRoutesByMethod({
      ...baseAuthHandlers(),
      [`${API_BASE_PATH}/units/${UNIT_ID}`]: {
        GET: () => jsonResponse({ error: { code: "unit_not_found", message: "not found" } }, 404),
      },
    });

    renderApp(`/app/units/${UNIT_ID}/edit`);

    expect(await screen.findByText("Tato jednotka nebyla nalezena.")).toBeInTheDocument();
  });
});
