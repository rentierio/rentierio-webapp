import { Link } from "@tanstack/react-router";

import type { ContractSummary } from "@/api/rentalContracts";
import { useRecurringCharges } from "@/api/useRecurringCharges";
import { Card } from "@/components/ui/Card";
import {
  findScheduledChange,
  formatChargeCategory,
  groupChargesByDefinition,
} from "@/components/recurringCharges/chargeCategoryOptions";
import { computeCurrentChargeTotals } from "@/lib/chargeTotals";
import { formatIsoDate, todayIsoDate } from "@/lib/date";
import { formatMoney } from "@/lib/money";

/** The Přehled tab's compressed, read-only Poplatky summary — a genuinely
 * separate component from `RecurringChargesSection`, not a "compact" mode
 * on it: no mutations, no dialogs, no history disclosure, different footer
 * copy. Historical versions never show here (per the design handoff) —
 * they live behind "Zobrazit historii" in the Poplatky tab itself. */
export function ChargesSummaryCard({ contract }: { contract: ContractSummary }) {
  const chargesQuery = useRecurringCharges(contract.id);
  // Local date, matching RecurringChargesSection's own "today" — using a
  // different basis (e.g. UTC) here would let the reported total disagree
  // with the Poplatky tab's during the UTC/local offset window.
  const today = todayIsoDate();

  return (
    <Card className="flex flex-col gap-0 p-0">
      <div className="flex items-center justify-between px-6 py-4">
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
        <p className="px-6 pb-5 text-sm text-slate-500">Načítáme poplatky…</p>
      ) : chargesQuery.isError ? (
        <p className="px-6 pb-5 text-sm text-slate-500">Poplatky se nepodařilo načíst.</p>
      ) : (
        (() => {
          const groups = groupChargesByDefinition(chargesQuery.data.charges);
          const totals = computeCurrentChargeTotals(contract, chargesQuery.data.charges, today);
          // When a charge has a scheduled future change, its row already
          // shows the *new* amount (old struck through) rather than what's
          // effective today — so the footer must total the same "once
          // scheduled changes land" state instead of today's, or the sum
          // below the table would silently disagree with what the rows
          // above it display. Reusing `computeCurrentChargeTotals` with the
          // earliest scheduled change's own date as the cutoff resolves
          // each group to whichever version is effective *then*, which for
          // an already-open future version is exactly its new terms.
          const scheduledChanges = groups
            .map((group) => findScheduledChange(group, today))
            .filter((change) => change !== null);
          const earliestChangeDate =
            scheduledChanges.length > 0
              ? scheduledChanges.reduce((earliest, change) =>
                  change.changeDate < earliest.changeDate ? change : earliest,
                ).changeDate
              : null;
          const footerTotals = earliestChangeDate
            ? computeCurrentChargeTotals(contract, chargesQuery.data.charges, earliestChangeDate)
            : totals;
          return (
            <>
              <table className="w-full text-left text-sm">
                <tbody>
                  {!totals.rentEffectiveToday && totals.isContractCurrentlyActive ? (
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
                    const openVersion = group.versions.find((version) => version.validTo === null);
                    const effective =
                      group.versions.find(
                        (version) => version.validFrom <= today && (!version.validTo || version.validTo >= today),
                      ) ?? openVersion;
                    if (!effective) {
                      return null;
                    }
                    const scheduledChange = findScheduledChange(group, today);
                    return (
                      <tr
                        key={`${group.category}:${group.customLabel ?? ""}`}
                        className={`border-b border-slate-100 ${scheduledChange ? "bg-amber-50" : ""}`}
                      >
                        <td className="px-6 py-2.5 text-slate-900">
                          {formatChargeCategory(group.category, group.customLabel)}
                          {scheduledChange ? (
                            <span className="ml-2 text-xs text-amber-800">
                              změna od {formatIsoDate(scheduledChange.changeDate)}
                            </span>
                          ) : null}
                        </td>
                        <td className="px-6 py-2.5 text-slate-500">
                          {/* A scheduled change already shows the *new*
                              amount emphasized in the next cell — its type
                              must come from that same (open) version, not
                              today's, or the row could label a future fixed
                              payment "Záloha" (or vice versa). */}
                          {(scheduledChange ? openVersion : effective)?.participatesInSettlement
                            ? "Záloha"
                            : "Pevná platba"}
                        </td>
                        <td className="px-6 py-2.5 text-right text-slate-900">
                          {scheduledChange ? (
                            <>
                              <span className="text-slate-400 line-through">
                                {formatMoney(scheduledChange.oldAmountMinor, effective.currencyCode)}
                              </span>{" "}
                              {formatMoney(scheduledChange.newAmountMinor, effective.currencyCode)}
                            </>
                          ) : (
                            formatMoney(effective.amountMinor, effective.currencyCode)
                          )}
                        </td>
                      </tr>
                    );
                  })}
                </tbody>
              </table>
              <div className="flex justify-between border-t border-slate-200 bg-slate-50 px-6 py-3 text-sm font-semibold text-slate-900">
                <span>
                  {earliestChangeDate
                    ? `Celkem měsíčně od ${formatIsoDate(earliestChangeDate)}`
                    : "Celkem měsíčně"}
                </span>
                <span>{formatMoney(footerTotals.totalMinor, contract.currencyCode)}</span>
              </div>
            </>
          );
        })()
      )}
    </Card>
  );
}
