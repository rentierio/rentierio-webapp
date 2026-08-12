import { useParams } from "@tanstack/react-router";

import { useContractDetail } from "@/api/useContractDetail";
import { Alert } from "@/components/ui/Alert";
import { AccountSummarySection } from "@/components/contracts/AccountSummarySection";
import { PaymentsSection } from "@/components/contracts/PaymentsSection";

export function ContractPaymentsTab() {
  const { contractId } = useParams({ from: "/app/contracts/$contractId/predpisy-a-platby" });
  const contractQuery = useContractDetail(contractId);

  if (contractQuery.isPending) {
    return <p className="text-sm text-slate-500">Načítáme platby…</p>;
  }

  if (contractQuery.isError) {
    return (
      <Alert tone="warning" title="Platby se nepodařilo načíst.">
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
      <AccountSummarySection contractId={contractId} currencyCode={contract.currencyCode} />
      <PaymentsSection
        contractId={contractId}
        currencyCode={contract.currencyCode}
        canRecord={contract.status !== "cancelled"}
      />
    </div>
  );
}
