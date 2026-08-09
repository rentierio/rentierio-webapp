import { zodResolver } from "@hookform/resolvers/zod";
import { useForm } from "react-hook-form";

import { Alert } from "@/components/ui/Alert";
import { Button } from "@/components/ui/Button";
import { TextareaInput } from "@/components/ui/TextareaInput";
import { TextInput } from "@/components/ui/TextInput";
import type { ContractTermsDraft } from "@/components/contracts/contractTermsModel";
import { contractTermsSchema } from "@/components/contracts/contractTermsSchema";

/** Edits a confirmed contract's metadata — the unit, parties, rent, lease
 * duration, and payment due day all stay fixed here (see
 * `ContractTermsDraft`'s doc comment: those are locked once a contract is
 * signed). Used only by the contract edit page. */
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
    handleSubmit,
    formState: { errors },
  } = useForm<ContractTermsDraft>({
    resolver: zodResolver(contractTermsSchema),
    defaultValues,
  });

  return (
    <form
      onSubmit={(event) => void handleSubmit(onSubmit)(event)}
      noValidate
      className="flex flex-col gap-6"
    >
      {submitError ? <Alert tone="warning">{submitError}</Alert> : null}

      <fieldset className="flex flex-col gap-4">
        <legend className="sr-only">Údaje o smlouvě</legend>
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
        <TextInput
          label="Vratná kauce (Kč)"
          inputMode="decimal"
          hint={errors.requiredDepositAmount?.message}
          aria-invalid={errors.requiredDepositAmount ? true : undefined}
          {...register("requiredDepositAmount")}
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
