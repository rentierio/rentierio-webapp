import { useEffect, useRef } from "react";

import { zodResolver } from "@hookform/resolvers/zod";
import { useForm } from "react-hook-form";

import { Button } from "@/components/ui/Button";
import { TextareaInput } from "@/components/ui/TextareaInput";
import { TextInput } from "@/components/ui/TextInput";
import type { FinancialStepValues } from "@/components/contracts/wizard/contractWizardModel";
import { financialStepSchema } from "@/components/contracts/wizard/contractWizardSchemas";

export function StepContractFinancial({
  defaultValues,
  onNext,
  onBack,
}: {
  defaultValues: FinancialStepValues;
  onNext: (values: FinancialStepValues) => void;
  onBack: (values: FinancialStepValues) => void;
}) {
  const headingRef = useRef<HTMLHeadingElement>(null);
  const {
    register,
    handleSubmit,
    getValues,
    formState: { errors },
  } = useForm<FinancialStepValues>({
    resolver: zodResolver(financialStepSchema),
    defaultValues,
  });

  useEffect(() => {
    headingRef.current?.focus();
  }, []);

  return (
    <form onSubmit={handleSubmit(onNext)} noValidate className="flex flex-col gap-6">
      <div>
        <h2 ref={headingRef} tabIndex={-1} className="text-lg font-semibold text-slate-900 outline-none">
          Finanční podmínky
        </h2>
        <p className="mt-1 text-sm text-slate-600">
          Částky zadávejte v korunách, desetinná místa oddělte čárkou nebo tečkou (např. 14 500,00).
        </p>
      </div>

      <fieldset className="flex flex-col gap-4">
        <legend className="sr-only">Finanční podmínky</legend>
        <TextInput
          label="Měsíční nájemné (Kč)"
          inputMode="decimal"
          hint={errors.monthlyRentAmount?.message}
          aria-invalid={errors.monthlyRentAmount ? true : undefined}
          {...register("monthlyRentAmount")}
        />
        <TextInput
          label="Vratná kauce (Kč)"
          inputMode="decimal"
          hint={errors.requiredDepositAmount?.message}
          aria-invalid={errors.requiredDepositAmount ? true : undefined}
          {...register("requiredDepositAmount")}
        />
        <TextInput
          label="Den splatnosti nájemného"
          inputMode="numeric"
          hint={errors.paymentDueDay?.message}
          aria-invalid={errors.paymentDueDay ? true : undefined}
          {...register("paymentDueDay")}
        />
        <TextareaInput
          label="Poznámka (nepovinné)"
          hint={errors.note?.message}
          {...register("note")}
        />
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
