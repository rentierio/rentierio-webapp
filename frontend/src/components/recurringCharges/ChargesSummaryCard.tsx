import { Link } from "@tanstack/react-router";

import type { RecurringChargeSummary } from "@/api/recurringCharges";
import type { ContractSummary } from "@/api/rentalContracts";
import { useRecurringCharges } from "@/api/useRecurringCharges";
import {
  formatChargeCategory,
  groupChargesByDefinition,
  resolveChargeGroupDisplay,
} from "@/components/recurringCharges/chargeCategoryOptions";
import { computeCurrentChargeTotals } from "@/lib/chargeTotals";
import { formatIsoDate, todayIsoDate } from "@/lib/date";
import { formatMoney, formatMoneyWithoutCurrency } from "@/lib/money";

/** The Přehled tab's compressed, read-only Poplatky summary — a genuinely
 * separate component from `RecurringChargesSection`, not a "compact" mode
 * on it: no mutations, no dialogs, no history disclosure, different footer
 * copy. Fully-ended charge definitions never show here (per the design
 * handoff) — they live behind "Zobrazit historii" in the Poplatky tab
 * itself; a not-yet-started one still shows (its row already carries an
 * amount worth summing). */
export function ChargesSummaryCard({ contract }: { contract: ContractSummary }) {
  const chargesQuery = useRecurringCharges(contract.id);
  // Local date, matching RecurringChargesSection's own "today" — using a
  // different basis (e.g. UTC) here would let the reported total disagree
  // with the Poplatky tab's during the UTC/local offset window.
  const today = todayIsoDate();

  return (
    // A plain div here, not `Card`: passing `p-0` to override `Card`'s own
    // `p-6` doesn't actually win the cascade (equal specificity, `.p-6`
    // compiles later — see RecurringChargesSection.tsx's identical
    // comment), so this card was silently rendering with 24px of padding
    // around the header and table on every side. `overflow-hidden` clips
    // the header/footer's rounded corners; the table's own inner
    // `overflow-x-auto` wrapper handles horizontal scrolling instead.
    <div className="flex flex-col overflow-hidden rounded-lg border border-slate-200 bg-white shadow-sm">
      <div className="flex items-center justify-between border-b border-slate-200 px-5 py-4">
        <h2 className="text-[15px] font-semibold text-slate-900">Poplatky</h2>
        <Link
          to="/app/contracts/$contractId/poplatky"
          params={{ contractId: contract.id }}
          className="text-[13px] font-medium text-brand-600 hover:text-brand-700"
        >
          Otevřít záložku
        </Link>
      </div>

      {chargesQuery.isPending ? (
        <p className="px-5 py-5 text-sm text-slate-500">Načítáme poplatky…</p>
      ) : chargesQuery.isError ? (
        <p className="px-5 py-5 text-sm text-slate-500">Poplatky se nepodařilo načíst.</p>
      ) : (
        <ChargesSummaryBody contract={contract} charges={chargesQuery.data.charges} today={today} />
      )}
    </div>
  );
}

function ChargesSummaryBody({
  contract,
  charges,
  today,
}: {
  contract: ContractSummary;
  charges: RecurringChargeSummary[];
  today: string;
}) {
  const totals = computeCurrentChargeTotals(contract, charges, today);
  if (!totals.isContractCurrentlyActive) {
    return (
      <p className="px-6 py-5 text-sm text-slate-500">
        Smlouva aktuálně neprobíhá, poplatky se momentálně neúčtují.
      </p>
    );
  }

  const groups = groupChargesByDefinition(charges);
  const gridCols = "grid-cols-[1fr_130px_150px]";

  return (
    <>
      {/* Same role="table"/role="row" grid-div pattern (and colors,
          padding, typography) as the Poplatky tab's own "Aktuální
          poplatky" table (RecurringChargesSection.tsx), so the two tables
          look and feel the same — this card just keeps its own px-6
          rhythm (matching the header just above) instead of Poplatky's
          standalone px-5, since it's nested inside this Card rather than
          being its own bordered block. The amber "scheduled change"
          preview (background + struck-through old amount) is this card's
          own, deliberately different feature — see the module doc
          comment — and stays unchanged. */}
      <div className="overflow-x-auto">
        <div role="table" aria-label="Poplatky" className="min-w-[420px]">
          <div
            role="row"
            className={`grid ${gridCols} border-b border-slate-200 bg-slate-50 px-6 py-2 text-xs font-medium uppercase tracking-[0.04em] text-slate-500`}
          >
            <span role="columnheader">Poplatek</span>
            <span role="columnheader">Typ</span>
            <span role="columnheader" className="text-right">
              Částka
            </span>
          </div>
          {!totals.rentEffectiveToday ? (
            <div role="row" className={`grid ${gridCols} items-center border-b border-slate-100 px-6 py-2.5 text-sm`}>
              <span role="cell" className="text-slate-900">
                Nájemné <span className="text-xs text-slate-500">ze smlouvy</span>
              </span>
              <span role="cell" className="text-slate-500">
                Pevná platba
              </span>
              <span role="cell" className="text-right text-slate-900">
                {formatMoney(contract.monthlyRentAmountMinor, contract.currencyCode)}
              </span>
            </div>
          ) : null}
          {groups.map((group) => {
            const { version, isFutureDated, isEffectiveToday, replacedVersion } = resolveChargeGroupDisplay(
              group,
              today,
            );
            if (!isEffectiveToday && !isFutureDated) {
              // Fully ended, no successor — history, not shown here.
              return null;
            }
            return (
              <div
                key={`${group.category}:${group.customLabel ?? ""}`}
                role="row"
                className={`grid ${gridCols} items-center border-b border-slate-100 px-6 py-2.5 text-sm ${isFutureDated ? "bg-amber-50" : ""}`}
              >
                <span role="cell" className="text-slate-900">
                  {formatChargeCategory(group.category, group.customLabel)}
                  {isFutureDated ? (
                    <span className="ml-2 text-xs text-amber-800">
                      {replacedVersion ? "změna od " : "od "}
                      {formatIsoDate(version.validFrom)}
                    </span>
                  ) : null}
                </span>
                <span role="cell" className="text-slate-500">
                  {version.participatesInSettlement ? "Záloha" : "Pevná platba"}
                </span>
                <span role="cell" className="text-right text-slate-900">
                  {replacedVersion ? (
                    <>
                      <span className="text-slate-400 line-through">
                        {formatMoneyWithoutCurrency(replacedVersion.amountMinor)}
                      </span>{" "}
                      {formatMoney(version.amountMinor, version.currencyCode)}
                    </>
                  ) : (
                    formatMoney(version.amountMinor, version.currencyCode)
                  )}
                </span>
              </div>
            );
          })}
          <div role="row" className={`grid ${gridCols} bg-slate-50 px-6 py-3 text-sm font-semibold text-slate-900`}>
            <span role="cell">
              {totals.earliestFutureDate
                ? `Celkem měsíčně od ${formatIsoDate(totals.earliestFutureDate)}`
                : "Celkem měsíčně"}
            </span>
            <span role="cell" />
            <span role="cell" className="text-right">
              {formatMoney(totals.totalMinor, contract.currencyCode)}
            </span>
          </div>
        </div>
      </div>
    </>
  );
}
