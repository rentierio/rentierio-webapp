import { useEffect, useRef } from "react";

import { zodResolver } from "@hookform/resolvers/zod";
import { useFieldArray, useForm, useWatch } from "react-hook-form";

import { usePeople } from "@/api/usePeople";
import { Alert } from "@/components/ui/Alert";
import { Button } from "@/components/ui/Button";
import { EmptyState } from "@/components/ui/EmptyState";
import { SelectInput } from "@/components/ui/SelectInput";
import { PersonFields } from "@/components/people/PersonFields";
import { personDisplayName } from "@/components/people/personOptions";
import type { TenantFormRow } from "@/components/contracts/wizard/contractWizardModel";
import { blankTenantFormRow } from "@/components/contracts/wizard/contractWizardModel";
import { tenantsStepSchema } from "@/components/contracts/wizard/contractWizardSchemas";

export function StepContractTenants({
  defaultValues,
  onNext,
  onBack,
}: {
  defaultValues: TenantFormRow[];
  onNext: (tenants: TenantFormRow[]) => void;
  onBack: (tenants: TenantFormRow[]) => void;
}) {
  const headingRef = useRef<HTMLHeadingElement>(null);
  const peopleQuery = usePeople("active");
  const {
    control,
    register,
    handleSubmit,
    getValues,
    setValue,
    formState: { errors },
  } = useForm<{ tenants: TenantFormRow[] }>({
    resolver: zodResolver(tenantsStepSchema),
    defaultValues: { tenants: defaultValues },
  });
  const { fields, append, remove } = useFieldArray({ control, name: "tenants" });
  const watchedTenants = useWatch({ control, name: "tenants" });

  useEffect(() => {
    headingRef.current?.focus();
  }, []);

  function setPrimary(index: number) {
    fields.forEach((_, i) => setValue(`tenants.${i}.isPrimaryContact`, i === index));
  }

  // Only the `type` discriminant changes here — `personId` and `person`
  // are both left as-is regardless of which side is now active, so
  // switching back and forth (e.g. by accident) never discards what the
  // user already typed into the side that's temporarily not shown. Only
  // the currently-relevant field is ever read at submission time (see
  // `formRowsToTenantDrafts`), so keeping the other one around is safe.
  function switchType(index: number, type: TenantFormRow["type"]) {
    setValue(`tenants.${index}.type`, type);
  }

  const activePeople = peopleQuery.data?.people ?? [];

  return (
    <form
      onSubmit={handleSubmit((values) => onNext(values.tenants))}
      noValidate
      className="flex flex-col gap-6"
    >
      <div>
        <h2 ref={headingRef} tabIndex={-1} className="text-lg font-semibold text-slate-900 outline-none">
          Nájemníci
        </h2>
        <p className="mt-1 text-sm text-slate-600">
          Přidejte alespoň jednoho nájemníka. Vyberte existující osobu, nebo založte novou přímo
          zde. Jedna osoba musí být označena jako hlavní kontakt.
        </p>
      </div>

      {errors.tenants?.root?.message ? (
        <Alert tone="warning">{errors.tenants.root.message}</Alert>
      ) : null}

      {fields.length === 0 ? (
        <EmptyState
          title="Zatím žádní nájemníci"
          description="Přidejte alespoň jednoho nájemníka pro pokračování."
        />
      ) : (
        <ol className="flex flex-col gap-4">
          {fields.map((field, index) => {
            const tenant = watchedTenants[index] ?? field;
            const tenantErrors = errors.tenants?.[index];
            return (
              <li key={field.id}>
                <fieldset className="rounded-lg border border-slate-200 p-4">
                  <legend className="px-1 text-sm font-semibold text-slate-900">
                    Nájemník {index + 1}
                  </legend>

                  <div className="mt-2 flex flex-col gap-4">
                    <div className="flex flex-wrap items-center gap-4">
                      <label className="flex items-center gap-2 text-sm text-slate-800">
                        <input
                          type="radio"
                          name={`tenant-${field.id}-source`}
                          checked={tenant.type === "existing"}
                          onChange={() => switchType(index, "existing")}
                        />
                        Existující osoba
                      </label>
                      <label className="flex items-center gap-2 text-sm text-slate-800">
                        <input
                          type="radio"
                          name={`tenant-${field.id}-source`}
                          checked={tenant.type === "new"}
                          onChange={() => switchType(index, "new")}
                        />
                        Nová osoba
                      </label>
                      <label className="ml-auto flex items-center gap-2 text-sm text-slate-800">
                        <input
                          type="radio"
                          name="primary-contact"
                          checked={tenant.isPrimaryContact}
                          onChange={() => setPrimary(index)}
                        />
                        Hlavní kontakt
                      </label>
                    </div>

                    {tenant.type === "existing" ? (
                      <SelectInput
                        label="Osoba"
                        hint={tenantErrors?.personId?.message}
                        aria-invalid={tenantErrors?.personId ? true : undefined}
                        {...register(`tenants.${index}.personId`)}
                      >
                        <option value="">Vyberte osobu…</option>
                        {activePeople.map((person) => (
                          <option key={person.id} value={person.id}>
                            {personDisplayName(person)}
                          </option>
                        ))}
                      </SelectInput>
                    ) : (
                      <PersonFields
                        bind={(f) => register(`tenants.${index}.person.${f}`)}
                        fieldError={(f) => tenantErrors?.person?.[f]?.message}
                      />
                    )}

                    <div className="flex justify-end">
                      <Button
                        type="button"
                        variant="ghost"
                        aria-label={`Odebrat nájemníka ${index + 1}`}
                        onClick={() => remove(index)}
                      >
                        Odebrat nájemníka
                      </Button>
                    </div>
                  </div>
                </fieldset>
              </li>
            );
          })}
        </ol>
      )}

      <div>
        <Button
          type="button"
          variant="secondary"
          onClick={() => append(blankTenantFormRow(fields.length === 0))}
        >
          Přidat nájemníka
        </Button>
      </div>

      <div className="flex justify-between gap-3">
        <Button type="button" variant="secondary" onClick={() => onBack(getValues().tenants)}>
          Zpět
        </Button>
        <Button type="submit">Pokračovat</Button>
      </div>
    </form>
  );
}
