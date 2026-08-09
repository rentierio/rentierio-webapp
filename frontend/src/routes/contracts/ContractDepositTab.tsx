import { useParams } from "@tanstack/react-router";

import { useContractDetail } from "@/api/useContractDetail";
import { Alert } from "@/components/ui/Alert";
import { DepositLedgerSection } from "@/components/contracts/DepositLedgerSection";
import { utcTodayIsoDate } from "@/lib/date";

export function ContractDepositTab() {
  const { contractId } = useParams({ from: "/app/contracts/$contractId/kauce" });
  const contractQuery = useContractDetail(contractId);

  if (contractQuery.isPending) {
    return <p className="text-sm text-slate-500">Načítáme kauci…</p>;
  }

  if (contractQuery.isError) {
    return (
      <Alert tone="warning" title="Kauci se nepodařilo načíst.">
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
  const today = utcTodayIsoDate();
  const depositClosingEnd = contract.status === "terminated" ? contract.terminatedOn : contract.endsOn;
  const canCloseDeposit = depositClosingEnd !== null && depositClosingEnd < today;

  return (
    <DepositLedgerSection
      contractId={contractId}
      canRecord={contract.status !== "cancelled"}
      canClose={canCloseDeposit}
      closingEarliestDate={depositClosingEnd ?? today}
    />
  );
}
