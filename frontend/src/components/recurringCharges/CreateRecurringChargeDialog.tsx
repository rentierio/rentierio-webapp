import { zodResolver } from "@hookform/resolvers/zod";
import { useForm, useWatch } from "react-hook-form";

import { Alert } from "@/components/ui/Alert";
import { Button } from "@/components/ui/Button";
import { Dialog } from "@/components/ui/Dialog";
import { SelectInput } from "@/components/ui/SelectInput";
import { TextInput } from "@/components/ui/TextInput";
import { CHARGE_CATEGORY_OPTIONS } from "@/components/recurringCharges/chargeCategoryOptions";
import type { NewChargeDraft } from "@/components/recurringCharges/recurringChargeTermsModel";
import { newRecurringChargeSchema } from "@/components/recurringCharges/recurringChargeTermsSchema";

/** Adds a charge definition's first version. Currency is not a form field:
 * every charge must share its contract's own currency (see
 * `domain::recurring_charge::validate_charge_currency_matches_contract`),
 * so there is only ever one correct choice — the label shows it instead of
 * asking the user to pick it. */
export function CreateRecurringChargeDialog({
  open,
  currencyCode,
  defaultValues,
  isSubmitting,
  submitError,
  fieldErrors,
  onCancel,
  onSubmit,
}: {
  open: boolean;
  currencyCode: string;
  defaultValues: NewChargeDraft;
  isSubmitting: boolean;
  submitError: string | null;
  fieldErrors: Record<string, string> | null;
  onCancel: () => void;
  onSubmit: (draft: NewChargeDraft) => void;
}) {
  // `defaultValues` only (not RHF's `values` prop): the parent remounts this
  // component (via a changing `key`) each time it opens the dialog fresh, so
  // there's no need to keep syncing form state with an external object on
  // every render — see RecurringChargesSection's create-dialog wiring.
  const {
    register,
    control,
    handleSubmit,
    formState: { errors },
  } = useForm<NewChargeDraft>({
    resolver: zodResolver(newRecurringChargeSchema),
    defaultValues,
  });
  const category = useWatch({ control, name: "category" });
  const noEndDate = useWatch({ control, name: "noEndDate" });
  const amountLabel = `Částka (${currencyCode === "CZK" ? "Kč" : currencyCode})`;

  return (
    <Dialog open={open} onClose={onCancel} title="Přidat poplatek" className="max-w-lg">
      <form onSubmit={(event) => void handleSubmit(onSubmit)(event)} noValidate className="flex flex-col gap-4">
        {submitError ? <Alert tone="warning">{submitError}</Alert> : null}

        <SelectInput
          label="Kategorie poplatku"
          hint={errors.category?.message}
          aria-invalid={errors.category ? true : undefined}
          {...register("category")}
        >
          {CHARGE_CATEGORY_OPTIONS.map((option) => (
            <option key={option.value} value={option.value}>
              {option.label}
            </option>
          ))}
        </SelectInput>
        {category === "custom" ? (
          <TextInput
            label="Název poplatku"
            hint={errors.customLabel?.message ?? fieldErrors?.customLabel}
            aria-invalid={errors.customLabel ? true : undefined}
            {...register("customLabel")}
          />
        ) : null}

        <TextInput
          label={amountLabel}
          inputMode="decimal"
          hint={errors.amount?.message}
          aria-invalid={errors.amount ? true : undefined}
          {...register("amount")}
        />
        <TextInput
          label="Platí od"
          type="date"
          hint={errors.validFrom?.message ?? fieldErrors?.validFrom}
          aria-invalid={errors.validFrom ? true : undefined}
          {...register("validFrom")}
        />
        <label className="flex items-center gap-2 text-sm text-slate-800">
          <input type="checkbox" {...register("noEndDate")} />
          Bez data ukončení
        </label>
        {!noEndDate ? (
          <TextInput
            label="Platí do"
            type="date"
            hint={errors.validTo?.message}
            aria-invalid={errors.validTo ? true : undefined}
            {...register("validTo")}
          />
        ) : null}
        <TextInput
          label="Den splatnosti"
          inputMode="numeric"
          hint={errors.dueDay?.message}
          aria-invalid={errors.dueDay ? true : undefined}
          {...register("dueDay")}
        />
        <label className="flex items-center gap-2 text-sm text-slate-800">
          <input type="checkbox" {...register("participatesInSettlement")} />
          Poplatek je zálohou, která se zúčtovává proti skutečným nákladům
        </label>

        <div className="mt-2 flex justify-end gap-3">
          <Button type="button" variant="secondary" onClick={onCancel} disabled={isSubmitting}>
            Zrušit
          </Button>
          <Button type="submit" disabled={isSubmitting}>
            {isSubmitting ? "Ukládáme…" : "Přidat poplatek"}
          </Button>
        </div>
      </form>
    </Dialog>
  );
}
