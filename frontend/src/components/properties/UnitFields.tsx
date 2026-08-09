import type { UseFormRegisterReturn } from "react-hook-form";

import { cn } from "@/lib/cn";
import { SelectInput } from "@/components/ui/SelectInput";
import { TextareaInput } from "@/components/ui/TextareaInput";
import { TextInput } from "@/components/ui/TextInput";
import { FLOOR_SHORTCUTS, UNIT_TYPE_OPTIONS } from "@/components/properties/unitOptions";
import type { UnitDraft } from "@/components/properties/wizard/wizardModel";

/**
 * The single-unit field set (name, unit number, type, disposition, floor,
 * area, note, plus the floor-shortcut buttons) shared by the add/edit unit
 * pages (`UnitForm.tsx`) and the wizard's per-unit configuration
 * (`wizard/StepUnits.tsx`) — factored out so a field addition, rename, or
 * relabel only has to happen once. Stays agnostic to whether the caller's
 * react-hook-form instance is keyed on a single `UnitDraft` or on
 * `{ units: UnitDraft[] }`: callers supply plain binder functions instead
 * of a `control`/`register` this component would have to know how to
 * address at the right path.
 */
export function UnitFields({
  bind,
  fieldError,
  onFloorShortcut,
  currentFloor,
}: {
  bind: (field: keyof UnitDraft) => UseFormRegisterReturn;
  fieldError: (field: keyof UnitDraft) => string | undefined;
  onFloorShortcut: (floorNumber: number, floorLabel: string) => void;
  /** The form's current `floorNumber`/`floorLabel` values, so the matching
   * shortcut button (if any) can render as visibly selected — optional
   * since the wizard's per-unit array form doesn't watch these fields. */
  currentFloor?: { floorNumber: string; floorLabel: string };
}) {
  return (
    <>
      <div className="grid gap-4 sm:grid-cols-2">
        <TextInput
          label="Název jednotky"
          hint={fieldError("name")}
          aria-invalid={fieldError("name") ? true : undefined}
          {...bind("name")}
        />
        <TextInput
          label="Označení jednotky (nepovinné)"
          hint={fieldError("unitNumber")}
          {...bind("unitNumber")}
        />
        <SelectInput label="Typ jednotky" {...bind("unitType")}>
          {UNIT_TYPE_OPTIONS.map((option) => (
            <option key={option.value} value={option.value}>
              {option.label}
            </option>
          ))}
        </SelectInput>
        <TextInput
          label="Dispozice (nepovinné)"
          placeholder="2+kk"
          hint={fieldError("disposition")}
          {...bind("disposition")}
        />
        <TextInput
          label="Číslo patra (nepovinné)"
          inputMode="numeric"
          hint={fieldError("floorNumber")}
          aria-invalid={fieldError("floorNumber") ? true : undefined}
          {...bind("floorNumber")}
        />
        <TextInput
          label="Popis patra (nepovinné)"
          placeholder="Přízemí"
          hint={fieldError("floorLabel")}
          {...bind("floorLabel")}
        />
        <TextInput
          label="Plocha v m² (nepovinné)"
          inputMode="decimal"
          hint={fieldError("areaM2")}
          aria-invalid={fieldError("areaM2") ? true : undefined}
          {...bind("areaM2")}
        />
        <TextareaInput
          label="Poznámka (nepovinné)"
          className="sm:col-span-2"
          hint={fieldError("note")}
          {...bind("note")}
        />
      </div>

      <div className="flex flex-wrap gap-2">
        <span className="text-xs font-medium text-slate-500">Zkratky patra:</span>
        {FLOOR_SHORTCUTS.map((shortcut) => {
          const isActive =
            currentFloor !== undefined &&
            currentFloor.floorNumber === String(shortcut.floorNumber) &&
            currentFloor.floorLabel === shortcut.floorLabel;
          return (
            <button
              key={shortcut.label}
              type="button"
              className={cn(
                "rounded-full border px-2.5 py-1 text-xs",
                isActive
                  ? "border-brand-600 bg-brand-50 text-brand-700"
                  : "border-slate-300 text-slate-700 hover:bg-slate-50",
              )}
              onClick={() => onFloorShortcut(shortcut.floorNumber, shortcut.floorLabel)}
            >
              {shortcut.label}
            </button>
          );
        })}
      </div>
    </>
  );
}
