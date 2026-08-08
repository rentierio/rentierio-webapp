import { Link } from "@tanstack/react-router";

import type { RecurringChargeSummary } from "@/api/recurringCharges";
import type { ContractSummary } from "@/api/rentalContracts";
import { useRecurringCharges } from "@/api/useRecurringCharges";
import { Card } from "@/components/ui/Card";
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
    <Card className="flex flex-col gap-0 p-0">
      <div className="flex items-center justify-between border-b border-slate-200 px-6 py-4">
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
        <p className="px-6 py-5 text-sm text-slate-500">Načítáme poplatky…</p>
      ) : chargesQuery.isError ? (
        <p className="px-6 py-5 text-sm text-slate-500">Poplatky se nepodařilo načíst.</p>
      ) : (
        <ChargesSummaryBody contract={contract} charges={chargesQuery.data.charges} today={today} />
      )}
    </Card>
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

  return (
    <>
      <div className="overflow-x-auto">
        <table className="w-full text-left text-sm">
          <tbody>
            {!totals.rentEffectiveToday ? (
              <tr className="border-b border-slate-100">
                <td className="px-6 py-2.5 text-slate-900">
                  Nájemné <span className="text-xs text-slate-500">ze smlouvy</span>
                </td>
                <td className="px-6 py-2.5 text-slate-500">Pevná platba</td>
                <td className="px-6 py-2.5 text-right text-slate-900">
                  {formatMoney(contract.monthlyRentAmountMinor, contract.currencyCode)}
                </td>
              </tr>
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
                <tr
                  key={`${group.category}:${group.customLabel ?? ""}`}
                  className={`border-b border-slate-100 ${isFutureDated ? "bg-amber-50" : ""}`}
                >
                  <td className="px-6 py-2.5 text-slate-900">
                    {formatChargeCategory(group.category, group.customLabel)}
                    {isFutureDated ? (
                      <span className="ml-2 text-xs text-amber-800">
                        {replacedVersion ? "změna od " : "od "}
                        {formatIsoDate(version.validFrom)}
                      </span>
                    ) : null}
                  </td>
                  <td className="px-6 py-2.5 text-slate-500">
                    {version.participatesInSettlement ? "Záloha" : "Pevná platba"}
                  </td>
                  <td className="px-6 py-2.5 text-right text-slate-900">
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
                  </td>
                </tr>
              );
            })}
          </tbody>
        </table>
      </div>
      <div className="flex justify-between border-t border-slate-200 bg-slate-50 px-6 py-3 text-sm font-semibold text-slate-900">
        <span>
          {totals.earliestFutureDate
            ? `Celkem měsíčně od ${formatIsoDate(totals.earliestFutureDate)}`
            : "Celkem měsíčně"}
        </span>
        <span>{formatMoney(totals.totalMinor, contract.currencyCode)}</span>
      </div>
    </>
  );
}
