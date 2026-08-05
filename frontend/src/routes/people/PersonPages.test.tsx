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

const PERSON_ID = "77777777-7777-4777-8777-777777777777";

function personSummary(overrides: Record<string, unknown> = {}) {
  return {
    id: PERSON_ID,
    firstName: "Jana",
    lastName: "Nováková",
    email: "jana.novakova@example.test",
    phone: "+420700000000",
    status: "active",
    currentPropertyName: null,
    currentUnitName: null,
    additionalCurrentUnitsCount: 0,
    ...overrides,
  };
}

function personDetail(overrides: Record<string, unknown> = {}) {
  return {
    id: PERSON_ID,
    firstName: "Jana",
    lastName: "Nováková",
    email: "jana.novakova@example.test",
    phone: "+420700000000",
    dateOfBirth: null,
    address: null,
    note: null,
    status: "active",
    createdAt: "2026-01-01T00:00:00Z",
    updatedAt: "2026-01-01T00:00:00Z",
    contracts: [],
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

describe("PeopleListPage", () => {
  let fetchSpy: ReturnType<typeof mockFetchRoutesByMethod> | undefined;

  afterEach(() => {
    fetchSpy?.mockRestore();
  });

  it("renders active people by default and shows their current unit", async () => {
    fetchSpy = mockFetchRoutesByMethod({
      ...baseAuthHandlers(),
      [`${API_BASE_PATH}/people?status=active`]: {
        GET: () =>
          jsonResponse({
            people: [personSummary({ currentPropertyName: "Dům Křižíkova", currentUnitName: "Byt 1" })],
          }),
      },
    });

    renderApp("/app/people");

    expect(await screen.findByText("Jana Nováková")).toBeInTheDocument();
    expect(screen.getByText("Dům Křižíkova · Byt 1")).toBeInTheDocument();
  });

  it("hints at additional concurrent units beyond the one shown", async () => {
    fetchSpy = mockFetchRoutesByMethod({
      ...baseAuthHandlers(),
      [`${API_BASE_PATH}/people?status=active`]: {
        GET: () =>
          jsonResponse({
            people: [
              personSummary({
                currentPropertyName: "Dům Křižíkova",
                currentUnitName: "Byt 1",
                additionalCurrentUnitsCount: 1,
              }),
            ],
          }),
      },
    });

    renderApp("/app/people");

    expect(await screen.findByText("Jana Nováková")).toBeInTheDocument();
    expect(screen.getByText("Dům Křižíkova · Byt 1 (+1 další jednotku)")).toBeInTheDocument();
  });

  it("shows an empty state when there are no people yet", async () => {
    fetchSpy = mockFetchRoutesByMethod({
      ...baseAuthHandlers(),
      [`${API_BASE_PATH}/people?status=active`]: { GET: () => jsonResponse({ people: [] }) },
    });

    renderApp("/app/people");

    expect(await screen.findByText("Zatím žádné osoby")).toBeInTheDocument();
  });

  it("refetches with the archived filter when the visibility select changes", async () => {
    fetchSpy = mockFetchRoutesByMethod({
      ...baseAuthHandlers(),
      [`${API_BASE_PATH}/people?status=active`]: { GET: () => jsonResponse({ people: [] }) },
      [`${API_BASE_PATH}/people?status=archived`]: {
        GET: () => jsonResponse({ people: [personSummary({ status: "archived" })] }),
      },
    });
    const user = userEvent.setup();

    renderApp("/app/people");
    await screen.findByText("Zatím žádné osoby");

    await user.selectOptions(screen.getByLabelText("Zobrazit"), "Archivované");

    expect(await screen.findByText("Jana Nováková")).toBeInTheDocument();
    expect(screen.getByText("Archivováno")).toBeInTheDocument();
  });
});

describe("AddPersonPage", () => {
  let fetchSpy: ReturnType<typeof mockFetchRoutesByMethod> | undefined;

  afterEach(() => {
    fetchSpy?.mockRestore();
  });

  it("creates a person and navigates to their detail page", async () => {
    fetchSpy = mockFetchRoutesByMethod({
      ...baseAuthHandlers(),
      [`${API_BASE_PATH}/people`]: {
        POST: () => jsonResponse(personDetail(), 201),
      },
    });
    const user = userEvent.setup();
    const { router } = renderApp("/app/people/new");

    await screen.findByRole("heading", { name: "Přidat osobu" });
    await user.type(screen.getByLabelText("Jméno"), "Jana");
    await user.type(screen.getByLabelText("Příjmení"), "Nováková");
    await user.click(screen.getByRole("button", { name: "Přidat osobu" }));

    await waitFor(() => expect(router.state.location.pathname).toBe(`/app/people/${PERSON_ID}`));
  });

  it("requires a first and last name before submitting", async () => {
    fetchSpy = mockFetchRoutesByMethod({ ...baseAuthHandlers() });
    const user = userEvent.setup();

    renderApp("/app/people/new");

    await screen.findByRole("heading", { name: "Přidat osobu" });
    await user.click(screen.getByRole("button", { name: "Přidat osobu" }));

    expect(await screen.findByText("Zadejte jméno.")).toBeInTheDocument();
    expect(screen.getByText("Zadejte příjmení.")).toBeInTheDocument();
  });
});

describe("PersonDetailPage", () => {
  let fetchSpy: ReturnType<typeof mockFetchRoutesByMethod> | undefined;

  afterEach(() => {
    fetchSpy?.mockRestore();
  });

  it("renders contact info and an empty contract history", async () => {
    fetchSpy = mockFetchRoutesByMethod({
      ...baseAuthHandlers(),
      [`${API_BASE_PATH}/people/${PERSON_ID}`]: { GET: () => jsonResponse(personDetail()) },
    });

    renderApp(`/app/people/${PERSON_ID}`);

    expect(await screen.findByRole("heading", { name: "Jana Nováková" })).toBeInTheDocument();
    expect(screen.getByText("jana.novakova@example.test")).toBeInTheDocument();
    expect(screen.getByText("Zatím žádné smlouvy")).toBeInTheDocument();
  });

  it("shows a not-found message for a person outside this workspace", async () => {
    fetchSpy = mockFetchRoutesByMethod({
      ...baseAuthHandlers(),
      [`${API_BASE_PATH}/people/${PERSON_ID}`]: {
        GET: () => jsonResponse({ error: { code: "person_not_found", message: "not found" } }, 404),
      },
    });

    renderApp(`/app/people/${PERSON_ID}`);

    expect(await screen.findByText("Tato osoba nebyla nalezena.")).toBeInTheDocument();
  });

  it("archives a person after confirmation", async () => {
    let archiveCalls = 0;
    fetchSpy = mockFetchRoutesByMethod({
      ...baseAuthHandlers(),
      [`${API_BASE_PATH}/people/${PERSON_ID}`]: { GET: () => jsonResponse(personDetail()) },
      [`${API_BASE_PATH}/people/${PERSON_ID}/archive`]: {
        POST: () => {
          archiveCalls += 1;
          return jsonResponse(personDetail({ status: "archived" }));
        },
      },
    });
    const user = userEvent.setup();

    renderApp(`/app/people/${PERSON_ID}`);
    await screen.findByRole("heading", { name: "Jana Nováková" });

    await user.click(screen.getByRole("button", { name: "Archivovat osobu Jana Nováková" }));
    const dialog = await screen.findByRole("dialog", { name: "Archivovat osobu?" });
    await user.click(within(dialog).getByRole("button", { name: "Archivovat" }));

    await waitFor(() => expect(archiveCalls).toBe(1));
  });

  it("shows a specific message when archiving a person with a current or future contract", async () => {
    fetchSpy = mockFetchRoutesByMethod({
      ...baseAuthHandlers(),
      [`${API_BASE_PATH}/people/${PERSON_ID}`]: { GET: () => jsonResponse(personDetail()) },
      [`${API_BASE_PATH}/people/${PERSON_ID}/archive`]: {
        POST: () =>
          jsonResponse(
            {
              error: {
                code: "person_has_current_or_future_contract",
                message: "conflict",
              },
            },
            409,
          ),
      },
    });
    const user = userEvent.setup();

    renderApp(`/app/people/${PERSON_ID}`);
    await screen.findByRole("heading", { name: "Jana Nováková" });

    await user.click(screen.getByRole("button", { name: "Archivovat osobu Jana Nováková" }));
    const dialog = await screen.findByRole("dialog", { name: "Archivovat osobu?" });
    await user.click(within(dialog).getByRole("button", { name: "Archivovat" }));

    expect(
      await within(dialog).findByText(
        "Osobu nelze archivovat, dokud má aktuální nebo budoucí nájemní smlouvu.",
      ),
    ).toBeInTheDocument();
  });
});

describe("EditPersonPage", () => {
  let fetchSpy: ReturnType<typeof mockFetchRoutesByMethod> | undefined;

  afterEach(() => {
    fetchSpy?.mockRestore();
  });

  it("pre-fills the person's current values and saves changes", async () => {
    fetchSpy = mockFetchRoutesByMethod({
      ...baseAuthHandlers(),
      [`${API_BASE_PATH}/people/${PERSON_ID}`]: {
        GET: () => jsonResponse(personDetail()),
        PATCH: () => jsonResponse(personDetail({ lastName: "Svobodová" })),
      },
    });
    const user = userEvent.setup();
    const { router } = renderApp(`/app/people/${PERSON_ID}/edit`);

    const lastNameInput = await screen.findByLabelText("Příjmení");
    expect(lastNameInput).toHaveValue("Nováková");

    await user.clear(lastNameInput);
    await user.type(lastNameInput, "Svobodová");
    await user.click(screen.getByRole("button", { name: "Uložit změny" }));

    await waitFor(() =>
      expect(router.state.location.pathname).toBe(`/app/people/${PERSON_ID}`),
    );
  });

  it("blocks editing an archived person", async () => {
    fetchSpy = mockFetchRoutesByMethod({
      ...baseAuthHandlers(),
      [`${API_BASE_PATH}/people/${PERSON_ID}`]: {
        GET: () => jsonResponse(personDetail({ status: "archived" })),
      },
    });

    renderApp(`/app/people/${PERSON_ID}/edit`);

    expect(await screen.findByText("Archivovanou osobu nelze upravovat.")).toBeInTheDocument();
  });
});
