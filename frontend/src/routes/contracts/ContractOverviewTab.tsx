import { useParams } from "@tanstack/react-router";

import { useContractDetail } from "@/api/useContractDetail";
import { Alert } from "@/components/ui/Alert";
import { ContractPartiesList } from "@/components/contracts/ContractPartiesList";
import { ContractTermsCard } from "@/components/contracts/ContractTermsCard";
import { DepositSummaryCard } from "@/components/contracts/DepositSummaryCard";
import { PlaceholderSummaryCard } from "@/components/contracts/PlaceholderSummaryCard";
import { ChargesSummaryCard } from "@/components/recurringCharges/ChargesSummaryCard";

// No "Změna oproti podepsané smlouvě" banner and no amendment actions here
// — both depend on comparing against a signed document's stored snapshot
// (roadmap Phase 8, PR 8.9), which doesn't exist yet. There is no signed
// document to ever compare against, so this is omitted outright rather than
// stubbed. See .agents/design/contract-detail/backend-spec.md.
export function ContractOverviewTab() {
  const { contractId } = useParams({ from: "/app/contracts/$contractId/" });
  const contractQuery = useContractDetail(contractId);

  if (contractQuery.isPending) {
    return <p className="text-sm text-slate-500">Načítáme smlouvu…</p>;
  }

  if (contractQuery.isError) {
    return (
      <Alert tone="warning" title="Smlouvu se nepodařilo načíst.">
        <button
          type="button"
          className="font-medium underline"
          onClick={() => void contractQuery.refetch()}
        >
          Zkusit znovu
        </button>
      </Alert>
    );
  }

  const contract = contractQuery.data;

  return (
    <div className="grid grid-cols-1 items-start gap-6 lg:grid-cols-[1.35fr_1fr]">
      <div className="flex flex-col gap-6">
        <ContractTermsCard contract={contract} />
        <ChargesSummaryCard contract={contract} />
        <DepositSummaryCard contractId={contract.id} />
      </div>
      <div className="flex flex-col gap-6">
        <PlaceholderSummaryCard
          title="Dokumenty"
          subtitle="Zatím nedostupné."
          linkLabel="Otevřít záložku"
          tab="dokumenty"
          contractId={contract.id}
        />
        {/* A plain div here, not `Card`: passing `p-0` to override `Card`'s
            own `p-6` doesn't actually win the cascade — see
            RecurringChargesSection.tsx's identical comment. */}
        <div className="flex flex-col overflow-hidden rounded-lg border border-slate-200 bg-white shadow-sm">
          <div className="border-b border-slate-200 px-5 py-4">
            <h2 className="text-base font-semibold text-slate-900">Nájemníci</h2>
          </div>
          <div className="px-5">
            <ContractPartiesList parties={contract.parties} variant="compact" />
          </div>
        </div>
        <PlaceholderSummaryCard
          title="Předání a klíče"
          subtitle="Zatím nedostupné."
          linkLabel="Otevřít"
          tab="predani-a-klice"
          contractId={contract.id}
        />
      </div>
    </div>
  );
}
