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

const PROPERTY_ID = "77777777-7777-4777-8777-777777777777";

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
    archivedUnitCount: 0,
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

describe("PropertyEditPage", () => {
  let fetchSpy: ReturnType<typeof mockFetchRoutesByMethod> | undefined;

  afterEach(() => {
    fetchSpy?.mockRestore();
  });

  it("pre-fills the form with the property's current values and saves changes", async () => {
    fetchSpy = mockFetchRoutesByMethod({
      ...baseAuthHandlers(),
      [`${API_BASE_PATH}/properties/${PROPERTY_ID}`]: {
        GET: () => jsonResponse(propertyDetail()),
        PATCH: () => jsonResponse(propertyDetail({ name: "Dům Křižíkova (přejmenováno)" })),
      },
    });
    const user = userEvent.setup();
    const { router } = renderApp(`/app/properties/${PROPERTY_ID}/edit`);

    const nameInput = await screen.findByLabelText("Interní název nemovitosti");
    expect(nameInput).toHaveValue("Dům Křižíkova");
    expect(screen.getByLabelText("Ulice")).toHaveValue("Křižíkova");

    await user.clear(nameInput);
    await user.type(nameInput, "Dům Křižíkova (přejmenováno)");
    await user.click(screen.getByRole("button", { name: "Uložit změny" }));

    await waitFor(() =>
      expect(router.state.location.pathname).toBe(`/app/properties/${PROPERTY_ID}`),
    );
  });

  it("shows a Czech error message when saving fails", async () => {
    fetchSpy = mockFetchRoutesByMethod({
      ...baseAuthHandlers(),
      [`${API_BASE_PATH}/properties/${PROPERTY_ID}`]: {
        GET: () => jsonResponse(propertyDetail()),
        PATCH: () =>
          jsonResponse(
            { error: { code: "service_unavailable", message: "down" } },
            503,
          ),
      },
    });
    const user = userEvent.setup();
    renderApp(`/app/properties/${PROPERTY_ID}/edit`);

    await screen.findByLabelText("Interní název nemovitosti");
    await user.click(screen.getByRole("button", { name: "Uložit změny" }));

    expect(await screen.findByText("Změny se nepodařilo uložit.")).toBeInTheDocument();
  });
});
