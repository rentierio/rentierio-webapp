import { useState } from "react";

import { ApiRequestError } from "@/api/http";
import type { MonthlyObligationSummary } from "@/api/monthlyObligations";
import { useAdjustments } from "@/api/useAdjustments";
import { useGenerateMonthlyObligations, useMonthlyObligations } from "@/api/useMonthlyObligations";
import { Alert } from "@/components/ui/Alert";
import { Button } from "@/components/ui/Button";
import { Card } from "@/components/ui/Card";
import { EmptyState } from "@/components/ui/EmptyState";
import { StatusBadge } from "@/components/ui/StatusBadge";
import { TextInput } from "@/components/ui/TextInput";
import { formatChargeCategory } from "@/components/recurringCharges/chargeCategoryOptions";
import { formatIsoDate, todayIsoDate } from "@/lib/date";
import { formatMoney } from "@/lib/money";
import { computeMonthlyTotals, computeTotalAsOfDate } from "@/lib/obligationTotals";

function describeGenerateError(error: unknown, fallback: string): string {
  if (!(error instanceof ApiRequestError)) {
    return fallback;
  }
  if (error.code === "contract_cancelled") {
    return "Na zrušenou smlouvu nelze poplatky vygenerovat.";
  }
  if (error.code === "validation_failed") {
    return "Zadejte platný měsíc v rozsahu podporovaných let.";
  }
  return fallback;
}

/** Today's month as a `YYYY-MM` string for an `<input type="month">`
 * default — the same local-timezone-safe construction as
 * `lib/date.ts`'s `todayIsoDate`. */
function currentMonthInput(): string {
  return todayIsoDate().slice(0, 7);
}

const MONTH_INPUT_PATTERN = /^(\d{4})-(\d{2})$/;

/** A blank or malformed `periodStart` (an emptied `<input type="month">`,
 * or free-text typed into a browser that falls back to a plain text field
 * for it — Firefox has no native month picker) must never fall through to
 * rendering the literal string `"undefined"` in this Czech-only UI. */
function monthLabel(periodStart: string): string {
  const match = MONTH_INPUT_PATTERN.exec(periodStart);
  if (!match) {
    return "—";
  }
  const [, year, month] = match;
  const monthNames = [
    "Leden", "Únor", "Březen", "Duben", "Květen", "Červen",
    "Červenec", "Srpen", "Září", "Říjen", "Listopad", "Prosinec",
  ];
  const index = Number(month) - 1;
  return `${monthNames[index] ?? month} ${year}`;
}

function obligationRow(obligation: MonthlyObligationSummary) {
  return (
    <li
      key={obligation.id}
      className="flex flex-wrap items-center justify-between gap-2 border-b py-3 last:border-0 text-sm"
    >
      <div className="flex items-center gap-2">
        <span className="font-medium text-slate-900">
          {formatChargeCategory(obligation.category, obligation.customLabel)}
        </span>
        {obligation.isProrated ? <StatusBadge tone="neutral">Poměrná část</StatusBadge> : null}
        {obligation.recurringChargeId === null ? (
          <StatusBadge tone="neutral">Smluvní nájemné</StatusBadge>
        ) : null}
      </div>
      <div className="flex items-center gap-3 text-slate-600">
        <span>Splatnost {formatIsoDate(obligation.dueOn)}</span>
        <span className="font-medium text-slate-900">
          {formatMoney(obligation.amountMinor, obligation.currencyCode)}
        </span>
      </div>
    </li>
  );
}

