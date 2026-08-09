import { useParams } from "@tanstack/react-router";

import { useContractDetail } from "@/api/useContractDetail";
import { Alert } from "@/components/ui/Alert";
import { AdjustmentsSection } from "@/components/obligations/AdjustmentsSection";
import { RecurringChargesSection } from "@/components/recurringCharges/RecurringChargesSection";

export function ContractChargesTab() {
  const { contractId } = useParams({ from: "/app/contracts/$contractId/poplatky" });
  const contractQuery = useContractDetail(contractId);

  if (contractQuery.isPending) {
    return <p className="text-sm text-slate-500">Načítáme poplatky…</p>;
  }

  if (contractQuery.isError) {
    return (
      <Alert tone="warning" title="Poplatky se nepodařilo načíst.">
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
    <div className="flex flex-col gap-8">
      <RecurringChargesSection contract={contract} />
      <AdjustmentsSection
        contractId={contractId}
        currencyCode={contract.currencyCode}
        contractStartsOn={contract.startsOn}
        canRecord={contract.status !== "cancelled"}
      />
    </div>
  );
}
