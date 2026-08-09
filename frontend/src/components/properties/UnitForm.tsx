import { zodResolver } from "@hookform/resolvers/zod";
import { useForm, useWatch } from "react-hook-form";

import { Alert } from "@/components/ui/Alert";
import { Button } from "@/components/ui/Button";
import { UnitFields } from "@/components/properties/UnitFields";
import type { UnitDraft } from "@/components/properties/wizard/wizardModel";
import { unitDraftSchema } from "@/components/properties/wizard/wizardSchemas";

/** A single unit's form, shared by the add-unit and edit-unit pages. The
 * property wizard's unit-configuration step has its own array-based form
 * (see wizard/StepUnits.tsx) since it edits several units at once — this
 * component is for editing exactly one. */
export function UnitForm({
  defaultValues,
  onSubmit,
  isSubmitting,
  submitLabel,
  submittingLabel,
  submitError,
  onCancel,
}: {
  defaultValues: UnitDraft;
  onSubmit: (values: UnitDraft) => void;
  isSubmitting: boolean;
  submitLabel: string;
  submittingLabel: string;
  submitError: string | null;
  onCancel: () => void;
}) {
  const {
    register,
    handleSubmit,
    setValue,
    control,
    formState: { errors },
  } = useForm<UnitDraft>({
    resolver: zodResolver(unitDraftSchema),
    defaultValues,
  });
  const floorNumber = useWatch({ control, name: "floorNumber" });
  const floorLabel = useWatch({ control, name: "floorLabel" });

  return (
    <form onSubmit={(event) => void handleSubmit(onSubmit)(event)} noValidate className="flex flex-col gap-6">
      {submitError ? <Alert tone="warning">{submitError}</Alert> : null}

      <fieldset className="flex flex-col gap-6">
        <legend className="sr-only">Údaje jednotky</legend>
        <UnitFields
          bind={(field) => register(field)}
          fieldError={(field) => errors[field]?.message}
          currentFloor={{ floorNumber, floorLabel }}
          onFloorShortcut={(floorNumber, floorLabel) => {
            setValue("floorNumber", String(floorNumber));
            setValue("floorLabel", floorLabel);
          }}
        />
      </fieldset>

      <div className="flex justify-between gap-3">
        <Button type="button" variant="secondary" onClick={onCancel} disabled={isSubmitting}>
          Zrušit
        </Button>
        <Button type="submit" disabled={isSubmitting}>
          {isSubmitting ? submittingLabel : submitLabel}
        </Button>
      </div>
    </form>
  );
}
