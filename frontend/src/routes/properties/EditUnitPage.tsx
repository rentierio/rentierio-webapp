import { useState } from "react";

import { Link, useNavigate, useParams } from "@tanstack/react-router";

import type { UnitSummary } from "@/api/properties";
import { ApiRequestError } from "@/api/properties";
import { useUnit } from "@/api/useUnit";
import { useUpdateUnit } from "@/api/useUpdateUnit";
import { Alert } from "@/components/ui/Alert";
import { PageHeading } from "@/components/ui/PageHeading";
import { UnitForm } from "@/components/properties/UnitForm";
import type { UnitDraft } from "@/components/properties/wizard/wizardModel";
import { toUnitDraft, toUnitInput } from "@/components/properties/wizard/wizardModel";

export function EditUnitPage() {
  const { unitId } = useParams({ from: "/app/units/$unitId/edit" });
  const unitQuery = useUnit(unitId);

  if (unitQuery.isPending) {
    return <p className="text-sm text-slate-500">Načítáme jednotku…</p>;
  }

  if (unitQuery.isError) {
    return (
      <Alert tone="warning" title="Tato jednotka nebyla nalezena.">
        <Link to="/app/properties" className="font-medium underline">
          Zpět na seznam nemovitostí
        </Link>
      </Alert>
    );
  }

  if (unitQuery.data.status !== "active") {
    return (
      <Alert tone="warning" title="Archivovanou jednotku nelze upravovat.">
        <Link
          to="/app/properties/$propertyId"
          params={{ propertyId: unitQuery.data.propertyId }}
          className="font-medium underline"
        >
          Zpět na detail nemovitosti
        </Link>
      </Alert>
    );
  }

  return <EditUnitForm unit={unitQuery.data} />;
}

function EditUnitForm({ unit }: { unit: UnitSummary }) {
  const navigate = useNavigate();
  const updateUnit = useUpdateUnit(unit.id);
  const [submitError, setSubmitError] = useState<string | null>(null);

  async function handleSubmit(values: UnitDraft) {
    setSubmitError(null);
    try {
      await updateUnit.mutateAsync(toUnitInput(values));
      void navigate({
        to: "/app/properties/$propertyId",
        params: { propertyId: unit.propertyId },
      });
    } catch (error) {
      setSubmitError(
        error instanceof ApiRequestError && error.code === "duplicate_unit_name"
          ? "Název jednotky se v této nemovitosti již používá."
          : "Změny se nepodařilo uložit.",
      );
    }
  }

  return (
    <div className="mx-auto flex max-w-2xl flex-col gap-6">
      <PageHeading title="Upravit jednotku" description={unit.name} />
      <UnitForm
        defaultValues={toUnitDraft(unit)}
        onSubmit={(values) => void handleSubmit(values)}
        isSubmitting={updateUnit.isPending}
        submitLabel="Uložit změny"
        submittingLabel="Ukládáme…"
        submitError={submitError}
        onCancel={() =>
          void navigate({
            to: "/app/properties/$propertyId",
            params: { propertyId: unit.propertyId },
          })
        }
      />
    </div>
  );
}
