import { afterEach, describe, expect, it } from "vitest";
import { fireEvent, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

import { API_BASE_PATH } from "@/api/config";
import { authenticatedSessionHandlers, jsonResponse, mockFetchRoutesByMethod } from "@/test/authMocks";
import { renderApp } from "@/test/renderApp";

function baseAuthHandlers() {
  const auth = authenticatedSessionHandlers();
  return {
    [`${API_BASE_PATH}/auth/refresh`]: { POST: auth[`${API_BASE_PATH}/auth/refresh`] },
    [`${API_BASE_PATH}/auth/me`]: { GET: auth[`${API_BASE_PATH}/auth/me`] },
  };
}

function importsUrl() {
  return `${API_BASE_PATH}/bank-statement-imports` as const;
}

function candidatesUrl(importId: string) {
  return `${API_BASE_PATH}/bank-statement-imports/${importId}/candidates` as const;
}

function importFixture(overrides: Record<string, unknown> = {}) {
  return {
    id: "import-1",
    format: "fio_csv",
    fileName: "vypis.csv",
    parsedLineCount: 2,
    stagedCount: 1,
    duplicateCount: 1,
    skippedCount: 0,
    createdAt: "2026-08-01T10:00:00Z",
    ...overrides,
  };
}

function candidateFixture(overrides: Record<string, unknown> = {}) {
  return {
    id: "candidate-1",
    importId: "import-1",
    amountMinor: 1_450_000,
    currencyCode: "CZK",
    receivedOn: "2026-08-01",
    counterpartyAccount: "9876543210",
    counterpartyBankCode: "0800",
    variableSymbol: "2026001",
    constantSymbol: null,
    specificSymbol: null,
    description: "Najem byt 5",
    sourceIdentifier: "fio:1",
    createdAt: "2026-08-01T10:00:00Z",
    ...overrides,
  };
}

describe("BankStatementImportsPage", () => {
  let fetchSpy: ReturnType<typeof mockFetchRoutesByMethod> | undefined;

  afterEach(() => {
    fetchSpy?.mockRestore();
  });

  it("shows the empty state when there are no imports", async () => {
    fetchSpy = mockFetchRoutesByMethod({
      ...baseAuthHandlers(),
      [importsUrl()]: { GET: () => jsonResponse({ imports: [] }) },
    });

    renderApp("/app/bankovni-vypisy");
    await screen.findByRole("heading", { name: "Bankovní výpisy" });
    expect(await screen.findByText("Zatím žádné importy")).toBeInTheDocument();
  });

  it("lists an existing import with its counts", async () => {
    fetchSpy = mockFetchRoutesByMethod({
      ...baseAuthHandlers(),
      [importsUrl()]: { GET: () => jsonResponse({ imports: [importFixture()] }) },
    });

    renderApp("/app/bankovni-vypisy");
    await screen.findByRole("heading", { name: "Bankovní výpisy" });
    const table = await screen.findByRole("table", { name: "Bankovní výpisy" });
    expect(within(table).getByText("vypis.csv")).toBeInTheDocument();
    expect(within(table).getByText("Fio banka (CSV)")).toBeInTheDocument();
  });

  it("shows an import's staged candidates after clicking Zobrazit", async () => {
    fetchSpy = mockFetchRoutesByMethod({
      ...baseAuthHandlers(),
      [importsUrl()]: { GET: () => jsonResponse({ imports: [importFixture()] }) },
      [candidatesUrl("import-1")]: {
        GET: () => jsonResponse({ candidates: [candidateFixture()] }),
      },
    });

    const user = userEvent.setup();
    renderApp("/app/bankovni-vypisy");
    await screen.findByRole("heading", { name: "Bankovní výpisy" });
    await user.click(await screen.findByRole("button", { name: "Zobrazit" }));

    expect(await screen.findByText("Návrhy plateb ze souboru „vypis.csv“")).toBeInTheDocument();
    expect(screen.getByText("14 500,00 Kč")).toBeInTheDocument();
    expect(screen.getByText("9876543210/0800")).toBeInTheDocument();
    expect(screen.getByText("Najem byt 5")).toBeInTheDocument();
  });

  it("explains that a re-uploaded file's payments were already imported when there are no new candidates", async () => {
    fetchSpy = mockFetchRoutesByMethod({
      ...baseAuthHandlers(),
      [importsUrl()]: {
        GET: () =>
          jsonResponse({
            imports: [importFixture({ stagedCount: 0, duplicateCount: 2 })],
          }),
      },
      [candidatesUrl("import-1")]: {
        GET: () => jsonResponse({ candidates: [] }),
      },
    });

    const user = userEvent.setup();
    renderApp("/app/bankovni-vypisy");
    await screen.findByRole("heading", { name: "Bankovní výpisy" });
    await user.click(await screen.findByRole("button", { name: "Zobrazit" }));

    expect(await screen.findByText(/už byly naimportovány dříve/u)).toBeInTheDocument();
  });

  it("uploads a file and shows the created import's candidates", async () => {
    const imports: Record<string, unknown>[] = [];
    let capturedBody: Record<string, unknown> | undefined;
    fetchSpy = mockFetchRoutesByMethod({
      ...baseAuthHandlers(),
      [importsUrl()]: {
        GET: () => jsonResponse({ imports }),
        POST: (init) => {
          capturedBody = JSON.parse(init?.body as string) as Record<string, unknown>;
          const created = importFixture({
            format: capturedBody.format,
            fileName: capturedBody.fileName,
            duplicateCount: 0,
          });
          imports.push(created);
          return jsonResponse(created, 201);
        },
      },
      [candidatesUrl("import-1")]: {
        GET: () => jsonResponse({ candidates: [candidateFixture()] }),
      },
    });

    const user = userEvent.setup();
    renderApp("/app/bankovni-vypisy");
    await screen.findByRole("heading", { name: "Bankovní výpisy" });
    await user.click(await screen.findByRole("button", { name: "Nahrát výpis" }));

    const dialog = await screen.findByRole("dialog", { name: "Nahrát bankovní výpis" });
    fireEvent.change(screen.getByLabelText("Formát výpisu"), { target: { value: "fio_csv" } });
    const csvContent = "ID pohybu;Datum;Objem\n1;01.08.2026;1450,00";
    const file = new File([csvContent], "vypis.csv", { type: "text/csv" });
    await user.upload(screen.getByLabelText("Soubor výpisu"), file);
    await user.click(screen.getByRole("button", { name: "Nahrát a naimportovat" }));

    await waitFor(() => expect(capturedBody).toBeDefined());
    expect(capturedBody?.format).toBe("fio_csv");
    expect(capturedBody?.fileName).toBe("vypis.csv");
    expect(capturedBody?.content).toBe(csvContent);
    await waitFor(() => expect(dialog).not.toHaveAttribute("open"));

    expect(await screen.findByText("Návrhy plateb ze souboru „vypis.csv“")).toBeInTheDocument();
  });

  it("shows a field-specific error message when the file fails to parse", async () => {
    fetchSpy = mockFetchRoutesByMethod({
      ...baseAuthHandlers(),
      [importsUrl()]: {
        GET: () => jsonResponse({ imports: [] }),
        POST: () =>
          jsonResponse(
            {
              error: {
                code: "validation_failed",
                message: "The request contains invalid fields.",
                details: {
                  fields: [
                    { field: "content", code: "invalid_line", message: "Line 2: amount is not numeric" },
                  ],
                },
              },
            },
            400,
          ),
      },
    });

    const user = userEvent.setup();
    renderApp("/app/bankovni-vypisy");
    await screen.findByRole("heading", { name: "Bankovní výpisy" });
    await user.click(await screen.findByRole("button", { name: "Nahrát výpis" }));
    await screen.findByRole("dialog", { name: "Nahrát bankovní výpis" });
    const file = new File(["irrelevant"], "vypis.gpc", { type: "text/plain" });
    await user.upload(screen.getByLabelText("Soubor výpisu"), file);
    await user.click(screen.getByRole("button", { name: "Nahrát a naimportovat" }));

    expect(await screen.findByText(/Line 2: amount is not numeric/u)).toBeInTheDocument();
  });
});
