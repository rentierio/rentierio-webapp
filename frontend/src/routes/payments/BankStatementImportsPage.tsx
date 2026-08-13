import { useState } from "react";

import type {
  BankStatementFormat,
  BankStatementImport,
  CreateBankStatementImportInput,
  StagedPaymentCandidate,
} from "@/api/bankStatementImports";
import { ApiRequestError } from "@/api/http";
import { useBankStatementImports, useCreateBankStatementImport, useStagedPaymentCandidates } from "@/api/useBankStatementImports";
import { UploadBankStatementDialog } from "@/components/bankStatementImports/UploadBankStatementDialog";
import { Alert } from "@/components/ui/Alert";
import { Button } from "@/components/ui/Button";
import { EmptyState } from "@/components/ui/EmptyState";
import { PageHeading } from "@/components/ui/PageHeading";
import { formatIsoDate } from "@/lib/date";
import { formatMoney } from "@/lib/money";

const FORMAT_LABELS: Record<BankStatementFormat, string> = {
  abo: "ABO / GPC",
  fio_csv: "Fio banka (CSV)",
};

const IMPORTS_GRID_COLS = "grid-cols-[120px_1.4fr_140px_100px_100px_100px_100px_110px]";
const CANDIDATES_GRID_COLS = "grid-cols-[120px_140px_1fr_160px_1fr]";

function uploadErrorMessage(error: unknown): string {
  if (!(error instanceof ApiRequestError)) return "Výpis se nepodařilo naimportovat.";
  if (error.code === "validation_failed") {
    const contentError = error.fields?.find((field) => field.field === "content");
    if (contentError) return `Soubor se nepodařilo zpracovat — ${contentError.message}`;
    if (error.fields?.some((field) => field.field === "format")) {
      return "Zvolený formát nelze zpracovat.";
    }
    if (error.fields?.some((field) => field.field === "fileName")) {
      return "Zadejte název souboru.";
    }
    return "Zkontrolujte zadané údaje.";
  }
  return "Výpis se nepodařilo naimportovat.";
}

function formatCounterparty(candidate: StagedPaymentCandidate): string {
  if (!candidate.counterpartyAccount) return "—";
  return candidate.counterpartyBankCode
    ? `${candidate.counterpartyAccount}/${candidate.counterpartyBankCode}`
    : candidate.counterpartyAccount;
}

function formatSymbols(candidate: StagedPaymentCandidate): string {
  const symbols = [candidate.variableSymbol, candidate.constantSymbol, candidate.specificSymbol].filter(
    (symbol): symbol is string => symbol !== null,
  );
  return symbols.length > 0 ? symbols.join(" / ") : "—";
}