export function ObligationTimelineSection({
  contractId,
  currencyCode,
  canGenerate,
}: {
  contractId: string;
  currencyCode: string;
  canGenerate: boolean;
}) {
  const obligationsQuery = useMonthlyObligations(contractId);
  // Also fetched (and kept in sync) by `AdjustmentsSection` on the same
  // page — React Query dedupes identical query keys into one shared cache
  // entry, so this is a second consumer of the same request, not a second
  // network call.
  const adjustmentsQuery = useAdjustments(contractId);
  const generateObligations = useGenerateMonthlyObligations(contractId);

  const [monthInput, setMonthInput] = useState(currentMonthInput());
  const [generateError, setGenerateError] = useState<string | null>(null);
  const [asOfDate, setAsOfDate] = useState(todayIsoDate());

  if (obligationsQuery.isPending || adjustmentsQuery.isPending) {
    return <p className="text-sm text-slate-500">Načítáme poplatky…</p>;
  }

  if (obligationsQuery.isError || adjustmentsQuery.isError) {
    return (
      <Alert tone="warning" title="Poplatky se nepodařilo načíst.">
        <button
          type="button"
          className="font-medium underline"
          onClick={() => {
            void obligationsQuery.refetch();
            void adjustmentsQuery.refetch();
          }}
        >
          Zkusit znovu
        </button>
      </Alert>
    );
  }

  const obligations = obligationsQuery.data.obligations;
  const adjustments = adjustmentsQuery.data.adjustments;
  const monthlyTotals = computeMonthlyTotals(obligations, adjustments);
  const totalAsOfDate = computeTotalAsOfDate(obligations, adjustments, asOfDate);

  const isMonthInputValid = MONTH_INPUT_PATTERN.test(monthInput);
  const selectedPeriodStart = isMonthInputValid ? `${monthInput}-01` : "";
  const selectedMonthObligations = obligations
    .filter((obligation) => obligation.periodStart === selectedPeriodStart)
    .sort((a, b) => a.category.localeCompare(b.category));
  // A period can genuinely have zero obligations after a real generate
  // call (it falls entirely outside the contract's occupied window — see
  // `domain::monthly_obligation`'s module doc comment) — that is a
  // different, more informative state than "nobody has generated this
  // month yet", so it's tracked via the mutation's own last result rather
  // than conflated with it.
  const generatedEmptyForSelectedPeriod =
    generateObligations.isSuccess &&
    generateObligations.variables === selectedPeriodStart &&
    generateObligations.data.obligations.length === 0;

  return (
    <div className="flex flex-col gap-4">
      <div>
        <h2 className="text-lg font-semibold text-slate-900">Časová osa poplatků</h2>
        <p className="text-sm text-slate-500">
          Poplatky se pro daný měsíc vypočítají až na vyžádání — vygenerování lze kdykoliv zopakovat.
        </p>
      </div>

      {canGenerate ? (
        <Card className="flex flex-wrap items-end gap-3">
          <TextInput
            label="Měsíc"
            type="month"
            value={monthInput}
            onChange={(event) => setMonthInput(event.target.value)}
          />
          <Button
            onClick={() => {
              setGenerateError(null);
              generateObligations.mutate(selectedPeriodStart, {
                onError: (error) =>
                  setGenerateError(describeGenerateError(error, "Poplatky se nepodařilo vygenerovat.")),
              });
            }}
            disabled={generateObligations.isPending || !isMonthInputValid}
          >
            {generateObligations.isPending ? "Generujeme…" : "Vygenerovat"}
          </Button>
          {generateError ? (
            <p className="w-full text-sm text-red-600">{generateError}</p>
          ) : null}
        </Card>
      ) : null}

      {selectedMonthObligations.length === 0 ? (
        <EmptyState
          title={
            generatedEmptyForSelectedPeriod
              ? `Pro měsíc ${monthLabel(selectedPeriodStart)} nevznikly žádné poplatky`
              : `Pro měsíc ${monthLabel(selectedPeriodStart)} zatím nic nebylo vygenerováno`
          }
          description={
            generatedEmptyForSelectedPeriod
              ? "Tento měsíc je mimo dobu nájmu podle smlouvy."
              : canGenerate
                ? "Vyberte měsíc výše a klikněte na „Vygenerovat“."
                : "Zatím bez dat."
          }
        />
      ) : (
        <Card>
          <p className="mb-2 text-sm font-medium text-slate-900">{monthLabel(selectedPeriodStart)}</p>
          <ul className="flex flex-col">{selectedMonthObligations.map(obligationRow)}</ul>
        </Card>
      )}

      <div>
        <h3 className="text-base font-semibold text-slate-900">Očekávané celkové částky</h3>
        <p className="text-sm text-slate-500">
          Součet vygenerovaných poplatků a jednorázových úprav podle data účinnosti.
        </p>
      </div>

      <Card className="flex flex-wrap items-end gap-3">
        <TextInput
          label="Stav ke dni"
          type="date"
          value={asOfDate}
          onChange={(event) => setAsOfDate(event.target.value)}
        />
        <div>
          <p className="text-sm text-slate-500">Očekáváno celkem ke zvolenému dni</p>
          <p className="text-lg font-semibold text-slate-900">{formatMoney(totalAsOfDate, currencyCode)}</p>
        </div>
      </Card>

      {monthlyTotals.length === 0 ? (
        <EmptyState
          title="Zatím bez dat"
          description="Jakmile vygenerujete poplatky nebo přidáte úpravu, měsíční přehled se zobrazí zde."
        />
      ) : (
        <Card className="overflow-x-auto p-0">
          <table className="w-full text-left text-sm">
            <caption className="sr-only">Očekávané celkové částky podle měsíce</caption>
            <thead className="border-b bg-slate-50 text-slate-600">
              <tr>
                <th className="px-4 py-3">Měsíc</th>
                <th className="px-4 py-3">Poplatky</th>
                <th className="px-4 py-3">Úpravy</th>
                <th className="px-4 py-3">Celkem</th>
              </tr>
            </thead>
            <tbody>
              {monthlyTotals.map((row) => (
                <tr key={row.periodStart} className="border-b last:border-0">
                  <td className="px-4 py-3 whitespace-nowrap">{monthLabel(row.periodStart)}</td>
                  <td className="px-4 py-3 whitespace-nowrap">
                    {formatMoney(row.obligationsTotalMinor, currencyCode)}
                  </td>
                  <td className="px-4 py-3 whitespace-nowrap">
                    {row.adjustmentsTotalMinor >= 0 ? "+" : "−"}
                    {formatMoney(Math.abs(row.adjustmentsTotalMinor), currencyCode)}
                  </td>
                  <td className="px-4 py-3 whitespace-nowrap font-medium text-slate-900">
                    {formatMoney(row.totalMinor, currencyCode)}
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        </Card>
      )}
    </div>
  );
}
