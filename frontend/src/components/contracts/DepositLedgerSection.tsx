import { useState } from "react";

import type {
  DepositClosingInput,
  DepositTransaction,
  DepositTransactionInput,
  DepositTransactionKind,
} from "@/api/deposits";
import { ApiRequestError } from "@/api/http";
import { useCloseDeposit, useCreateDepositTransaction, useDepositLedger } from "@/api/useDepositLedger";
import { DepositClosingDialog } from "@/components/contracts/DepositClosingDialog";
import { DepositTransactionDialog } from "@/components/contracts/DepositTransactionDialog";
import { Alert } from "@/components/ui/Alert";
import { Button } from "@/components/ui/Button";
import { Card } from "@/components/ui/Card";
import { Dialog } from "@/components/ui/Dialog";
import { EmptyState } from "@/components/ui/EmptyState";
import { TextareaInput } from "@/components/ui/TextareaInput";
import { formatIsoDate, todayIsoDate } from "@/lib/date";
import { formatMoney } from "@/lib/money";

const LABELS: Record<DepositTransactionKind, string> = {
  receipt: "Přijetí",
  increase: "Navýšení",
  partial_return: "Částečné vrácení",
  final_return: "Konečné vrácení",
  deduction: "Srážka",
  reversal: "Storno",
  correction: "Oprava",
};

const LEDGER_GRID_COLS = "grid-cols-[120px_1.4fr_140px_1.3fr_140px]";

function total(rows: DepositTransaction[], kinds: DepositTransactionKind[]) {
  return rows.filter((row) => kinds.includes(row.kind)).reduce((sum, row) => sum + row.amountMinor, 0);
}

function actionError(error: unknown) {
  if (!(error instanceof ApiRequestError)) return "Pohyb kauce se nepodařilo uložit.";
  if (error.code === "deposit_transaction_already_reversed")
    return "Tento pohyb už byl stornován. Historii jsme znovu načetli.";
  if (error.code === "deposit_transaction_not_found")
    return "Původní pohyb už není dostupný. Historii jsme znovu načetli.";
  if (error.code === "deposit_return_exceeds_held") return "Nelze vrátit více, než je aktuálně drženo na kauci.";
  if (error.code === "deposit_closing_not_available")
    return "Kauci lze uzavřít až po skončení nájmu a pokud na ní zůstává kladný zůstatek.";
  if (error.code === "deposit_deductions_exceed_held") return "Srážky nemohou překročit aktuálně drženou kauci.";
  if (error.code === "deposit_would_become_negative") return "Tento pohyb by snížil drženou kauci pod nulu.";
  if (error.code === "deposit_closing_transaction_immutable")
    return "Pohyb z uzavření kauce nelze jednotlivě stornovat.";
  if (error.code === "deposit_closed")
    return "Kauce už je uzavřená. Opravu bude možné provést jen přes samostatný dodatek nebo náhradní uzavření.";
  if (error.code === "deposit_closing_date_before_transaction")
    return "Datum uzavření nemůže předcházet již zapsanému pohybu kauce.";
  if (error.code === "validation_failed") return "Zkontrolujte částku, datum a povinný důvod.";
  return "Pohyb kauce se nepodařilo uložit.";
}

