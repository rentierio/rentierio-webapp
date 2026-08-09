import { useState } from "react";

import type { UnitSummary } from "@/api/properties";
import { ApiRequestError } from "@/api/properties";
import { useCreateUnit } from "@/api/useCreateUnit";
import { useUpdateUnit } from "@/api/useUpdateUnit";
import { Dialog } from "@/components/ui/Dialog";
import { UnitForm } from "@/components/properties/UnitForm";
import { DEFAULT_UNIT_TYPE } from "@/components/properties/unitOptions";
import type { UnitDraft } from "@/components/properties/wizard/wizardModel";
import { toUnitDraft, toUnitInput } from "@/components/properties/wizard/wizardModel";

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

/**
 * The add/edit-unit form, shown as a dialog over `PropertyDetailPage`
 * (`?editUnit=<unitId>` or `?addUnit=1` — see `router.tsx`) instead of the
 * standalone pages it replaced. The caller only ever mounts this while it
 * should be open (see `PropertyDetailPage.tsx`), so closing is always a
 * full unmount — no separate `open` prop to thread through.
 */
export function UnitEditDialog({
  onClose,
  onSaved,
  propertyId,
  propertyName,
  unit,
}: {
  onClose: () => void;
  onSaved: () => void;
  propertyId: string;
  propertyName: string;
  /** `null` means "add a new unit"; a unit summary means "edit this one". */
  unit: UnitSummary | null;
}) {
  const isEditing = unit !== null;
  const createUnit = useCreateUnit(propertyId);
  const updateUnit = useUpdateUnit(unit?.id ?? "");
  const mutation = isEditing ? updateUnit : createUnit;
  const [submitError, setSubmitError] = useState<string | null>(null);

  async function handleSubmit(values: UnitDraft) {
    setSubmitError(null);
    try {
      if (isEditing) {
        await updateUnit.mutateAsync(toUnitInput(values));
      } else {
        await createUnit.mutateAsync(toUnitInput(values));
      }
      onSaved();
    } catch (error) {
      setSubmitError(
        error instanceof ApiRequestError && error.code === "duplicate_unit_name"
          ? "Název jednotky se v této nemovitosti již používá."
          : isEditing
            ? "Změny se nepodařilo uložit."
            : "Jednotku se nepodařilo uložit.",
      );
    }
  }

  return (
    <Dialog
      open
      onClose={onClose}
      title={isEditing ? "Upravit jednotku" : "Přidat jednotku"}
      className="max-w-[560px]"
    >
      <p className="mb-4 text-sm text-slate-500">
        {propertyName}
        {isEditing ? ` · ${unit.name}` : ""}
      </p>
      <UnitForm
        defaultValues={isEditing ? toUnitDraft(unit) : BLANK_UNIT}
        onSubmit={(values) => void handleSubmit(values)}
        isSubmitting={mutation.isPending}
        submitLabel={isEditing ? "Uložit změny" : "Přidat jednotku"}
        submittingLabel="Ukládáme…"
        submitError={submitError}
        onCancel={onClose}
      />
    </Dialog>
  );
}
