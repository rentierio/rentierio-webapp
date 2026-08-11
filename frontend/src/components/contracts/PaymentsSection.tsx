import { useState } from "react";

import type { Payment, PaymentMethod } from "@/api/payments";
import { ApiRequestError } from "@/api/http";
import { useCreatePayment, usePayments, useReversePayment } from "@/api/usePayments";
import { CreatePaymentDialog } from "@/components/contracts/CreatePaymentDialog";
import { Alert } from "@/components/ui/Alert";
import { Button } from "@/components/ui/Button";
import { Card } from "@/components/ui/Card";
import { Dialog } from "@/components/ui/Dialog";
import { EmptyState } from "@/components/ui/EmptyState";
import { TextareaInput } from "@/components/ui/TextareaInput";
import { formatIsoDate } from "@/lib/date";
import { formatMoney } from "@/lib/money";

const METHOD_LABELS: Record<PaymentMethod, string> = {
  bank_transfer: "Bankovní převod",
  cash: "Hotovost",
  card: "Platební karta",
  other: "Jiný způsob",
};

const PAYMENTS_GRID_COLS = "grid-cols-[120px_1fr_140px_1.4fr_140px]";

function actionError(error: unknown) {
  if (!(error instanceof ApiRequestError)) return "Platbu se nepodařilo uložit.";
  if (error.code === "payment_already_reversed")
    return "Tato platba už byla stornována. Historii jsme znovu načetli.";
  if (error.code === "payment_not_found") return "Platba už není dostupná. Historii jsme znovu načetli.";
  if (error.code === "invalid_payment_reversal") return "Stornovací záznam nelze znovu stornovat.";
  if (error.code === "contract_cancelled") return "Tato smlouva je zrušená a nemůže mít nové platby.";
  if (error.code === "validation_failed") return "Zkontrolujte částku, datum a měnu platby.";
  return "Platbu se nepodařilo uložit.";
}

