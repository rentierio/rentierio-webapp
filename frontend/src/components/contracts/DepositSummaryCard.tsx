import { Link } from "@tanstack/react-router";

import { useDepositLedger } from "@/api/useDepositLedger";
import { Card } from "@/components/ui/Card";
import { formatMoney } from "@/lib/money";

/** The Přehled tab's deliberately quiet Kauce summary — a one-line
 * held/required figure and a link into the full ledger, no progress bar or
 * five-metric-card treatment (explicitly rejected by the design handoff). */
export function DepositSummaryCard({ contractId }: { contractId: string }) {
  const ledger = useDepositLedger(contractId);

  return (
    <Card className="flex items-center justify-between gap-3 px-6 py-4">
      <div>
        <p className="text-sm font-medium text-slate-900">Kauce</p>
        {ledger.isPending ? (
          <p className="mt-0.5 text-[13px] text-slate-500">Načítáme…</p>
        ) : ledger.isError ? (
          <p className="mt-0.5 text-[13px] text-slate-500">Kauci se nepodařilo načíst.</p>
        ) : (
          (() => {
            const data = ledger.data;
            const reversedIds = new Set(
              data.transactions.map((row) => row.reversesTransactionId).filter(Boolean),
            );
            const hasDeductions = data.transactions.some(
              (row) => row.kind === "deduction" && !reversedIds.has(row.id),
            );
            return (
              <p className="mt-0.5 text-[13px] text-slate-500">
                Drženo {formatMoney(data.heldAmountMinor, data.currencyCode)} z{" "}
                {formatMoney(data.requiredAmountMinor, data.currencyCode)} ·{" "}
                {hasDeductions ? "se srážkami" : "bez srážek"}
              </p>
            );
          })()
        )}
      </div>
      <Link
        to="/app/contracts/$contractId/kauce"
        params={{ contractId }}
        className="text-[13px] font-medium text-brand-600 hover:text-brand-700"
      >
        Otevřít
      </Link>
    </Card>
  );
}
