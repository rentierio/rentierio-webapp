import { zodResolver } from "@hookform/resolvers/zod";
import { useForm, useWatch } from "react-hook-form";

import { Alert } from "@/components/ui/Alert";
import { Button } from "@/components/ui/Button";
import { TextareaInput } from "@/components/ui/TextareaInput";
import { TextInput } from "@/components/ui/TextInput";
import type { ContractTermsDraft } from "@/components/contracts/contractTermsModel";
import { contractTermsSchema } from "@/components/contracts/contractTermsSchema";

/** Edits a confirmed contract's period and financial terms — the unit and
 * parties stay fixed (see `ContractTermsDraft`'s doc comment). Used only by
 * the contract edit page. */
export function ContractTermsForm({
  defaultValues,
  onSubmit,
  isSubmitting,
  submitError,
  onCancel,
}: {
  defaultValues: ContractTermsDraft;
  onSubmit: (values: ContractTermsDraft) => void;
  isSubmitting: boolean;
  submitError: string | null;
  onCancel: () => void;
}) {
  const {
    register,
    control,
    handleSubmit,
    formState: { errors },
  } = useForm<ContractTermsDraft>({
    resolver: zodResolver(contractTermsSchema),
    defaultValues,
  });
  const isIndefinite = useWatch({ control, name: "isIndefinite" });

  return (
    <form
      onSubmit={(event) => void handleSubmit(onSubmit)(event)}
      noValidate
      className="flex flex-col gap-6"
    >
      {submitError ? <Alert tone="warning">{submitError}</Alert> : null}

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
        <TextareaInput label="Poznámka (nepovinné)" hint={errors.note?.message} {...register("note")} />
      </fieldset>

      <div className="flex justify-between gap-3">
        <Button type="button" variant="secondary" onClick={onCancel} disabled={isSubmitting}>
          Zrušit
        </Button>
        <Button type="submit" disabled={isSubmitting}>
          {isSubmitting ? "Ukládáme…" : "Uložit změny"}
        </Button>
      </div>
    </form>
  );
}
