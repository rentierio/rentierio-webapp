import { Link } from "@tanstack/react-router";

import type { ContractSummary } from "@/api/rentalContracts";
import { CONTRACT_STATUS_LABELS, formatContractPeriod } from "@/components/contracts/contractOptions";
import { formatIsoDate } from "@/lib/date";
import { formatMoney } from "@/lib/money";

/** The Přehled tab's "Podmínky smlouvy" card — the design's fixed six
 * fields, plus two conditional ones (skutečné ukončení, poznámka) this
 * codebase already tracked before the redesign and that would otherwise be
 * lost by following the design's field list literally. */
export function ContractTermsCard({ contract }: { contract: ContractSummary }) {
  return (
    // A plain div here, not `Card`: passing `p-0` to override `Card`'s own
    // `p-6` doesn't actually win the cascade — see
    // RecurringChargesSection.tsx's identical comment.
    <div className="flex flex-col overflow-hidden rounded-lg border border-slate-200 bg-white shadow-sm">
      <div className="flex items-center justify-between border-b border-slate-200 px-5 py-4">
        <h2 className="text-base font-semibold text-slate-900">Podmínky smlouvy</h2>
        {contract.status === "confirmed" ? (
          <Link
            to="/app/contracts/$contractId/edit"
            params={{ contractId: contract.id }}
            className="text-[13px] font-medium text-brand-600 hover:text-brand-700"
          >
            Upravit
          </Link>
        ) : null}
      </div>
      <div className="grid grid-cols-1 gap-x-6 gap-y-4 px-5 py-5 sm:grid-cols-2">
        <div>
          <p className="text-sm text-slate-500">Stav smlouvy</p>
          <p className="text-sm text-slate-900">{CONTRACT_STATUS_LABELS[contract.status]}</p>
        </div>
        <div>
          <p className="text-sm text-slate-500">Doba nájmu</p>
          <p className="text-sm text-slate-900">
            {formatContractPeriod(contract.startsOn, contract.endsOn)}
          </p>
        </div>
        <div>
          <p className="text-sm text-slate-500">Smluvní měsíční nájemné</p>
          <p className="text-sm text-slate-900">
            {formatMoney(contract.monthlyRentAmountMinor, contract.currencyCode)}
          </p>
        </div>
        <div>
          <p className="text-sm text-slate-500">Vratná kauce (požadováno)</p>
          <p className="text-sm text-slate-900">
            {formatMoney(contract.requiredDepositAmountMinor, contract.currencyCode)}
          </p>
        </div>
        <div>
          <p className="text-sm text-slate-500">Den splatnosti</p>
          <p className="text-sm text-slate-900">{contract.paymentDueDay}. den v měsíci</p>
        </div>
        <div>
          <p className="text-sm text-slate-500">Číslo smlouvy</p>
          <p className="text-sm text-slate-900">{contract.contractNumber ?? "—"}</p>
        </div>
        {contract.terminatedOn ? (
          <div>
            <p className="text-sm text-slate-500">Skutečné ukončení</p>
            <p className="text-sm text-slate-900">{formatIsoDate(contract.terminatedOn)}</p>
          </div>
        ) : null}
        {contract.note ? (
          <div className="sm:col-span-2">
            <p className="text-sm text-slate-500">Poznámka</p>
            <p className="text-sm text-slate-900">{contract.note}</p>
          </div>
        ) : null}
      </div>
    </div>
  );
}
