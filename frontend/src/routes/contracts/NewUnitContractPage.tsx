import { Link, useNavigate, useParams } from "@tanstack/react-router";

import { useUnit } from "@/api/useUnit";
import { usePropertyDetail } from "@/api/usePropertyDetail";
import { Alert } from "@/components/ui/Alert";
import { ContractWizard } from "@/components/contracts/wizard/ContractWizard";

/** The contract wizard pre-scoped to a single unit — reached from that
 * unit's detail page ("Sjednat smlouvu"). The unit step still exists (see
 * `ContractWizard`'s doc comment) but starts pre-filled and the wizard
 * opens straight on the tenants step. */
export function NewUnitContractPage() {
  const { unitId } = useParams({ from: "/app/units/$unitId/contracts/new" });
  const navigate = useNavigate();
  const unitQuery = useUnit(unitId);
  const propertyQuery = usePropertyDetail(unitQuery.data?.propertyId);

  if (unitQuery.isPending || (unitQuery.isSuccess && propertyQuery.isPending)) {
    return <p className="text-sm text-slate-500">Načítáme jednotku…</p>;
  }

  if (unitQuery.isError || !unitQuery.data || propertyQuery.isError || !propertyQuery.data) {
    return (
      <Alert tone="warning" title="Tato jednotka nebyla nalezena.">
        <Link to="/app/properties" className="font-medium underline">
          Zpět na seznam nemovitostí
        </Link>
      </Alert>
    );
  }

  const unit = unitQuery.data;
  const property = propertyQuery.data;

  if (unit.status !== "active" || property.status !== "active") {
    return (
      <Alert tone="warning" title="K archivované jednotce nelze sjednat novou smlouvu.">
        <Link to="/app/units/$unitId" params={{ unitId }} className="font-medium underline">
          Zpět na detail jednotky
        </Link>
      </Alert>
    );
  }

  return (
    <ContractWizard
      fixedUnit={{
        propertyId: property.id,
        unitId: unit.id,
        propertyName: property.name,
        unitName: unit.name,
      }}
      onCancel={() => void navigate({ to: "/app/units/$unitId", params: { unitId } })}
      onCreated={(created) =>
        void navigate({ to: "/app/contracts/$contractId", params: { contractId: created.id } })
      }
    />
  );
}
