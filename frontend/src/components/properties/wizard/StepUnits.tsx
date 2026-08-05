import { useEffect, useRef } from "react";

import { zodResolver } from "@hookform/resolvers/zod";
import { useFieldArray, useForm } from "react-hook-form";

import { Button } from "@/components/ui/Button";
import { EmptyState } from "@/components/ui/EmptyState";
import { SelectInput } from "@/components/ui/SelectInput";
import { TextareaInput } from "@/components/ui/TextareaInput";
import { TextInput } from "@/components/ui/TextInput";
import { FLOOR_SHORTCUTS, UNIT_TYPE_OPTIONS } from "@/components/properties/unitOptions";
import {
  createDefaultUnit,
  MAX_WIZARD_UNIT_COUNT,
  nextDefaultUnitName,
  type UnitDraft,
} from "@/components/properties/wizard/wizardModel";
import { unitsStepSchema } from "@/components/properties/wizard/wizardSchemas";

export function StepUnits({
  defaultValues,
  onNext,
  onBack,
}: {
  defaultValues: UnitDraft[];
  onNext: (units: UnitDraft[]) => void;
  onBack: (units: UnitDraft[]) => void;
}) {
  const headingRef = useRef<HTMLHeadingElement>(null);
  const {
    register,
    control,
    handleSubmit,
    getValues,
    setValue,
    formState: { errors },
  } = useForm<{ units: UnitDraft[] }>({
    resolver: zodResolver(unitsStepSchema),
    defaultValues: { units: defaultValues },
  });
  const { fields, append, remove } = useFieldArray({ control, name: "units" });

  useEffect(() => {
    headingRef.current?.focus();
  }, []);

  return (
    <form
      onSubmit={handleSubmit((values) => onNext(values.units))}
      noValidate
      className="flex flex-col gap-6"
    >
      <div>
        <h2
          ref={headingRef}
          tabIndex={-1}
          className="text-lg font-semibold text-slate-900 outline-none"
        >
          Jednotky
        </h2>
        <p className="mt-1 text-sm text-slate-600">
          Upravte údaje jednotlivých jednotek. Každá jednotka může mít vlastní patro a typ.
        </p>
      </div>

      {fields.length === 0 ? (
        <EmptyState
          title="Zatím žádné jednotky"
          description="Přidejte alespoň jednu jednotku, nebo pokračujte bez jednotek a doplňte je později."
        />
      ) : (
        <ol className="flex flex-col gap-4">
          {fields.map((field, index) => (
            <li key={field.id}>
              <fieldset className="rounded-lg border border-slate-200 p-4">
                <legend className="px-1 text-sm font-semibold text-slate-900">
                  Jednotka {index + 1}
                </legend>

                <div className="mt-2 grid gap-4 sm:grid-cols-2">
                  <TextInput
                    label="Název jednotky"
                    hint={errors.units?.[index]?.name?.message}
                    aria-invalid={errors.units?.[index]?.name ? true : undefined}
                    {...register(`units.${index}.name`)}
                  />
                  <TextInput
                    label="Označení jednotky (nepovinné)"
                    hint={errors.units?.[index]?.unitNumber?.message}
                    {...register(`units.${index}.unitNumber`)}
                  />
                  <SelectInput label="Typ jednotky" {...register(`units.${index}.unitType`)}>
                    {UNIT_TYPE_OPTIONS.map((option) => (
                      <option key={option.value} value={option.value}>
                        {option.label}
                      </option>
                    ))}
                  </SelectInput>
                  <TextInput
                    label="Dispozice (nepovinné)"
                    placeholder="2+kk"
                    hint={errors.units?.[index]?.disposition?.message}
                    {...register(`units.${index}.disposition`)}
                  />
                  <TextInput
                    label="Číslo patra (nepovinné)"
                    inputMode="numeric"
                    hint={errors.units?.[index]?.floorNumber?.message}
                    aria-invalid={errors.units?.[index]?.floorNumber ? true : undefined}
                    {...register(`units.${index}.floorNumber`)}
                  />
                  <TextInput
                    label="Popis patra (nepovinné)"
                    placeholder="Přízemí"
                    hint={errors.units?.[index]?.floorLabel?.message}
                    {...register(`units.${index}.floorLabel`)}
                  />
                  <TextInput
                    label="Plocha v m² (nepovinné)"
                    inputMode="decimal"
                    hint={errors.units?.[index]?.areaM2?.message}
                    aria-invalid={errors.units?.[index]?.areaM2 ? true : undefined}
                    {...register(`units.${index}.areaM2`)}
                  />
                  <TextareaInput
                    label="Poznámka (nepovinné)"
                    className="sm:col-span-2"
                    hint={errors.units?.[index]?.note?.message}
                    {...register(`units.${index}.note`)}
                  />
                </div>

                <div className="mt-3 flex flex-wrap gap-2">
                  <span className="text-xs font-medium text-slate-500">Zkratky patra:</span>
                  {FLOOR_SHORTCUTS.map((shortcut) => (
                    <button
                      key={shortcut.label}
                      type="button"
                      className="rounded-full border border-slate-300 px-2.5 py-1 text-xs text-slate-700 hover:bg-slate-50"
                      onClick={() => {
                        setValue(`units.${index}.floorNumber`, String(shortcut.floorNumber));
                        setValue(`units.${index}.floorLabel`, shortcut.floorLabel);
                      }}
                    >
                      {shortcut.label}
                    </button>
                  ))}
                </div>

                <div className="mt-4 flex justify-end">
                  <Button
                    type="button"
                    variant="ghost"
                    aria-label={`Odebrat jednotku ${index + 1}`}
                    onClick={() => remove(index)}
                  >
                    Odebrat jednotku
                  </Button>
                </div>
              </fieldset>
            </li>
          ))}
        </ol>
      )}

      <div>
        <Button
          type="button"
          variant="secondary"
          disabled={fields.length >= MAX_WIZARD_UNIT_COUNT}
          onClick={() => {
            const existingNames = getValues("units").map((unit) => unit.name);
            append({
              ...createDefaultUnit(fields.length),
              name: nextDefaultUnitName(existingNames),
            });
          }}
        >
          Přidat jednotku
        </Button>
      </div>

      <div className="flex justify-between gap-3">
        <Button type="button" variant="secondary" onClick={() => onBack(getValues().units)}>
          Zpět
        </Button>
        <Button type="submit">Pokračovat</Button>
      </div>
    </form>
  );
}