export function DepositLedgerSection({
  contractId,
  canRecord,
  canClose,
  closingEarliestDate,
}: {
  contractId: string;
  canRecord: boolean;
  canClose: boolean;
  closingEarliestDate: string;
}) {
  const ledger = useDepositLedger(contractId);
  const create = useCreateDepositTransaction(contractId);
  const close = useCloseDeposit(contractId);
  const [entryOpen, setEntryOpen] = useState(false);
  const [closingOpen, setClosingOpen] = useState(false);
  const [reversalTarget, setReversalTarget] = useState<DepositTransaction | null>(null);
  const [reversalReason, setReversalReason] = useState("");
  const [error, setError] = useState<string | null>(null);

  const submit = (input: DepositTransactionInput, success: () => void) => {
    setError(null);
    create.mutate(input, {
      onSuccess: success,
      onError: (mutationError) => {
        setError(actionError(mutationError));
        if (
          [
            "deposit_transaction_already_reversed",
            "deposit_transaction_not_found",
            "deposit_closing_transaction_immutable",
            "deposit_closed",
          ].includes(mutationError.code)
        ) {
          void ledger.refetch();
        }
      },
    });
  };
  const submitClosing = (input: DepositClosingInput) => {
    setError(null);
    close.mutate(input, {
      onSuccess: () => setClosingOpen(false),
      onError: (mutationError) => {
        setError(actionError(mutationError));
        void ledger.refetch();
      },
    });
  };

  if (ledger.isPending) {
    return <p className="text-sm text-slate-500">Načítáme kauci…</p>;
  }
  if (ledger.isError) {
    return (
      <Alert tone="warning" title="Kauci se nepodařilo načíst.">
        <button className="font-medium underline" onClick={() => void ledger.refetch()}>
          Zkusit znovu
        </button>
      </Alert>
    );
  }

  const data = ledger.data;
  const isClosed = data.transactions.some((row) => Boolean(row.closingId));
  const reversedIds = new Set(data.transactions.map((row) => row.reversesTransactionId).filter(Boolean));
  const activeTransactions = data.transactions.filter((row) => row.kind !== "reversal" && !reversedIds.has(row.id));
  const received = total(activeTransactions, ["receipt", "increase"]);
  const returned = total(activeTransactions, ["partial_return", "final_return"]);
  const deducted = total(activeTransactions, ["deduction"]);
  const corrections = activeTransactions.filter((row) => row.kind === "correction");

  return (
    <section className="flex flex-col gap-4" aria-labelledby="deposit-heading">
      <div className="flex items-center justify-between gap-4">
        <div>
          <h2 id="deposit-heading" className="text-lg font-semibold text-slate-900">
            Kauce
          </h2>
          <p className="text-sm text-slate-500">Smluvní požadavek a skutečně evidované peníze jsou vedeny odděleně.</p>
          {isClosed ? (
            <p className="mt-1 text-sm text-slate-500">
              Kauce je uzavřená; případná oprava vyžaduje samostatný dodatek nebo náhradní uzavření.
            </p>
          ) : null}
        </div>
        <div className="flex flex-wrap justify-end gap-2">
          {canClose && canRecord && !isClosed && data.heldAmountMinor > 0 ? (
            <Button variant="secondary" onClick={() => { setError(null); setClosingOpen(true); }}>
              Uzavřít kauci
            </Button>
          ) : null}
          {canRecord && !isClosed ? (
            <Button onClick={() => { setError(null); setEntryOpen(true); }}>Zapsat pohyb</Button>
          ) : null}
        </div>
      </div>
      <div className="grid gap-3 sm:grid-cols-2 lg:grid-cols-5">
        {(
          [
            ["Požadováno", data.requiredAmountMinor],
            ["Přijato", received],
            ["Sraženo", deducted],
            ["Vráceno", returned],
            ["Aktuálně drženo", data.heldAmountMinor],
          ] as const
        ).map(([label, amount]) => (
          <Card key={label} className={label === "Aktuálně drženo" ? "border-brand-300 bg-brand-50" : ""}>
            <p className="text-xs font-medium uppercase tracking-wide text-slate-500">{label}</p>
            <p className="mt-1 text-lg font-semibold text-slate-900">{formatMoney(amount, data.currencyCode)}</p>
          </Card>
        ))}
      </div>
      {corrections.length > 0 ? (
        <p className="text-xs text-slate-500">
          Aktuálně držená částka zahrnuje také{" "}
          {corrections.length === 1 ? "jednu evidovanou opravu" : `${corrections.length} evidované opravy`}. Opravy
          jsou rozepsané v historii níže.
        </p>
      ) : null}
      {data.transactions.length === 0 ? (
        <EmptyState title="Zatím bez pohybů kauce" description="Až přijmete nebo vrátíte kauci, záznam se zobrazí zde." />
      ) : (
        // A plain div here, not `Card` — see RecurringChargesSection.tsx's
        // identical comment on the `.p-6`/`.p-0` cascade-order footgun.
        // Same role="table"/role="row" grid-div pattern (and colors,
        // padding, typography) as the Poplatky tab's own "Aktuální
        // poplatky" table, so the two tables look and feel the same.
        <div className="overflow-hidden rounded-lg border border-slate-200 bg-white shadow-sm">
          <div className="overflow-x-auto">
            <div role="table" aria-label="Historie pohybů kauce" className="min-w-[760px]">
              <div
                role="row"
                className={`grid ${LEDGER_GRID_COLS} gap-4 border-b border-slate-200 bg-slate-50 px-5 py-2 text-xs font-medium uppercase tracking-[0.04em] text-slate-500`}
              >
                <span role="columnheader">Datum</span>
                <span role="columnheader">Pohyb</span>
                <span role="columnheader" className="text-right">
                  Částka
                </span>
                <span role="columnheader">Důvod</span>
                <span role="columnheader" aria-hidden="true" />
              </div>
              {data.transactions.map((row) => {
                const target = row.reversesTransactionId
                  ? data.transactions.find((candidate) => candidate.id === row.reversesTransactionId)
                  : undefined;
                const isReversed = reversedIds.has(row.id);
                return (
                  <div
                    key={row.id}
                    role="row"
                    className={`grid ${LEDGER_GRID_COLS} gap-4 items-start border-b border-slate-100 px-5 py-3 text-sm last:border-b-0`}
                  >
                    <span role="cell" className="whitespace-nowrap text-slate-900">
                      {formatIsoDate(row.occurredOn)}
                    </span>
                    <span role="cell" className="font-medium text-slate-900">
                      {LABELS[row.kind]}
                      {isReversed ? <span className="ml-2 text-xs font-normal text-slate-500">(stornováno)</span> : null}
                      {row.closingId ? (
                        <span className="block text-xs font-normal text-slate-500">Součást uzavření kauce</span>
                      ) : null}
                      {target ? (
                        <span className="block text-xs font-normal text-slate-500">
                          Storno: {LABELS[target.kind]} z {formatIsoDate(target.occurredOn)}
                        </span>
                      ) : null}
                    </span>
                    <span role="cell" className="whitespace-nowrap text-right text-slate-900">
                      {row.balanceEffectMinor > 0 ? "+" : "−"}
                      {formatMoney(Math.abs(row.balanceEffectMinor), row.currencyCode)}
                    </span>
                    <span role="cell" className="text-slate-600">
                      {row.reason ?? "—"}
                    </span>
                    <span role="cell" className="flex justify-end">
                      {canRecord && !isClosed && row.kind !== "reversal" && !isReversed && !row.closingId ? (
                        <Button
                          variant="secondary"
                          aria-label={`Stornovat ${LABELS[row.kind].toLowerCase()} ze dne ${formatIsoDate(row.occurredOn)}`}
                          onClick={() => { setError(null); setReversalReason(""); setReversalTarget(row); }}
                        >
                          Stornovat
                        </Button>
                      ) : null}
                    </span>
                  </div>
                );
              })}
            </div>
          </div>
        </div>
      )}
      {entryOpen ? (
        <DepositTransactionDialog
          open
          onClose={() => setEntryOpen(false)}
          isPending={create.isPending}
          errorMessage={error}
          onSubmit={(input) => submit(input, () => setEntryOpen(false))}
        />
      ) : null}
      {closingOpen ? (
        <DepositClosingDialog
          open
          heldAmountMinor={data.heldAmountMinor}
          currencyCode={data.currencyCode}
          earliestOccurredOn={closingEarliestDate}
          isPending={close.isPending}
          errorMessage={error}
          onClose={() => setClosingOpen(false)}
          onSubmit={submitClosing}
        />
      ) : null}
      <Dialog
        open={reversalTarget !== null}
        onClose={() => { if (!create.isPending) setReversalTarget(null); }}
        title="Stornovat pohyb kauce?"
      >
        <form
          onSubmit={(event) => {
            event.preventDefault();
            if (reversalTarget && reversalReason.trim() && !create.isPending) {
              submit(
                {
                  kind: "reversal",
                  amountMinor: null,
                  occurredOn: todayIsoDate(),
                  reason: reversalReason.trim(),
                  reversesTransactionId: reversalTarget.id,
                },
                () => setReversalTarget(null),
              );
            }
          }}
        >
          <p>Storno původní záznam nesmaže. Přidá nový pohyb s přesně opačným dopadem, aby historie zůstala dohledatelná.</p>
          <div className="mt-4">
            <TextareaInput
              label="Důvod storna (povinný)"
              value={reversalReason}
              onChange={(event) => setReversalReason(event.target.value)}
            />
          </div>
          {error ? (
            <div className="mt-3">
              <Alert tone="warning">{error}</Alert>
            </div>
          ) : null}
          <div className="mt-6 flex justify-end gap-3">
            <Button type="button" variant="secondary" disabled={create.isPending} onClick={() => setReversalTarget(null)}>
              Zrušit
            </Button>
            <Button type="submit" disabled={!reversalReason.trim() || create.isPending}>
              {create.isPending ? "Ukládáme…" : "Potvrdit storno"}
            </Button>
          </div>
        </form>
      </Dialog>
    </section>
  );
}
