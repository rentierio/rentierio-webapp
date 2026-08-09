import { useEffect, useRef, useState } from "react";
import type { FormEvent } from "react";

import { Button } from "@/components/ui/Button";
import type { UnitCountValues } from "@/components/properties/wizard/wizardModel";
import { MAX_WIZARD_UNIT_COUNT } from "@/components/properties/wizard/wizardModel";

export function StepUnitCount({
  defaultValues,
  onNext,
  onBack,
}: {
  defaultValues: UnitCountValues;
  onNext: (values: UnitCountValues) => void;
  onBack: (values: UnitCountValues) => void;
}) {
  const headingRef = useRef<HTMLHeadingElement>(null);
  const [mode, setMode] = useState<UnitCountValues["mode"]>(defaultValues.mode);
  const [count, setCount] = useState<number>(defaultValues.count || 1);

  useEffect(() => {
    headingRef.current?.focus();
  }, []);

  function clamp(value: number): number {
    return Math.min(MAX_WIZARD_UNIT_COUNT, Math.max(0, value));
  }

  function handleSubmit(event: FormEvent) {
    event.preventDefault();
    onNext({ mode, count: mode === "later" ? 0 : clamp(count) });
  }

  return (
    <form onSubmit={handleSubmit} className="flex flex-col gap-6">
      <div>
        <h2
          ref={headingRef}
          tabIndex={-1}
          className="text-lg font-semibold text-slate-900 outline-none"
        >
          Počet jednotek
        </h2>
        <p className="mt-1 text-sm text-slate-600">
          Kolik rentabilních jednotek (bytů, pokojů, garáží, komerčních prostor, …) se v
          nemovitosti nachází? Počet jen připraví další krok — jednotky lze přidat i později.
        </p>
      </div>

      <fieldset className="flex flex-col gap-4">
        <legend className="sr-only">Počet jednotek</legend>

        <label className="flex items-center gap-2 text-sm text-slate-800">
          <input
            type="radio"
            name="unit-count-mode"
            checked={mode === "later"}
            onChange={() => setMode("later")}
          />
          Jednotky doplním později
        </label>

        <label className="flex items-center gap-2 text-sm text-slate-800">
          <input
            type="radio"
            name="unit-count-mode"
            checked={mode === "count"}
            onChange={() => setMode("count")}
          />
          Zadat počet jednotek
        </label>

        {mode === "count" ? (
          <div className="flex items-center gap-2 pl-6">
            <Button
              type="button"
              variant="secondary"
              aria-label="Ubrat jednotku"
              onClick={() => setCount((current) => clamp(current - 1))}
            >
              −
            </Button>
            <input
              type="number"
              inputMode="numeric"
              min={0}
              max={MAX_WIZARD_UNIT_COUNT}
              value={count}
              onChange={(event) => setCount(clamp(Number(event.target.value) || 0))}
              aria-label="Počet jednotek"
              className="w-20 rounded-md border border-slate-300 bg-white px-3 py-2 text-center text-sm text-slate-900"
            />
            <Button
              type="button"
              variant="secondary"
              aria-label="Přidat jednotku"
              onClick={() => setCount((current) => clamp(current + 1))}
            >
              +
            </Button>
          </div>
        ) : null}
      </fieldset>

      <div className="flex justify-between gap-3">
        <Button type="button" variant="secondary" onClick={() => onBack({ mode, count })}>
          Zpět
        </Button>
        <Button type="submit">Pokračovat</Button>
      </div>
    </form>
  );
}
