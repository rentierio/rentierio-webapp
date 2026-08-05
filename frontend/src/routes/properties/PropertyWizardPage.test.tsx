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

const CREATED_PROPERTY_ID = "44444444-4444-4444-8444-444444444444";

function createdPropertyResponse(overrides: Partial<Record<string, unknown>> = {}) {
  return jsonResponse({
    id: CREATED_PROPERTY_ID,
    name: "Testovací dům",
    street: "Ukázková",
    houseNumber: "12",
    addressLine2: null,
    city: "Praha",
    postalCode: "11000",
    countryCode: "CZ",
    note: null,
    status: "active",
    formattedAddress: "Ukázková 12, 11000 Praha",
    createdAt: "2026-01-01T00:00:00Z",
    updatedAt: "2026-01-01T00:00:00Z",
    units: [],
    archivedUnitCount: 0,
    ...overrides,
  });
}

async function fillBasicInfoStep(user: ReturnType<typeof userEvent.setup>, name = "Testovací dům") {
  await screen.findByRole("heading", { name: "Základní informace" });
  await user.type(screen.getByLabelText("Interní název nemovitosti"), name);
  await user.click(screen.getByRole("button", { name: "Pokračovat" }));
}

async function fillAddressStep(user: ReturnType<typeof userEvent.setup>) {
  await screen.findByRole("heading", { name: "Adresa" });
  await user.type(screen.getByLabelText("Ulice"), "Ukázková");
  await user.type(screen.getByLabelText("Číslo popisné"), "12");
  await user.type(screen.getByLabelText("Město"), "Praha");
  await user.type(screen.getByLabelText("PSČ"), "11000");
  await user.click(screen.getByRole("button", { name: "Pokračovat" }));
}