export function PaymentsSection({
  contractId,
  currencyCode,
  canRecord,
}: {
  contractId: string;
  currencyCode: string;
  canRecord: boolean;
}) {
  const payments = usePayments(contractId);
  const create = useCreatePayment(contractId);
  const reverseMutation = useReversePayment(contractId);
  const [entryOpen, setEntryOpen] = useState(false);
  const [reversalTarget, setReversalTarget] = useState<Payment | null>(null);
  const [reversalReason, setReversalReason] = useState("");
  const [error, setError] = useState<string | null>(null);

  if (payments.isPending) {
    return <p className="text-sm text-slate-500">Načítáme platby…</p>;
  }
  if (payments.isError) {
    return (
      <Alert tone="warning" title="Platby se nepodařilo načíst.">
        <button className="font-medium underline" onClick={() => void payments.refetch()}>
          Zkusit znovu
        </button>
      </Alert>
    );
  }

  const rows = payments.data.payments;
  const reversedIds = new Set(rows.map((row) => row.reversesPaymentId).filter(Boolean));
  const netReceivedMinor = rows.reduce((sum, row) => sum + row.amountMinor, 0);

  return (
    <section className="flex flex-col gap-4" aria-labelledby="payments-heading">
      <div className="flex items-center justify-between gap-4">
        <div>
          <h2 id="payments-heading" className="text-lg font-semibold text-slate-900">
            Platby
          </h2>
          <p className="text-sm text-slate-500">
            Evidence skutečně přijatých plateb od nájemce. Přiřazení k předpisům je samostatný krok.
          </p>
        </div>
        {canRecord ? (
          <Button
            onClick={() => {
              setError(null);
              setEntryOpen(true);
            }}
          >
            Zapsat platbu
          </Button>
        ) : null}
      </div>
      <Card className="max-w-xs border-brand-300 bg-brand-50">
        <p className="text-xs font-medium uppercase tracking-wide text-slate-500">Celkem přijato</p>
        <p className="mt-1 text-lg font-semibold text-slate-900">{formatMoney(netReceivedMinor, currencyCode)}</p>
      </Card>
      {rows.length === 0 ? (
        <EmptyState title="Zatím bez plateb" description="Až zapíšete přijatou platbu, záznam se zobrazí zde." />
      ) : (
        <div className="overflow-hidden rounded-lg border border-slate-200 bg-white shadow-sm">
          <div className="overflow-x-auto">
            <div role="table" aria-label="Historie plateb" className="min-w-[760px]">
              <div
                role="row"
                className={`grid ${PAYMENTS_GRID_COLS} gap-4 border-b border-slate-200 bg-slate-50 px-5 py-2 text-xs font-medium uppercase tracking-[0.04em] text-slate-500`}
              >
                <span role="columnheader">Datum</span>
                <span role="columnheader">Platba</span>
                <span role="columnheader" className="text-right">
                  Částka
                </span>
                <span role="columnheader">Poznámka</span>
                <span role="columnheader" aria-hidden="true" />
              </div>
              {rows.map((row) => {
                const target = row.reversesPaymentId
                  ? rows.find((candidate) => candidate.id === row.reversesPaymentId)
                  : undefined;
                const isReversed = reversedIds.has(row.id);
                return (
                  <div
                    key={row.id}
                    role="row"
                    className={`grid ${PAYMENTS_GRID_COLS} gap-4 items-start border-b border-slate-100 px-5 py-3 text-sm last:border-b-0`}
                  >
                    <span role="cell" className="whitespace-nowrap text-slate-900">
                      {formatIsoDate(row.receivedOn)}
                    </span>
                    <span role="cell" className="font-medium text-slate-900">
                      {row.kind === "reversal" ? "Storno" : "Přijetí"}
                      {row.method ? (
                        <span className="block text-xs font-normal text-slate-500">{METHOD_LABELS[row.method]}</span>
                      ) : null}
                      {row.reference ? (
                        <span className="block text-xs font-normal text-slate-500">VS/ref.: {row.reference}</span>
                      ) : null}
                      {isReversed ? (
                        <span className="ml-2 text-xs font-normal text-slate-500">(stornováno)</span>
                      ) : null}
                      {target ? (
                        <span className="block text-xs font-normal text-slate-500">
                          Storno platby z {formatIsoDate(target.receivedOn)}
                        </span>
                      ) : null}
                    </span>
                    <span role="cell" className="whitespace-nowrap text-right text-slate-900">
                      {row.amountMinor > 0 ? "+" : "−"}
                      {formatMoney(Math.abs(row.amountMinor), row.currencyCode)}
                    </span>
                    <span role="cell" className="text-slate-600">
                      {row.note ?? "—"}
                    </span>
                    <span role="cell" className="flex justify-end">
                      {canRecord && row.kind === "receipt" && !isReversed ? (
                        <Button
                          variant="secondary"
                          aria-label={`Stornovat platbu ze dne ${formatIsoDate(row.receivedOn)}`}
                          onClick={() => {
                            setError(null);
                            setReversalReason("");
                            setReversalTarget(row);
                          }}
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
        <CreatePaymentDialog
          open
          currencyCode={currencyCode}
          onClose={() => setEntryOpen(false)}
          isPending={create.isPending}
          errorMessage={error}
          onSubmit={(input) => {
            setError(null);
            create.mutate(input, {
              onSuccess: () => setEntryOpen(false),
              onError: (mutationError) => setError(actionError(mutationError)),
            });
          }}
        />
      ) : null}
      <Dialog
        open={reversalTarget !== null}
        onClose={() => {
          if (!reverseMutation.isPending) setReversalTarget(null);
        }}
        title="Stornovat platbu?"
      >
        <form
          onSubmit={(event) => {
            event.preventDefault();
            if (reversalTarget && reversalReason.trim() && !reverseMutation.isPending) {
              setError(null);
              reverseMutation.mutate(
                { paymentId: reversalTarget.id, reason: reversalReason.trim() },
                {
                  onSuccess: () => setReversalTarget(null),
                  onError: (mutationError) => {
                    setError(actionError(mutationError));
                    if (
                      ["payment_already_reversed", "payment_not_found", "invalid_payment_reversal"].includes(
                        mutationError.code,
                      )
                    ) {
                      void payments.refetch();
                    }
                  },
                },
              );
            }
          }}
        >
          <p>Storno původní záznam nesmaže. Přidá novou platbu s přesně opačnou částkou, aby historie zůstala dohledatelná.</p>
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
            <Button
              type="button"
              variant="secondary"
              disabled={reverseMutation.isPending}
              onClick={() => setReversalTarget(null)}
            >
              Zrušit
            </Button>
            <Button type="submit" disabled={!reversalReason.trim() || reverseMutation.isPending}>
              {reverseMutation.isPending ? "Ukládáme…" : "Potvrdit storno"}
            </Button>
          </div>
        </form>
      </Dialog>
    </section>
  );
}
