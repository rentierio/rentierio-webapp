import { useEffect, useRef } from "react";

import { Alert } from "@/components/ui/Alert";
import { Button } from "@/components/ui/Button";
import { Card } from "@/components/ui/Card";
import { formatFloor, UNIT_TYPE_LABELS } from "@/components/properties/unitOptions";
import type {
  AddressValues,
  BasicInfoValues,
  UnitDraft,
} from "@/components/properties/wizard/wizardModel";
import { formatAddressPreview, sortUnitsForDisplay } from "@/components/properties/wizard/wizardModel";

export function StepReview({
  basicInfo,
  address,
  units,
  isSubmitting,
  submitErrorMessage,
  onEditStep,
  onBack,
  onSubmit,
}: {
  basicInfo: BasicInfoValues;
  address: AddressValues;
  units: UnitDraft[];
  isSubmitting: boolean;
  submitErrorMessage: string | null;
  onEditStep: (step: 0 | 1 | 3) => void;
  onBack: () => void;
  onSubmit: () => void;
}) {
  const headingRef = useRef<HTMLHeadingElement>(null);

  useEffect(() => {
    headingRef.current?.focus();
  }, []);

  const sortedUnits = sortUnitsForDisplay(units);

  return (
    <div className="flex flex-col gap-6">
      <div>
        <h2
          ref={headingRef}
          tabIndex={-1}
          className="text-lg font-semibold text-slate-900 outline-none"
        >
          Kontrola a uložení
        </h2>
        <p className="mt-1 text-sm text-slate-600">
          Zkontrolujte údaje. Uložením se nemovitost i všechny uvedené jednotky vytvoří najednou.
        </p>
      </div>

      {submitErrorMessage ? (
        <Alert tone="warning" title="Uložení se nezdařilo">
          {submitErrorMessage}
        </Alert>
      ) : null}

      <Card>
        <div className="flex items-start justify-between gap-4">
          <div>
            <p className="text-sm text-slate-500">Interní název</p>
            <p className="text-base font-semibold text-slate-900">{basicInfo.name}</p>
          </div>
          <Button
            type="button"
            variant="ghost"
            aria-label="Upravit základní informace"
            onClick={() => onEditStep(0)}
          >
            Upravit
          </Button>
        </div>
        {basicInfo.note ? (
          <p className="mt-2 text-sm text-slate-600">{basicInfo.note}</p>
        ) : null}
      </Card>

      <Card>
        <div className="flex items-start justify-between gap-4">
          <div>
            <p className="text-sm text-slate-500">Adresa</p>
            <p className="text-base text-slate-900">{formatAddressPreview(address)}</p>
          </div>
          <Button
            type="button"
            variant="ghost"
            aria-label="Upravit adresu"
            onClick={() => onEditStep(1)}
          >
            Upravit
          </Button>
        </div>
      </Card>

      <Card>
        <div className="flex items-start justify-between gap-4">
          <div>
            <p className="text-sm text-slate-500">
              {units.length === 0 ? "Žádné jednotky" : `Jednotky (${units.length})`}
            </p>
          </div>
          <Button
            type="button"
            variant="ghost"
            aria-label="Upravit jednotky"
            onClick={() => onEditStep(3)}
          >
            Upravit
          </Button>
        </div>
        {sortedUnits.length > 0 ? (
          <ul className="mt-3 flex flex-col gap-2">
            {sortedUnits.map((unit, index) => {
              const floor = formatFloor(
                unit.floorNumber.trim() === "" ? null : Number.parseInt(unit.floorNumber, 10),
                unit.floorLabel || null,
              );
              return (
                <li
                  key={`${unit.name}-${index}`}
                  className="rounded-md border border-slate-200 px-3 py-2 text-sm"
                >
                  <span className="font-medium text-slate-900">{unit.name}</span>{" "}
                  <span className="text-slate-500">
                    · {UNIT_TYPE_LABELS[unit.unitType]}
                    {floor ? ` · ${floor}` : ""}
                    {unit.disposition ? ` · ${unit.disposition}` : ""}
                  </span>
                </li>
              );
            })}
          </ul>
        ) : (
          <p className="mt-2 text-sm text-slate-500">
            Jednotky doplníte později z detailu nemovitosti.
          </p>
        )}
      </Card>

      <div className="flex justify-between gap-3">
        <Button type="button" variant="secondary" onClick={onBack} disabled={isSubmitting}>
          Zpět
        </Button>
        <Button type="button" onClick={onSubmit} disabled={isSubmitting}>
          {isSubmitting ? "Ukládáme…" : "Uložit nemovitost"}
        </Button>
      </div>
    </div>
  );
}
