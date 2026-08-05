import { useEffect, useRef } from "react";

import { zodResolver } from "@hookform/resolvers/zod";
import { useForm, useWatch } from "react-hook-form";

import { Button } from "@/components/ui/Button";
import { TextInput } from "@/components/ui/TextInput";
import type { PeriodStepValues } from "@/components/contracts/wizard/contractWizardModel";
import { periodStepSchema } from "@/components/contracts/wizard/contractWizardSchemas";

export function StepContractPeriod({
  defaultValues,
  onNext,
  onBack,
}: {
  defaultValues: PeriodStepValues;
  onNext: (values: PeriodStepValues) => void;
  onBack: (values: PeriodStepValues) => void;
}) {
  const headingRef = useRef<HTMLHeadingElement>(null);
  const {
    register,
    control,
    handleSubmit,
    getValues,
    formState: { errors },
  } = useForm<PeriodStepValues>({
    resolver: zodResolver(periodStepSchema),
    defaultValues,
  });
  const isIndefinite = useWatch({ control, name: "isIndefinite" });

  useEffect(() => {
    headingRef.current?.focus();
  }, []);

  return (
    <form onSubmit={handleSubmit(onNext)} noValidate className="flex flex-col gap-6">
      <div>
        <h2 ref={headingRef} tabIndex={-1} className="text-lg font-semibold text-slate-900 outline-none">
          Doba nájmu
        </h2>
        <p className="mt-1 text-sm text-slate-600">
          „Datum ukončení“ je poslední den nájmu včetně — smlouva navazující bez mezery může začít
          hned následující den. Smlouvu lze sjednat i na dobu neurčitou.
        </p>
      </div>

      <fieldset className="flex flex-col gap-4">
        <legend className="sr-only">Doba nájmu</legend>
        <TextInput
          label="Číslo smlouvy (nepovinné)"
          hint={errors.contractNumber?.message}
          aria-invalid={errors.contractNumber ? true : undefined}
          {...register("contractNumber")}
        />
        <TextInput
          label="Datum zahájení"
          type="date"
          hint={errors.startsOn?.message}
          aria-invalid={errors.startsOn ? true : undefined}
          {...register("startsOn")}
        />
        <label className="flex items-center gap-2 text-sm text-slate-800">
          <input type="checkbox" {...register("isIndefinite")} />
          Smlouva na dobu neurčitou
        </label>
        {!isIndefinite ? (
          <TextInput
            label="Datum ukončení"
            type="date"
            hint={errors.endsOn?.message}
            aria-invalid={errors.endsOn ? true : undefined}
            {...register("endsOn")}
          />
        ) : null}
      </fieldset>

      <div className="flex justify-between gap-3">
        <Button type="button" variant="secondary" onClick={() => onBack(getValues())}>
          Zpět
        </Button>
        <Button type="submit">Pokračovat</Button>
      </div>
    </form>
  );
}
