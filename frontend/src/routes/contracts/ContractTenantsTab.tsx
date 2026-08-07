import { useParams } from "@tanstack/react-router";

import { useContractDetail } from "@/api/useContractDetail";
import { Alert } from "@/components/ui/Alert";
import { ContractPartiesList } from "@/components/contracts/ContractPartiesList";

export function ContractTenantsTab() {
  const { contractId } = useParams({ from: "/app/contracts/$contractId/najemnici" });
  const contractQuery = useContractDetail(contractId);

  if (contractQuery.isPending) {
    return <p className="text-sm text-slate-500">Načítáme nájemníky…</p>;
  }

  if (contractQuery.isError) {
    return (
      <Alert tone="warning" title="Nájemníky se nepodařilo načíst.">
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
    <div className="flex flex-col gap-4">
      <h2 className="text-lg font-semibold text-slate-900">Nájemníci</h2>
      <ContractPartiesList parties={contract.parties} />
    </div>
  );
}
