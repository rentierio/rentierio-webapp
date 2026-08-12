import { useState } from "react";

import type { AccountSummary, AccountSummaryPeriod } from "@/api/accountSummary";
import type { ScheduleStatus } from "@/api/paymentSchedule";
import { useAccountSummary } from "@/api/useAccountSummary";
import { Alert } from "@/components/ui/Alert";
import { StatusBadge, type StatusTone } from "@/components/ui/StatusBadge";
import { TextInput } from "@/components/ui/TextInput";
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

const PERIODS_GRID_COLS = "grid-cols-[140px_140px_1fr_1fr_140px]";

function StatTile({
  label,
  amountMinor,
  currencyCode,
  tone,
}: {
  label: string;
  amountMinor: number;
  currencyCode: string;
  tone: "neutral" | "negative" | "positive" | "amber";
}) {
  const toneClasses: Record<typeof tone, string> = {
    neutral: "border-slate-200 bg-white",
    negative: "border-red-300 bg-red-50",
    positive: "border-emerald-300 bg-emerald-50",
    amber: "border-amber-300 bg-amber-50",
  };
  return (
    <div role="group" aria-label={label} className={`rounded-lg border p-4 ${toneClasses[tone]}`}>
      <p className="text-xs font-medium uppercase tracking-wide text-slate-500">{label}</p>
      <p className="mt-1 text-lg font-semibold text-slate-900">{formatMoney(amountMinor, currencyCode)}</p>
    </div>
  );
}

function AccountSummaryBody({ data, currencyCode }: { data: AccountSummary; currencyCode: string }) {
  return (
    <>
      <div
        role="group"
        aria-label="Souhrn účtu"
        className="grid grid-cols-2 gap-3 sm:grid-cols-3 lg:grid-cols-5"
      >
        <StatTile label="Očekáváno" amountMinor={data.expectedAmountMinor} currencyCode={currencyCode} tone="neutral" />
        <StatTile label="Přijato" amountMinor={data.paidAmountMinor} currencyCode={currencyCode} tone="neutral" />
        <StatTile
          label="Po splatnosti"
          amountMinor={data.overdueAmountMinor}
          currencyCode={currencyCode}
          tone={data.overdueAmountMinor > 0 ? "negative" : "neutral"}
        />
        <StatTile
          label="Předplaceno"
          amountMinor={data.prepaidAmountMinor}
          currencyCode={currencyCode}
          tone={data.prepaidAmountMinor > 0 ? "positive" : "neutral"}
        />
        <StatTile
          label="Nealokováno"
          amountMinor={data.unallocatedAmountMinor}
          currencyCode={currencyCode}
          tone={data.unallocatedAmountMinor > 0 ? "amber" : "neutral"}
        />
      </div>
      {data.periods.length === 0 ? (
        <p className="text-sm text-slate-500">Pro tuto smlouvu ještě nebyly vygenerovány žádné předpisy.</p>
      ) : (
        <div className="overflow-hidden rounded-lg border border-slate-200 bg-white shadow-sm">
          <div className="overflow-x-auto">
            <div role="table" aria-label="Přehled období" className="min-w-[760px]">
              <div
                role="row"
                className={`grid ${PERIODS_GRID_COLS} gap-4 border-b border-slate-200 bg-slate-50 px-5 py-2 text-xs font-medium uppercase tracking-[0.04em] text-slate-500`}
              >
                <span role="columnheader">Období</span>
                <span role="columnheader">Splatnost</span>
                <span role="columnheader" className="text-right">
                  Očekáváno
                </span>
                <span role="columnheader" className="text-right">
                  Přijato
                </span>
                <span role="columnheader">Stav</span>
              </div>
              {data.periods.map((period: AccountSummaryPeriod) => (
                <div
                  key={period.periodStart}
                  role="row"
                  className={`grid ${PERIODS_GRID_COLS} gap-4 items-center border-b border-slate-100 px-5 py-3 text-sm last:border-b-0`}
                >
                  <span role="cell" className="whitespace-nowrap text-slate-900">
                    {formatIsoDate(period.periodStart)}
                  </span>
                  <span role="cell" className="whitespace-nowrap text-slate-700">
                    {formatIsoDate(period.dueOn)}
                  </span>
                  <span role="cell" className="text-right text-slate-900">
                    {formatMoney(period.expectedAmountMinor, period.currencyCode)}
                  </span>
                  <span role="cell" className="text-right text-slate-900">
                    {formatMoney(period.paidAmountMinor, period.currencyCode)}
                  </span>
                  <span role="cell">
                    <StatusBadge tone={STATUS_TONES[period.status]}>{STATUS_LABELS[period.status]}</StatusBadge>
                  </span>
                </div>
              ))}
            </div>
          </div>
        </div>
      )}
    </>
  );
}

/** Phase 3, PR 3.5 — a contract's arrears/account summary as of a
 * selected date, sitting above the plain payment ledger
 * (`PaymentsSection`) on the "Předpisy a platby" tab. Read-only: nothing
 * here writes anything, it only aggregates rows every earlier Phase 3
 * slice already writes (`monthly_obligations`, `payment_allocations`,
 * `payments`, `adjustments`) — see `domain::account_summary`'s own module
 * doc comment for the exact computation. */
export function AccountSummarySection({
  contractId,
  currencyCode,
}: {
  contractId: string;
  currencyCode: string;
}) {
  // UTC, not the browser's local timezone: the server's own default (when
  // `asOf` is omitted) is `Utc::now().date_naive()`, and the "Platby"
  // page's schedule generation window is UTC-anchored too — using local
  // "today" here could disagree with both during the UTC-to-Prague offset
  // window (e.g. 00:00-02:00 in Prague), the same reasoning
  // `DepositClosingDialog` already documents for its own date default.
  const [asOf, setAsOf] = useState(utcTodayIsoDate());
  const summary = useAccountSummary(contractId, asOf);

  return (
    <section className="flex flex-col gap-4" aria-labelledby="account-summary-heading">
      <div className="flex items-center justify-between gap-4">
        <div>
          <h2 id="account-summary-heading" className="text-lg font-semibold text-slate-900">
            Stav účtu
          </h2>
          <p className="text-sm text-slate-500">Očekávané, přijaté a nezaplacené částky ke zvolenému datu.</p>
        </div>
        <TextInput
          label="Ke dni"
          type="date"
          value={asOf}
          onChange={(event) => setAsOf(event.target.value)}
        />
      </div>
      {asOf === "" ? (
        <p className="text-sm text-slate-500">Zadejte platné datum.</p>
      ) : summary.isPending ? (
        <p className="text-sm text-slate-500">Načítáme stav účtu…</p>
      ) : summary.isError ? (
        <Alert tone="warning" title="Stav účtu se nepodařilo načíst.">
          <button type="button" className="font-medium underline" onClick={() => void summary.refetch()}>
            Zkusit znovu
          </button>
        </Alert>
      ) : (
        <AccountSummaryBody data={summary.data} currencyCode={currencyCode} />
      )}
    </section>
  );
}
