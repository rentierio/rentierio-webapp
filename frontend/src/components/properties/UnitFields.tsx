import type { UseFormRegisterReturn } from "react-hook-form";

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
}: {
  bind: (field: keyof UnitDraft) => UseFormRegisterReturn;
  fieldError: (field: keyof UnitDraft) => string | undefined;
  onFloorShortcut: (floorNumber: number, floorLabel: string) => void;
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
        {FLOOR_SHORTCUTS.map((shortcut) => (
          <button
            key={shortcut.label}
            type="button"
            className="rounded-full border border-slate-300 px-2.5 py-1 text-xs text-slate-700 hover:bg-slate-50"
            onClick={() => onFloorShortcut(shortcut.floorNumber, shortcut.floorLabel)}
          >
            {shortcut.label}
          </button>
        ))}
      </div>
    </>
  );
}
