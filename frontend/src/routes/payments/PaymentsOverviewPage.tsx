import { useState } from "react";

import { Link } from "@tanstack/react-router";

import type { PaymentScheduleEntry, ScheduleStatus } from "@/api/paymentSchedule";
import { ApiRequestError } from "@/api/http";
import { useConfirmScheduledPayment, usePaymentSchedule } from "@/api/usePaymentSchedule";
import { ConfirmScheduledPaymentDialog } from "@/components/payments/ConfirmScheduledPaymentDialog";
import { Alert } from "@/components/ui/Alert";
import { Button } from "@/components/ui/Button";
import { EmptyState } from "@/components/ui/EmptyState";
import { PageHeading } from "@/components/ui/PageHeading";
import { StatusBadge, type StatusTone } from "@/components/ui/StatusBadge";
import { formatIsoDate, utcTodayIsoDate } from "@/lib/date";
import { formatMoney } from "@/lib/money";

const STATUS_LABELS: Record<ScheduleStatus, string> = {
  paid: "Zaplaceno",
  overdue: "Po splatnosti",
  upcoming: "Čeká se",
};

const STATUS_TONES: Record<ScheduleStatus, StatusTone> = {
  paid: "positive",
  overdue: "negative",
  upcoming: "neutral",
};

const SCHEDULE_GRID_COLS = "grid-cols-[1.4fr_1fr_110px_110px_140px_140px_260px]";

function actionError(error: unknown) {
  if (!(error instanceof ApiRequestError)) return "Platbu se nepodařilo potvrdit.";
  if (error.code === "payment_schedule_period_already_paid")
    return "Toto období už je potvrzené jako zaplacené. Přehled jsme znovu načetli.";
  if (error.code === "payment_schedule_period_not_found")
    return "Pro toto období není nic naplánováno. Přehled jsme znovu načetli.";
  if (error.code === "validation_failed") return "Zkontrolujte zadané datum přijetí.";
  return "Platbu se nepodařilo potvrdit.";
}

function entryKey(entry: PaymentScheduleEntry): string {
  return `${entry.contractId}:${entry.periodStart}`;
}