export function BankStatementImportsPage() {
  const imports = useBankStatementImports();
  const createImport = useCreateBankStatementImport();
  const [dialogOpen, setDialogOpen] = useState(false);
  const [uploadError, setUploadError] = useState<string | null>(null);
  // Holds the selected import's own display fields directly (set from
  // whichever source triggered the selection — a "Zobrazit" click's own
  // row, or a just-created import's own mutation response) rather than
  // looking it up from `imports.data` by id. Looking it up would leave
  // this section absent for a moment right after a successful upload,
  // since the imports-list query still has to be invalidated and
  // refetched before it contains the brand-new row.
  const [selectedImport, setSelectedImport] = useState<BankStatementImport | null>(null);
  const candidates = useStagedPaymentCandidates(selectedImport?.id ?? null);

  const submitUpload = (input: CreateBankStatementImportInput) => {
    setUploadError(null);
    createImport.mutate(input, {
      onSuccess: (created) => {
        setDialogOpen(false);
        setSelectedImport(created);
      },
      onError: (error) => {
        setUploadError(uploadErrorMessage(error));
      },
    });
  };

  return (
    <div className="flex flex-col gap-6">
      <div className="flex items-start justify-between gap-4">
        <PageHeading
          title="Bankovní výpisy"
          description="Nahrajte bankovní výpis (formát ABO/GPC nebo CSV export Fio banky) a příchozí platby se uloží jako návrhy k pozdějšímu napárování na smlouvy."
        />
        <Button
          onClick={() => {
            setUploadError(null);
            setDialogOpen(true);
          }}
        >
          Nahrát výpis
        </Button>
      </div>

      {imports.isPending ? (
        <p className="text-sm text-slate-500">Načítáme importy…</p>
      ) : imports.isError ? (
        <Alert tone="warning" title="Importy se nepodařilo načíst.">
          <button className="font-medium underline" onClick={() => void imports.refetch()}>
            Zkusit znovu
          </button>
        </Alert>
      ) : imports.data.imports.length === 0 ? (
        <EmptyState
          title="Zatím žádné importy"
          description="Zatím bez dat. Nahrajte první bankovní výpis a naimportované platby se zobrazí zde."
        />
      ) : (
        <div className="overflow-hidden rounded-lg border border-slate-200 bg-white shadow-sm">
          <div className="overflow-x-auto">
            <div role="table" aria-label="Bankovní výpisy" className="min-w-[980px]">
              <div
                role="row"
                className={`grid ${IMPORTS_GRID_COLS} gap-4 border-b border-slate-200 bg-slate-50 px-5 py-2 text-xs font-medium uppercase tracking-[0.04em] text-slate-500`}
              >
                <span role="columnheader">Nahráno</span>
                <span role="columnheader">Soubor</span>
                <span role="columnheader">Formát</span>
                <span role="columnheader" className="text-right">
                  Zpracováno
                </span>
                <span role="columnheader" className="text-right">
                  Uloženo
                </span>
                <span role="columnheader" className="text-right">
                  Duplicity
                </span>
                <span role="columnheader" className="text-right">
                  Přeskočeno
                </span>
                <span role="columnheader" aria-hidden="true" />
              </div>
              {imports.data.imports.map((item) => (
                <div
                  key={item.id}
                  role="row"
                  className={`grid ${IMPORTS_GRID_COLS} items-center gap-4 border-b border-slate-100 px-5 py-3 text-sm last:border-b-0 ${
                    selectedImport?.id === item.id ? "bg-brand-50" : ""
                  }`}
                >
                  <span role="cell" className="whitespace-nowrap text-slate-700">
                    {formatIsoDate(item.createdAt.slice(0, 10))}
                  </span>
                  <span role="cell" className="truncate text-slate-900">
                    {item.fileName}
                  </span>
                  <span role="cell" className="text-slate-700">
                    {FORMAT_LABELS[item.format]}
                  </span>
                  <span role="cell" className="text-right text-slate-700">
                    {item.parsedLineCount}
                  </span>
                  <span role="cell" className="text-right text-slate-900">
                    {item.stagedCount}
                  </span>
                  <span role="cell" className="text-right text-slate-500">
                    {item.duplicateCount}
                  </span>
                  <span role="cell" className="text-right text-slate-500">
                    {item.skippedCount}
                  </span>
                  <span role="cell" className="flex justify-end">
                    <Button variant="secondary" onClick={() => setSelectedImport(item)}>
                      Zobrazit
                    </Button>
                  </span>
                </div>
              ))}
            </div>
          </div>
        </div>
      )}

      {selectedImport ? (
        <div className="flex flex-col gap-3">
          <h2 className="text-base font-semibold text-slate-900">
            Návrhy plateb ze souboru „{selectedImport.fileName}“
          </h2>
          {candidates.isPending ? (
            <p className="text-sm text-slate-500">Načítáme návrhy plateb…</p>
          ) : candidates.isError ? (
            <Alert tone="warning" title="Návrhy plateb se nepodařilo načíst.">
              <button className="font-medium underline" onClick={() => void candidates.refetch()}>
                Zkusit znovu
              </button>
            </Alert>
          ) : candidates.data.candidates.length === 0 ? (
            <EmptyState
              title="Žádné návrhy plateb"
              description={
                selectedImport.duplicateCount > 0
                  ? "Všechny příchozí platby z tohoto souboru už byly naimportovány dříve — zobrazují se u toho staršího importu."
                  : "Tento import neobsahoval žádnou příchozí platbu k naimportování."
              }
            />
          ) : (
            <div className="overflow-hidden rounded-lg border border-slate-200 bg-white shadow-sm">
              <div className="overflow-x-auto">
                <div role="table" aria-label="Návrhy plateb" className="min-w-[900px]">
                  <div
                    role="row"
                    className={`grid ${CANDIDATES_GRID_COLS} gap-4 border-b border-slate-200 bg-slate-50 px-5 py-2 text-xs font-medium uppercase tracking-[0.04em] text-slate-500`}
                  >
                    <span role="columnheader">Datum přijetí</span>
                    <span role="columnheader" className="text-right">
                      Částka
                    </span>
                    <span role="columnheader">Protiúčet</span>
                    <span role="columnheader">VS / KS / SS</span>
                    <span role="columnheader">Popis</span>
                  </div>
                  {candidates.data.candidates.map((candidate) => (
                    <div
                      key={candidate.id}
                      role="row"
                      className={`grid ${CANDIDATES_GRID_COLS} items-center gap-4 border-b border-slate-100 px-5 py-3 text-sm last:border-b-0`}
                    >
                      <span role="cell" className="whitespace-nowrap text-slate-700">
                        {formatIsoDate(candidate.receivedOn)}
                      </span>
                      <span role="cell" className="whitespace-nowrap text-right text-slate-900">
                        {formatMoney(candidate.amountMinor, candidate.currencyCode)}
                      </span>
                      <span role="cell" className="text-slate-700">
                        {formatCounterparty(candidate)}
                      </span>
                      <span role="cell" className="text-slate-700">
                        {formatSymbols(candidate)}
                      </span>
                      <span role="cell" className="truncate text-slate-700">
                        {candidate.description ?? "—"}
                      </span>
                    </div>
                  ))}
                </div>
              </div>
            </div>
          )}
        </div>
      ) : null}

      <UploadBankStatementDialog
        open={dialogOpen}
        isPending={createImport.isPending}
        errorMessage={uploadError}
        onClose={() => setDialogOpen(false)}
        onSubmit={submitUpload}
      />
    </div>
  );
}
