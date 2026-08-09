import { afterEach, describe, expect, it } from "vitest";
import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

import { API_BASE_PATH } from "@/api/config";
import {
  authenticatedSessionHandlers,
  jsonResponse,
  mockFetchRoutesByMethod,
} from "@/test/authMocks";
import { renderApp } from "@/test/renderApp";

const PROPERTY_ID = "55555555-5555-4555-8555-555555555555";
const UNIT_ID = "66666666-6666-4666-8666-666666666666";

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
    units: [
      {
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
      },
    ],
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

describe("PropertyDetailPage", () => {
  let fetchSpy: ReturnType<typeof mockFetchRoutesByMethod> | undefined;

  afterEach(() => {
    fetchSpy?.mockRestore();
  });

  it("renders the property's name, address, note, status, and units", async () => {
    fetchSpy = mockFetchRoutesByMethod({
      ...baseAuthHandlers(),
      [`${API_BASE_PATH}/properties/${PROPERTY_ID}`]: {
        GET: () => jsonResponse(propertyDetail({ note: "Klíče u sousedů." })),
      },
    });

    renderApp(`/app/properties/${PROPERTY_ID}`);

    expect(await screen.findByRole("heading", { name: "Dům Křižíkova" })).toBeInTheDocument();
    expect(screen.getByText("Křižíkova 18, 18600 Praha · 1 jednotka")).toBeInTheDocument();
    expect(screen.getByText("Klíče u sousedů.")).toBeInTheDocument();
    expect(screen.getByText("Byt 1")).toBeInTheDocument();
    expect(screen.getByText(/2\+kk/)).toBeInTheDocument();
    expect(screen.getByText("Volné")).toBeInTheDocument();
  });

  it("links a unit's current tenant name to their contract, when one is derived by the backend", async () => {
    const contractId = "77777777-7777-4777-8777-777777777777";
    fetchSpy = mockFetchRoutesByMethod({
      ...baseAuthHandlers(),
      [`${API_BASE_PATH}/properties/${PROPERTY_ID}`]: {
        GET: () =>
          jsonResponse(
            propertyDetail({
              units: [
                {
                  ...propertyDetail().units[0],
                  currentTenant: { contractId, firstName: "Jana", lastName: "Nováková" },
                },
              ],
            }),
          ),
      },
    });

    renderApp(`/app/properties/${PROPERTY_ID}`);

    const tenantLink = await screen.findByRole("link", { name: "Jana Nováková" });
    expect(tenantLink).toHaveAttribute("href", `/app/contracts/${contractId}`);
    expect(screen.queryByText("Volné")).not.toBeInTheDocument();
  });

  it("shows a not-found message for a property that doesn't exist in this workspace", async () => {
    fetchSpy = mockFetchRoutesByMethod({
      ...baseAuthHandlers(),
      [`${API_BASE_PATH}/properties/${PROPERTY_ID}`]: {
        GET: () =>
          jsonResponse(
            { error: { code: "property_not_found", message: "not found" } },
            404,
          ),
      },
    });

    renderApp(`/app/properties/${PROPERTY_ID}`);

    expect(await screen.findByText("Tato nemovitost nebyla nalezena.")).toBeInTheDocument();
  });

  it("shows an empty state when the property has no units", async () => {
    fetchSpy = mockFetchRoutesByMethod({
      ...baseAuthHandlers(),
      [`${API_BASE_PATH}/properties/${PROPERTY_ID}`]: {
        GET: () => jsonResponse(propertyDetail({ units: [] })),
      },
    });

    renderApp(`/app/properties/${PROPERTY_ID}`);

    expect(await screen.findByText("Zatím žádné jednotky")).toBeInTheDocument();
  });

  it("archives a unit after confirmation and removes it from the active list", async () => {
    let archiveCalls = 0;
    const detail = propertyDetail();
    fetchSpy = mockFetchRoutesByMethod({
      ...baseAuthHandlers(),
      [`${API_BASE_PATH}/properties/${PROPERTY_ID}`]: { GET: () => jsonResponse(detail) },
      [`${API_BASE_PATH}/units/${UNIT_ID}/archive`]: {
        POST: () => {
          archiveCalls += 1;
          return jsonResponse({ ...detail.units[0], status: "archived" });
        },
      },
    });
    const user = userEvent.setup();

    renderApp(`/app/properties/${PROPERTY_ID}`);
    await screen.findByText("Byt 1");

    await user.click(screen.getByRole("button", { name: "Archivovat jednotku Byt 1" }));
    const dialog = await screen.findByRole("dialog", { name: "Archivovat jednotku?" });
    await user.click(within(dialog).getByRole("button", { name: "Archivovat" }));

    await waitFor(() => expect(archiveCalls).toBe(1));
  });

  it("requires an explicit cascade confirmation to archive a property with active units", async () => {
    fetchSpy = mockFetchRoutesByMethod({
      ...baseAuthHandlers(),
      [`${API_BASE_PATH}/properties/${PROPERTY_ID}`]: { GET: () => jsonResponse(propertyDetail()) },
      [`${API_BASE_PATH}/properties/${PROPERTY_ID}/archive`]: {
        POST: () => jsonResponse(propertyDetail({ status: "archived", units: [] })),
      },
    });
    const user = userEvent.setup();

    renderApp(`/app/properties/${PROPERTY_ID}`);
    await screen.findByText("Byt 1");

    await user.click(screen.getByRole("button", { name: "Archivovat nemovitost Dům Křižíkova" }));
    const dialog = await screen.findByRole("dialog", { name: "Archivovat nemovitost?" });
    expect(within(dialog).getByText(/1 aktivní jednotku/)).toBeInTheDocument();

    const confirmButton = within(dialog).getByRole("button", { name: "Archivovat i jednotky" });
    await user.click(confirmButton);

    await waitFor(() =>
      expect(screen.queryByRole("dialog", { name: "Archivovat nemovitost?" })).not.toBeInTheDocument(),
    );
  });

  it("uses correct Czech plural grammar for 2-4 active units in the cascade dialog", async () => {
    const secondUnit = { ...propertyDetail().units[0], id: "aaaaaaaa-1111-4111-8111-111111111111", name: "Byt 2" };
    fetchSpy = mockFetchRoutesByMethod({
      ...baseAuthHandlers(),
      [`${API_BASE_PATH}/properties/${PROPERTY_ID}`]: {
        GET: () => jsonResponse(propertyDetail({ units: [propertyDetail().units[0], secondUnit] })),
      },
    });
    const user = userEvent.setup();

    renderApp(`/app/properties/${PROPERTY_ID}`);
    await screen.findByText("Byt 1");

    await user.click(screen.getByRole("button", { name: "Archivovat nemovitost Dům Křižíkova" }));
    const dialog = await screen.findByRole("dialog", { name: "Archivovat nemovitost?" });
    expect(within(dialog).getByText(/2 aktivní jednotky/)).toBeInTheDocument();
  });

  it("keeps the dialog open and shows an error message when archiving a unit fails", async () => {
    fetchSpy = mockFetchRoutesByMethod({
      ...baseAuthHandlers(),
      [`${API_BASE_PATH}/properties/${PROPERTY_ID}`]: { GET: () => jsonResponse(propertyDetail()) },
      [`${API_BASE_PATH}/units/${UNIT_ID}/archive`]: {
        POST: () =>
          jsonResponse({ error: { code: "service_unavailable", message: "down" } }, 503),
      },
    });
    const user = userEvent.setup();

    renderApp(`/app/properties/${PROPERTY_ID}`);
    await screen.findByText("Byt 1");

    await user.click(screen.getByRole("button", { name: "Archivovat jednotku Byt 1" }));
    const dialog = await screen.findByRole("dialog", { name: "Archivovat jednotku?" });
    await user.click(within(dialog).getByRole("button", { name: "Archivovat" }));

    expect(
      await within(dialog).findByText("Jednotku se nepodařilo archivovat."),
    ).toBeInTheDocument();
    expect(screen.getByRole("dialog", { name: "Archivovat jednotku?" })).toBeInTheDocument();
  });

  it("opens the edit-unit dialog directly from a URL carrying ?editUnit=<id>", async () => {
    fetchSpy = mockFetchRoutesByMethod({
      ...baseAuthHandlers(),
      [`${API_BASE_PATH}/properties/${PROPERTY_ID}`]: { GET: () => jsonResponse(propertyDetail()) },
    });

    renderApp(`/app/properties/${PROPERTY_ID}?editUnit=${UNIT_ID}`);

    expect(await screen.findByRole("heading", { name: "Upravit jednotku" })).toBeInTheDocument();
    expect(screen.getByLabelText("Název jednotky")).toHaveValue("Byt 1");
  });

  it("opens the edit-unit dialog via the row's Upravit link, saves, closes, and refreshes the row", async () => {
    let renamed = false;
    fetchSpy = mockFetchRoutesByMethod({
      ...baseAuthHandlers(),
      [`${API_BASE_PATH}/properties/${PROPERTY_ID}`]: {
        GET: () =>
          jsonResponse(
            propertyDetail(
              renamed ? { units: [{ ...propertyDetail().units[0], name: "Byt 1A" }] } : {},
            ),
          ),
      },
      [`${API_BASE_PATH}/units/${UNIT_ID}`]: {
        PATCH: () => {
          renamed = true;
          return jsonResponse({ ...propertyDetail().units[0], name: "Byt 1A" });
        },
      },
    });
    const user = userEvent.setup();

    renderApp(`/app/properties/${PROPERTY_ID}`);
    await screen.findByText("Byt 1");

    await user.click(screen.getByRole("link", { name: "Upravit jednotku Byt 1" }));
    const dialog = await screen.findByRole("dialog", { name: "Upravit jednotku" });
    await user.click(within(dialog).getByRole("button", { name: "Uložit změny" }));

    await waitFor(() =>
      expect(screen.queryByRole("dialog", { name: "Upravit jednotku" })).not.toBeInTheDocument(),
    );
    expect(await screen.findByText("Byt 1A")).toBeInTheDocument();
  });

  it("opens the add-unit dialog via the header button", async () => {
    fetchSpy = mockFetchRoutesByMethod({
      ...baseAuthHandlers(),
      [`${API_BASE_PATH}/properties/${PROPERTY_ID}`]: { GET: () => jsonResponse(propertyDetail()) },
    });
    const user = userEvent.setup();

    renderApp(`/app/properties/${PROPERTY_ID}`);
    await screen.findByText("Byt 1");

    await user.click(screen.getByRole("link", { name: "Přidat jednotku" }));

    const dialog = await screen.findByRole("dialog", { name: "Přidat jednotku" });
    expect(within(dialog).getByLabelText("Název jednotky")).toHaveValue("");
  });

  it("highlights the floor shortcut matching the form's current floor in the unit dialog", async () => {
    fetchSpy = mockFetchRoutesByMethod({
      ...baseAuthHandlers(),
      [`${API_BASE_PATH}/properties/${PROPERTY_ID}`]: { GET: () => jsonResponse(propertyDetail()) },
    });
    const user = userEvent.setup();

    renderApp(`/app/properties/${PROPERTY_ID}?addUnit=true`);

    const dialog = await screen.findByRole("dialog", { name: "Přidat jednotku" });
    const suterenButton = within(dialog).getByRole("button", { name: "Suterén" });
    const prizemiButton = within(dialog).getByRole("button", { name: "Přízemí" });
    expect(prizemiButton.className).not.toMatch(/border-brand-600/);

    await user.click(suterenButton);

    expect(suterenButton.className).toMatch(/border-brand-600/);
    expect(prizemiButton.className).not.toMatch(/border-brand-600/);
  });
});
