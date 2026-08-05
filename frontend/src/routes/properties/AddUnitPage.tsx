import { useState } from "react";

import { Link, useNavigate, useParams } from "@tanstack/react-router";

import { ApiRequestError } from "@/api/properties";
import { useCreateUnit } from "@/api/useCreateUnit";
import { usePropertyDetail } from "@/api/usePropertyDetail";
import { Alert } from "@/components/ui/Alert";
import { PageHeading } from "@/components/ui/PageHeading";
import { UnitForm } from "@/components/properties/UnitForm";
import { DEFAULT_UNIT_TYPE } from "@/components/properties/unitOptions";
import type { UnitDraft } from "@/components/properties/wizard/wizardModel";
import { toUnitInput } from "@/components/properties/wizard/wizardModel";

const BLANK_UNIT: UnitDraft = {
  name: "",
  unitNumber: "",
  unitType: DEFAULT_UNIT_TYPE,
  floorNumber: "",
  floorLabel: "",
  disposition: "",
  areaM2: "",
  note: "",
};

export function AddUnitPage() {
  const { propertyId } = useParams({ from: "/app/properties/$propertyId/units/new" });
  const navigate = useNavigate();
  const propertyQuery = usePropertyDetail(propertyId);
  const createUnit = useCreateUnit(propertyId);
  const [submitError, setSubmitError] = useState<string | null>(null);

  if (propertyQuery.isPending) {
    return <p className="text-sm text-slate-500">Načítáme nemovitost…</p>;
  }

  if (propertyQuery.isError) {
    return (
      <Alert tone="warning" title="Tato nemovitost nebyla nalezena.">
        <Link to="/app/properties" className="font-medium underline">
          Zpět na seznam nemovitostí
        </Link>
      </Alert>
    );
  }

  if (propertyQuery.data.status !== "active") {
    return (
      <Alert tone="warning" title="Archivovaná nemovitost nemůže získat nové jednotky.">
        <Link
          to="/app/properties/$propertyId"
          params={{ propertyId }}
          className="font-medium underline"
        >
          Zpět na detail nemovitosti
        </Link>
      </Alert>
    );
  }

  async function handleSubmit(values: UnitDraft) {
    setSubmitError(null);
    try {
      await createUnit.mutateAsync(toUnitInput(values));
      void navigate({ to: "/app/properties/$propertyId", params: { propertyId } });
    } catch (error) {
      setSubmitError(
        error instanceof ApiRequestError && error.code === "duplicate_unit_name"
          ? "Název jednotky se v této nemovitosti již používá."
          : "Jednotku se nepodařilo uložit.",
      );
    }
  }

  return (
    <div className="mx-auto flex max-w-2xl flex-col gap-6">
      <PageHeading title="Přidat jednotku" description={propertyQuery.data.name} />
      <UnitForm
        defaultValues={BLANK_UNIT}
        onSubmit={(values) => void handleSubmit(values)}
        isSubmitting={createUnit.isPending}
        submitLabel="Přidat jednotku"
        submittingLabel="Ukládáme…"
        submitError={submitError}
        onCancel={() => void navigate({ to: "/app/properties/$propertyId", params: { propertyId } })}
      />
    </div>
  );
}