describe("PropertyWizardPage", () => {
  let fetchSpy: ReturnType<typeof mockFetchRoutesByMethod> | undefined;

  afterEach(() => {
    fetchSpy?.mockRestore();
  });

  it("blocks advancing past the first step until the name is filled in", async () => {
    fetchSpy = mockFetchRoutesByMethod({
      [`${API_BASE_PATH}/auth/refresh`]: { POST: authenticatedSessionHandlers()[`${API_BASE_PATH}/auth/refresh`] },
      [`${API_BASE_PATH}/auth/me`]: { GET: authenticatedSessionHandlers()[`${API_BASE_PATH}/auth/me`] },
    });
    const user = userEvent.setup();
    renderApp("/app/properties/new");

    await screen.findByRole("heading", { name: "Základní informace" });
    await user.click(screen.getByRole("button", { name: "Pokračovat" }));

    expect(await screen.findByText("Zadejte název nemovitosti.")).toBeInTheDocument();
    expect(screen.queryByRole("heading", { name: "Adresa" })).not.toBeInTheDocument();
  });

  it("moves through basic info, address, unit count, units, and review in order", async () => {
    fetchSpy = mockFetchRoutesByMethod({
      [`${API_BASE_PATH}/auth/refresh`]: { POST: authenticatedSessionHandlers()[`${API_BASE_PATH}/auth/refresh`] },
      [`${API_BASE_PATH}/auth/me`]: { GET: authenticatedSessionHandlers()[`${API_BASE_PATH}/auth/me`] },
    });
    const user = userEvent.setup();
    renderApp("/app/properties/new");

    await fillBasicInfoStep(user);
    await fillAddressStep(user);

    await screen.findByRole("heading", { name: "Počet jednotek" });
    await user.click(screen.getByLabelText("Jednotky doplním později"));
    await user.click(screen.getByRole("button", { name: "Pokračovat" }));

    await screen.findByRole("heading", { name: "Jednotky" });
    expect(screen.getByText("Zatím žádné jednotky")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Pokračovat" }));

    await screen.findByRole("heading", { name: "Kontrola a uložení" });
    expect(screen.getByText("Testovací dům")).toBeInTheDocument();
    expect(screen.getByText("Ukázková 12, 11000 Praha")).toBeInTheDocument();
  });

  it("preserves already-entered unit data when increasing the unit count", async () => {
    fetchSpy = mockFetchRoutesByMethod({
      [`${API_BASE_PATH}/auth/refresh`]: { POST: authenticatedSessionHandlers()[`${API_BASE_PATH}/auth/refresh`] },
      [`${API_BASE_PATH}/auth/me`]: { GET: authenticatedSessionHandlers()[`${API_BASE_PATH}/auth/me`] },
    });
    const user = userEvent.setup();
    renderApp("/app/properties/new");

    await fillBasicInfoStep(user);
    await fillAddressStep(user);

    await screen.findByRole("heading", { name: "Počet jednotek" });
    await user.click(screen.getByLabelText("Zadat počet jednotek"));
    await user.clear(screen.getByRole("spinbutton", { name: "Počet jednotek" }));
    await user.type(screen.getByRole("spinbutton", { name: "Počet jednotek" }), "2");
    await user.click(screen.getByRole("button", { name: "Pokračovat" }));

    await screen.findByRole("heading", { name: "Jednotky" });
    const firstNameInput = document.querySelector('input[name="units.0.name"]') as HTMLInputElement;
    await user.clear(firstNameInput);
    await user.type(firstNameInput, "Byt se zahrádkou");
    await user.click(screen.getByRole("button", { name: "Zpět" }));

    await screen.findByRole("heading", { name: "Počet jednotek" });
    await user.clear(screen.getByRole("spinbutton", { name: "Počet jednotek" }));
    await user.type(screen.getByRole("spinbutton", { name: "Počet jednotek" }), "3");
    await user.click(screen.getByRole("button", { name: "Pokračovat" }));

    await screen.findByRole("heading", { name: "Jednotky" });
    const preservedInput = document.querySelector('input[name="units.0.name"]') as HTMLInputElement;
    expect(preservedInput.value).toBe("Byt se zahrádkou");
    const newUnitInput = document.querySelector('input[name="units.2.name"]') as HTMLInputElement;
    expect(newUnitInput.value).toBe("Byt 3");
  });

  it("asks for confirmation before discarding a configured unit when decreasing the count", async () => {
    fetchSpy = mockFetchRoutesByMethod({
      [`${API_BASE_PATH}/auth/refresh`]: { POST: authenticatedSessionHandlers()[`${API_BASE_PATH}/auth/refresh`] },
      [`${API_BASE_PATH}/auth/me`]: { GET: authenticatedSessionHandlers()[`${API_BASE_PATH}/auth/me`] },
    });
    const user = userEvent.setup();
    renderApp("/app/properties/new");

    await fillBasicInfoStep(user);
    await fillAddressStep(user);

    await screen.findByRole("heading", { name: "Počet jednotek" });
    await user.click(screen.getByLabelText("Zadat počet jednotek"));
    await user.clear(screen.getByRole("spinbutton", { name: "Počet jednotek" }));
    await user.type(screen.getByRole("spinbutton", { name: "Počet jednotek" }), "2");
    await user.click(screen.getByRole("button", { name: "Pokračovat" }));

    await screen.findByRole("heading", { name: "Jednotky" });
    const secondNameInput = document.querySelector('input[name="units.1.name"]') as HTMLInputElement;
    await user.clear(secondNameInput);
    await user.type(secondNameInput, "Byt s výhledem");
    await user.click(screen.getByRole("button", { name: "Zpět" }));

    await screen.findByRole("heading", { name: "Počet jednotek" });
    await user.clear(screen.getByRole("spinbutton", { name: "Počet jednotek" }));
    await user.type(screen.getByRole("spinbutton", { name: "Počet jednotek" }), "1");
    await user.click(screen.getByRole("button", { name: "Pokračovat" }));

    const dialog = await screen.findByRole("dialog", { name: "Snížit počet jednotek?" });
    expect(within(dialog).getByText(/nakonfigurované jednotky/)).toBeInTheDocument();

    // Canceling keeps the wizard on the unit-count step with the data intact.
    await user.click(within(dialog).getByRole("button", { name: "Zrušit" }));
    await waitFor(() =>
      expect(screen.queryByRole("dialog", { name: "Snížit počet jednotek?" })).not.toBeInTheDocument(),
    );
    expect(screen.getByRole("heading", { name: "Počet jednotek" })).toBeInTheDocument();
  });

  it("prevents duplicate submission and navigates to the new property's detail page on success", async () => {
    let createCallCount = 0;
    fetchSpy = mockFetchRoutesByMethod({
      [`${API_BASE_PATH}/auth/refresh`]: { POST: authenticatedSessionHandlers()[`${API_BASE_PATH}/auth/refresh`] },
      [`${API_BASE_PATH}/auth/me`]: { GET: authenticatedSessionHandlers()[`${API_BASE_PATH}/auth/me`] },
      [`${API_BASE_PATH}/properties`]: {
        POST: () => {
          createCallCount += 1;
          return createdPropertyResponse();
        },
      },
      [`${API_BASE_PATH}/properties/${CREATED_PROPERTY_ID}`]: { GET: () => createdPropertyResponse() },
    });
    const user = userEvent.setup();
    const { router } = renderApp("/app/properties/new");

    await fillBasicInfoStep(user);
    await fillAddressStep(user);

    await screen.findByRole("heading", { name: "Počet jednotek" });
    await user.click(screen.getByLabelText("Jednotky doplním později"));
    await user.click(screen.getByRole("button", { name: "Pokračovat" }));

    await screen.findByRole("heading", { name: "Jednotky" });
    await user.click(screen.getByRole("button", { name: "Pokračovat" }));

    await screen.findByRole("heading", { name: "Kontrola a uložení" });
    const saveButton = screen.getByRole("button", { name: "Uložit nemovitost" });
    await user.click(saveButton);
    // A second click while the mutation is in flight (or just after) must
    // never trigger a second create request.
    await user.click(saveButton);

    await waitFor(() =>
      expect(router.state.location.pathname).toBe(`/app/properties/${CREATED_PROPERTY_ID}`),
    );
    expect(createCallCount).toBe(1);
  });

  it("maps a server-side validation error for a unit back to the units step", async () => {
    fetchSpy = mockFetchRoutesByMethod({
      [`${API_BASE_PATH}/auth/refresh`]: { POST: authenticatedSessionHandlers()[`${API_BASE_PATH}/auth/refresh`] },
      [`${API_BASE_PATH}/auth/me`]: { GET: authenticatedSessionHandlers()[`${API_BASE_PATH}/auth/me`] },
      [`${API_BASE_PATH}/properties`]: {
        POST: () =>
          jsonResponse(
            {
              error: {
                code: "validation_failed",
                message: "The request contains invalid fields.",
                details: {
                  fields: [
                    { field: "units[0].name", code: "required", message: "name is required." },
                  ],
                },
              },
            },
            400,
          ),
      },
    });
    const user = userEvent.setup();
    renderApp("/app/properties/new");

    await fillBasicInfoStep(user);
    await fillAddressStep(user);

    await screen.findByRole("heading", { name: "Počet jednotek" });
    await user.click(screen.getByLabelText("Zadat počet jednotek"));
    await user.clear(screen.getByRole("spinbutton", { name: "Počet jednotek" }));
    await user.type(screen.getByRole("spinbutton", { name: "Počet jednotek" }), "1");
    await user.click(screen.getByRole("button", { name: "Pokračovat" }));

    await screen.findByRole("heading", { name: "Jednotky" });
    await user.click(screen.getByRole("button", { name: "Pokračovat" }));

    await screen.findByRole("heading", { name: "Kontrola a uložení" });
    await user.click(screen.getByRole("button", { name: "Uložit nemovitost" }));

    // The wizard must jump back to the step that owns the invalid field,
    // show why, and the entered name/address values must still be there
    // (nothing was reset).
    await screen.findByRole("heading", { name: "Jednotky" });
    expect(screen.getByText("Uložení se nezdařilo")).toBeInTheDocument();
    expect((document.querySelector('input[name="units.0.name"]') as HTMLInputElement).value).toBe(
      "Byt 1",
    );

    await user.click(screen.getByRole("button", { name: "Zpět" }));
    await screen.findByRole("heading", { name: "Počet jednotek" });
    await user.click(screen.getByRole("button", { name: "Zpět" }));
    await screen.findByRole("heading", { name: "Adresa" });
    expect(screen.getByLabelText("Ulice")).toHaveValue("Ukázková");
  });

  it("keeps the unit-count step in sync after adding a unit directly on the units step", async () => {
    fetchSpy = mockFetchRoutesByMethod({
      [`${API_BASE_PATH}/auth/refresh`]: { POST: authenticatedSessionHandlers()[`${API_BASE_PATH}/auth/refresh`] },
      [`${API_BASE_PATH}/auth/me`]: { GET: authenticatedSessionHandlers()[`${API_BASE_PATH}/auth/me`] },
    });
    const user = userEvent.setup();
    renderApp("/app/properties/new");

    await fillBasicInfoStep(user);
    await fillAddressStep(user);

    await screen.findByRole("heading", { name: "Počet jednotek" });
    await user.click(screen.getByLabelText("Jednotky doplním později"));
    await user.click(screen.getByRole("button", { name: "Pokračovat" }));

    await screen.findByRole("heading", { name: "Jednotky" });
    await user.click(screen.getByRole("button", { name: "Přidat jednotku" }));
    await user.click(screen.getByRole("button", { name: "Zpět" }));

    // The count step must reflect the unit added on the units step, not
    // the "later" choice made before it — otherwise submitting this step
    // unchanged would silently drop that unit.
    await screen.findByRole("heading", { name: "Počet jednotek" });
    expect(screen.getByLabelText("Zadat počet jednotek")).toBeChecked();
    expect(screen.getByRole("spinbutton", { name: "Počet jednotek" })).toHaveValue(1);
  });

  it("never assigns a newly added unit a name that duplicates a remaining one", async () => {
    fetchSpy = mockFetchRoutesByMethod({
      [`${API_BASE_PATH}/auth/refresh`]: { POST: authenticatedSessionHandlers()[`${API_BASE_PATH}/auth/refresh`] },
      [`${API_BASE_PATH}/auth/me`]: { GET: authenticatedSessionHandlers()[`${API_BASE_PATH}/auth/me`] },
    });
    const user = userEvent.setup();
    renderApp("/app/properties/new");

    await fillBasicInfoStep(user);
    await fillAddressStep(user);

    await screen.findByRole("heading", { name: "Počet jednotek" });
    await user.click(screen.getByLabelText("Zadat počet jednotek"));
    await user.clear(screen.getByRole("spinbutton", { name: "Počet jednotek" }));
    await user.type(screen.getByRole("spinbutton", { name: "Počet jednotek" }), "3");
    await user.click(screen.getByRole("button", { name: "Pokračovat" }));

    // Starts as "Byt 1"/"Byt 2"/"Byt 3". Removing the first, then adding a
    // new one, must never reproduce "Byt 3" — plain index-based naming
    // would, since the array shrinks to length 2 before the append.
    await screen.findByRole("heading", { name: "Jednotky" });
    await user.click(screen.getByRole("button", { name: "Odebrat jednotku 1" }));
    await user.click(screen.getByRole("button", { name: "Přidat jednotku" }));

    const names = screen
      .getAllByLabelText("Název jednotky")
      .map((input) => (input as HTMLInputElement).value);
    expect(names).toEqual(["Byt 2", "Byt 3", "Byt 1"]);
    expect(new Set(names).size).toBe(names.length);
  });

  it("warns before leaving the wizard once data has been entered, and lets the user stay", async () => {
    fetchSpy = mockFetchRoutesByMethod({
      [`${API_BASE_PATH}/auth/refresh`]: { POST: authenticatedSessionHandlers()[`${API_BASE_PATH}/auth/refresh`] },
      [`${API_BASE_PATH}/auth/me`]: { GET: authenticatedSessionHandlers()[`${API_BASE_PATH}/auth/me`] },
    });
    const user = userEvent.setup();
    const { router } = renderApp("/app/properties/new");

    await fillBasicInfoStep(user);

    await screen.findByRole("heading", { name: "Adresa" });
    await user.click(screen.getByRole("button", { name: "Zpět" }));
    await screen.findByRole("heading", { name: "Základní informace" });
    await user.click(screen.getByRole("button", { name: "Zrušit" }));

    const dialog = await screen.findByRole("dialog", { name: "Opustit průvodce?" });
    await user.click(within(dialog).getByRole("button", { name: "Zrušit" }));

    await waitFor(() =>
      expect(screen.queryByRole("dialog", { name: "Opustit průvodce?" })).not.toBeInTheDocument(),
    );
    expect(router.state.location.pathname).toBe("/app/properties/new");

    await user.click(screen.getByRole("button", { name: "Zrušit" }));
    const dialogAgain = await screen.findByRole("dialog", { name: "Opustit průvodce?" });
    await user.click(within(dialogAgain).getByRole("button", { name: "Opustit bez uložení" }));

    await waitFor(() => expect(router.state.location.pathname).toBe("/app/properties"));
  });
});
