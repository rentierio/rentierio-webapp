import { zodResolver } from "@hookform/resolvers/zod";
import { useForm } from "react-hook-form";

import { Alert } from "@/components/ui/Alert";
import { Button } from "@/components/ui/Button";
import { SelectInput } from "@/components/ui/SelectInput";
import { TextareaInput } from "@/components/ui/TextareaInput";
import { TextInput } from "@/components/ui/TextInput";
import { FLOOR_SHORTCUTS, UNIT_TYPE_OPTIONS } from "@/components/properties/unitOptions";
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
    formState: { errors },
  } = useForm<UnitDraft>({
    resolver: zodResolver(unitDraftSchema),
    defaultValues,
  });

  return (
    <form onSubmit={(event) => void handleSubmit(onSubmit)(event)} noValidate className="flex flex-col gap-6">
      {submitError ? <Alert tone="warning">{submitError}</Alert> : null}

      <fieldset className="grid gap-4 sm:grid-cols-2">
        <legend className="sr-only">Údaje jednotky</legend>
        <TextInput
          label="Název jednotky"
          hint={errors.name?.message}
          aria-invalid={errors.name ? true : undefined}
          {...register("name")}
        />
        <TextInput
          label="Označení jednotky (nepovinné)"
          hint={errors.unitNumber?.message}
          {...register("unitNumber")}
        />
        <SelectInput label="Typ jednotky" {...register("unitType")}>
          {UNIT_TYPE_OPTIONS.map((option) => (
            <option key={option.value} value={option.value}>
              {option.label}
            </option>
          ))}
        </SelectInput>
        <TextInput
          label="Dispozice (nepovinné)"
          placeholder="2+kk"
          hint={errors.disposition?.message}
          {...register("disposition")}
        />
        <TextInput
          label="Číslo patra (nepovinné)"
          inputMode="numeric"
          hint={errors.floorNumber?.message}
          aria-invalid={errors.floorNumber ? true : undefined}
          {...register("floorNumber")}
        />
        <TextInput
          label="Popis patra (nepovinné)"
          placeholder="Přízemí"
          hint={errors.floorLabel?.message}
          {...register("floorLabel")}
        />
        <TextInput
          label="Plocha v m² (nepovinné)"
          inputMode="decimal"
          hint={errors.areaM2?.message}
          aria-invalid={errors.areaM2 ? true : undefined}
          {...register("areaM2")}
        />
        <TextareaInput
          label="Poznámka (nepovinné)"
          className="sm:col-span-2"
          hint={errors.note?.message}
          {...register("note")}
        />
      </fieldset>

      <div className="flex flex-wrap gap-2">
        <span className="text-xs font-medium text-slate-500">Zkratky patra:</span>
        {FLOOR_SHORTCUTS.map((shortcut) => (
          <button
            key={shortcut.label}
            type="button"
            className="rounded-full border border-slate-300 px-2.5 py-1 text-xs text-slate-700 hover:bg-slate-50"
            onClick={() => {
              setValue("floorNumber", String(shortcut.floorNumber));
              setValue("floorLabel", shortcut.floorLabel);
            }}
          >
            {shortcut.label}
          </button>
        ))}
      </div>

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