export function PaymentsOverviewPage() {
  const schedule = usePaymentSchedule();
  const confirm = useConfirmScheduledPayment();
  const [pendingKey, setPendingKey] = useState<string | null>(null);
  const [dialogEntry, setDialogEntry] = useState<PaymentScheduleEntry | null>(null);
  const [error, setError] = useState<string | null>(null);

  const submit = (entry: PaymentScheduleEntry, receivedOn: string, onDone: () => void) => {
    setError(null);
    setPendingKey(entryKey(entry));
    confirm.mutate(
      { contractId: entry.contractId, periodStart: entry.periodStart, receivedOn },
      {
        onSuccess: () => {
          setPendingKey(null);
          onDone();
        },
        onError: (mutationError) => {
          setPendingKey(null);
          setError(actionError(mutationError));
          if (
            ["payment_schedule_period_already_paid", "payment_schedule_period_not_found"].includes(
              mutationError.code,
            )
          ) {
            void schedule.refetch();
          }
        },
      },
    );
  };

  return (
    <div className="flex flex-col gap-6">
      <PageHeading
        title="Platby"
        description="Automaticky vygenerovaný přehled toho, co má být tento a příští měsíc zaplaceno za každou aktuální smlouvu."
      />

      {error ? <Alert tone="warning">{error}</Alert> : null}

      {schedule.isPending ? (
        <p className="text-sm text-slate-500">Načítáme platební plán…</p>
      ) : schedule.isError ? (
        <Alert tone="warning" title="Platební plán se nepodařilo načíst.">
          <button className="font-medium underline" onClick={() => void schedule.refetch()}>
            Zkusit znovu
          </button>
        </Alert>
      ) : schedule.data.entries.length === 0 ? (
        <EmptyState
          title="Zatím žádné aktuální smlouvy"
          description="Jakmile budete mít aktuální nájemní smlouvu, zobrazí se zde měsíční přehled plateb."
        />
      ) : (
        <div className="overflow-hidden rounded-lg border border-slate-200 bg-white shadow-sm">
          <div className="overflow-x-auto">
            <div role="table" aria-label="Platební plán" className="min-w-[980px]">
              <div
                role="row"
                className={`grid ${SCHEDULE_GRID_COLS} gap-4 border-b border-slate-200 bg-slate-50 px-5 py-2 text-xs font-medium uppercase tracking-[0.04em] text-slate-500`}
              >
                <span role="columnheader">Smlouva</span>
                <span role="columnheader">Nájemník</span>
                <span role="columnheader">Období</span>
                <span role="columnheader">Splatnost</span>
                <span role="columnheader" className="text-right">
                  Očekáváno
                </span>
                <span role="columnheader">Stav</span>
                <span role="columnheader" aria-hidden="true" />
              </div>
              {schedule.data.entries.map((entry) => {
                const key = entryKey(entry);
                const isPending = pendingKey === key && confirm.isPending;
                return (
                  <div
                    key={key}
                    role="row"
                    className={`grid ${SCHEDULE_GRID_COLS} gap-4 items-center border-b border-slate-100 px-5 py-3 text-sm last:border-b-0`}
                  >
                    <span role="cell" className="text-slate-900">
                      <Link
                        to="/app/contracts/$contractId/predpisy-a-platby"
                        params={{ contractId: entry.contractId }}
                        className="font-medium text-brand-600 hover:text-brand-700"
                      >
                        {entry.propertyName} · {entry.unitName}
                      </Link>
                    </span>
                    <span role="cell" className="text-slate-700">
                      {entry.tenantName}
                    </span>
                    <span role="cell" className="whitespace-nowrap text-slate-700">
                      {formatIsoDate(entry.periodStart)}
                    </span>
                    <span role="cell" className="whitespace-nowrap text-slate-700">
                      {formatIsoDate(entry.dueOn)}
                    </span>
                    <span role="cell" className="whitespace-nowrap text-right text-slate-900">
                      {formatMoney(entry.expectedAmountMinor, entry.currencyCode)}
                      {entry.paidAmountMinor > 0 && entry.paidAmountMinor < entry.expectedAmountMinor ? (
                        <span className="block text-xs font-normal text-slate-500">
                          Přijato {formatMoney(entry.paidAmountMinor, entry.currencyCode)}
                        </span>
                      ) : null}
                    </span>
                    <span role="cell">
                      <StatusBadge tone={STATUS_TONES[entry.status]}>
                        {STATUS_LABELS[entry.status]}
                      </StatusBadge>
                    </span>
                    <span role="cell" className="flex justify-end gap-2">
                      {entry.status !== "paid" ? (
                        <>
                          <Button
                            variant="secondary"
                            disabled={isPending}
                            // The server validates `receivedOn` against its own
                            // UTC clock, not the browser's local timezone — see
                            // `CreatePaymentDialog`'s identical comment.
                            onClick={() => submit(entry, utcTodayIsoDate(), () => {})}
                          >
                            Přišlo dnes
                          </Button>
                          <Button
                            variant="secondary"
                            disabled={isPending}
                            onClick={() => {
                              setError(null);
                              setDialogEntry(entry);
                            }}
                          >
                            Přišlo…
                          </Button>
                        </>
                      ) : null}
                    </span>
                  </div>
                );
              })}
            </div>
          </div>
        </div>
      )}

      {dialogEntry ? (
        <ConfirmScheduledPaymentDialog
          open
          onClose={() => setDialogEntry(null)}
          isPending={confirm.isPending}
          errorMessage={error}
          onSubmit={(receivedOn) => submit(dialogEntry, receivedOn, () => setDialogEntry(null))}
        />
      ) : null}
    </div>
  );
}
