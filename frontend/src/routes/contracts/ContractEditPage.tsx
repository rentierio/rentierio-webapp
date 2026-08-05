import { useState } from "react";

import { Link, useNavigate, useParams } from "@tanstack/react-router";

import type { ContractSummary } from "@/api/rentalContracts";
import { ApiRequestError } from "@/api/http";
import { useContractDetail } from "@/api/useContractDetail";
import { useUpdateContract } from "@/api/useUpdateContract";
import { Alert } from "@/components/ui/Alert";
import { PageHeading } from "@/components/ui/PageHeading";
import { ContractTermsForm } from "@/components/contracts/ContractTermsForm";
import { toContractInput, toContractTermsDraft } from "@/components/contracts/contractTermsModel";
import type { ContractTermsDraft } from "@/components/contracts/contractTermsModel";

export function ContractEditPage() {
  const { contractId } = useParams({ from: "/app/contracts/$contractId/edit" });
  const contractQuery = useContractDetail(contractId);

  if (contractQuery.isPending) {
    return <p className="text-sm text-slate-500">Načítáme smlouvu…</p>;
  }

  if (contractQuery.isError) {
    return (
      <Alert tone="warning" title="Tato smlouva nebyla nalezena.">
        <Link to="/app/contracts" className="font-medium underline">
          Zpět na seznam smluv
        </Link>
      </Alert>
    );
  }

  if (contractQuery.data.status !== "confirmed") {
    return (
      <Alert tone="warning" title="Zrušenou nebo ukončenou smlouvu nelze upravovat.">
        <Link
          to="/app/contracts/$contractId"
          params={{ contractId }}
          className="font-medium underline"
        >
          Zpět na detail smlouvy
        </Link>
      </Alert>
    );
  }

  return <EditContractForm contract={contractQuery.data} />;
}

function EditContractForm({ contract }: { contract: ContractSummary }) {
  const navigate = useNavigate();
  const updateContract = useUpdateContract(contract.id);
  const [submitError, setSubmitError] = useState<string | null>(null);

  async function handleSubmit(values: ContractTermsDraft) {
    setSubmitError(null);
    try {
      await updateContract.mutateAsync(toContractInput(contract.unitId, contract.currencyCode, values));
      void navigate({ to: "/app/contracts/$contractId", params: { contractId: contract.id } });
    } catch (error) {
      if (error instanceof ApiRequestError && error.code === "contract_period_conflict") {
        setSubmitError("Zvolené období se překrývá s jinou smlouvou na této jednotce.");
      } else if (error instanceof ApiRequestError && error.code === "invalid_contract_transition") {
        setSubmitError("Tuto smlouvu již nelze upravit — její stav se mezitím změnil.");
      } else if (error instanceof ApiRequestError && error.code === "unit_archived") {
        setSubmitError("Jednotka byla mezitím archivována, smlouvu nelze upravit.");
      } else if (error instanceof ApiRequestError && error.code === "property_archived") {
        setSubmitError("Nemovitost byla mezitím archivována, smlouvu nelze upravit.");
      } else if (error instanceof ApiRequestError && error.code === "validation_failed") {
        // `field.message` is English (meant for logs, see http.ts's doc
        // comment) — the frontend's own zod schema already catches every
        // case the backend would reject here, so reaching this branch at
        // all is expected to be rare; a generic Czech message is enough.
        setSubmitError("Zkontrolujte prosím zadané údaje.");
      } else {
        setSubmitError("Změny se nepodařilo uložit.");
      }
    }
  }

  return (
    <div className="mx-auto flex max-w-2xl flex-col gap-6">
      <PageHeading
        title="Upravit smlouvu"
        description={`${contract.propertyName} · ${contract.unitName}`}
      />
      <ContractTermsForm
        defaultValues={toContractTermsDraft(contract)}
        onSubmit={(values) => void handleSubmit(values)}
        isSubmitting={updateContract.isPending}
        submitError={submitError}
        onCancel={() =>
          void navigate({ to: "/app/contracts/$contractId", params: { contractId: contract.id } })
        }
      />
    </div>
  );
}
