import { useEffect, useRef, useState } from "react";
import type { FormEvent } from "react";

import { useProperties } from "@/api/useProperties";
import { usePropertyDetail } from "@/api/usePropertyDetail";
import { Alert } from "@/components/ui/Alert";
import { Button } from "@/components/ui/Button";
import { SelectInput } from "@/components/ui/SelectInput";
import type { UnitStepValues } from "@/components/contracts/wizard/contractWizardModel";

export function StepContractUnit({
  defaultValues,
  onNext,
  onCancel,
}: {
  defaultValues: UnitStepValues;
  onNext: (values: UnitStepValues) => void;
  onCancel: () => void;
}) {
  const headingRef = useRef<HTMLHeadingElement>(null);
  const propertiesQuery = useProperties();
  const [propertyId, setPropertyId] = useState(defaultValues.propertyId);
  const [unitId, setUnitId] = useState(defaultValues.unitId);
  const [error, setError] = useState<string | null>(null);
  const propertyDetailQuery = usePropertyDetail(propertyId || undefined);

  useEffect(() => {
    headingRef.current?.focus();
  }, []);

  // Only an active property can host a new contract — the properties list
  // endpoint returns archived ones too (see PropertiesListPage), unlike the
  // property-detail endpoint's nested `units`, which are always active by
  // construction (see db::units::list_active_for_property).
  const activeProperties = (propertiesQuery.data?.properties ?? []).filter(
    (property) => property.status === "active",
  );
  const units = propertyDetailQuery.data?.units ?? [];

  function handleSubmit(event: FormEvent) {
    event.preventDefault();
    const property = activeProperties.find((p) => p.id === propertyId);
    const unit = units.find((u) => u.id === unitId);
    if (!property || !unit) {
      setError("Vyberte prosím nemovitost a jednotku.");
      return;
    }
    setError(null);
    onNext({ propertyId, unitId, propertyName: property.name, unitName: unit.name });
  }

  return (
    <form onSubmit={handleSubmit} className="flex flex-col gap-6">
      <div>
        <h2 ref={headingRef} tabIndex={-1} className="text-lg font-semibold text-slate-900 outline-none">
          Jednotka
        </h2>
        <p className="mt-1 text-sm text-slate-600">
          Vyberte nemovitost a jednotku, ke které se nájemní smlouva vztahuje.
        </p>
      </div>

      {error ? <Alert tone="warning">{error}</Alert> : null}

      <fieldset className="flex flex-col gap-4">
        <legend className="sr-only">Výběr jednotky</legend>
        <SelectInput
          label="Nemovitost"
          value={propertyId}
          onChange={(event) => {
            setPropertyId(event.target.value);
            setUnitId("");
          }}
        >
          <option value="">Vyberte nemovitost…</option>
          {activeProperties.map((property) => (
            <option key={property.id} value={property.id}>
              {property.name}
            </option>
          ))}
        </SelectInput>
        <SelectInput
          label="Jednotka"
          value={unitId}
          disabled={!propertyId}
          onChange={(event) => setUnitId(event.target.value)}
        >
          <option value="">{propertyId ? "Vyberte jednotku…" : "Nejprve vyberte nemovitost"}</option>
          {units.map((unit) => (
            <option key={unit.id} value={unit.id}>
              {unit.name}
            </option>
          ))}
        </SelectInput>
      </fieldset>

      <div className="flex justify-between gap-3">
        <Button type="button" variant="ghost" onClick={onCancel}>
          Zrušit
        </Button>
        <Button type="submit">Pokračovat</Button>
      </div>
    </form>
  );
}
