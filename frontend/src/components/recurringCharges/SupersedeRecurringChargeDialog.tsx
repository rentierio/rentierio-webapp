import { zodResolver } from "@hookform/resolvers/zod";
import { useForm, useWatch } from "react-hook-form";

import { Alert } from "@/components/ui/Alert";
import { Button } from "@/components/ui/Button";
import { Dialog } from "@/components/ui/Dialog";
import { SelectInput } from "@/components/ui/SelectInput";
import { TextInput } from "@/components/ui/TextInput";
import type { ChargeTermsDraft } from "@/components/recurringCharges/recurringChargeTermsModel";
import { buildChargeTermsSchema } from "@/components/recurringCharges/recurringChargeTermsSchema";
import { PERIOD_OPTIONS_COUNT, periodEndFor, periodStartsFrom } from "@/lib/billingPeriods";
import { formatIsoDate } from "@/lib/date";

/** Edits a charge definition's currently open version going forward. This
 * is the `/supersede` action, never a `PATCH`: submitting closes the
 * existing version and opens a new one with these terms — the old amount
 * and period stay in history unchanged (see
 * `domain::recurring_charge`'s module doc comment). Category and custom
 * label are a charge definition's fixed identity and are not edited here.
 * `validFrom`/`validTo` are period `<select>`s, not free dates — see
 * `CreateRecurringChargeDialog`'s identical comment — populated from
 * `defaultValues.validFrom` onward (the caller already defaults that to the
 * nearest period that hasn't started yet). */
export function SupersedeRecurringChargeDialog({
  open,
  title,
  currencyCode,
  contractStartsOn,
  defaultValues,
  isSubmitting,
  submitError,
  fieldErrors,
  onCancel,
  onSubmit,
}: {
  open: boolean;
  title: string;
  currencyCode: string;
  contractStartsOn: string;
  defaultValues: ChargeTermsDraft;
  isSubmitting: boolean;
  submitError: string | null;
  fieldErrors: Record<string, string> | null;
  onCancel: () => void;
  onSubmit: (draft: ChargeTermsDraft) => void;
}) {
  // See CreateRecurringChargeDialog's identical comment: the parent
  // remounts this component (via a changing `key`) each time it opens the
  // dialog for a (possibly different) charge, so plain `defaultValues` is
  // enough — no need for RHF's `values` prop.
  const {
    register,
    control,
    handleSubmit,
    formState: { errors },
  } = useForm<ChargeTermsDraft>({
    resolver: zodResolver(buildChargeTermsSchema(contractStartsOn)),
    defaultValues,
  });
  const noEndDate = useWatch({ control, name: "noEndDate" });
  const validFrom = useWatch({ control, name: "validFrom" });
  const amountLabel = `Částka (${currencyCode === "CZK" ? "Kč" : currencyCode})`;
  const validFromOptions = periodStartsFrom(contractStartsOn, defaultValues.validFrom, PERIOD_OPTIONS_COUNT);
  const validToOptions = periodStartsFrom(
    contractStartsOn,
    validFrom || defaultValues.validFrom,
    PERIOD_OPTIONS_COUNT,
  ).map((periodStart) => periodEndFor(contractStartsOn, periodStart));

  return (
    <Dialog open={open} onClose={onCancel} title={title} className="max-w-lg">
      <form onSubmit={(event) => void handleSubmit(onSubmit)(event)} noValidate className="flex flex-col gap-4">
        {submitError ? <Alert tone="warning">{submitError}</Alert> : null}

        <TextInput
          label={amountLabel}
          inputMode="decimal"
          hint={errors.amount?.message}
          aria-invalid={errors.amount ? true : undefined}
          {...register("amount")}
        />
        <SelectInput
          label="Platí od"
          hint={errors.validFrom?.message ?? fieldErrors?.validFrom}
          aria-invalid={errors.validFrom ? true : undefined}
          {...register("validFrom")}
        >
          {validFromOptions.map((periodStart) => (
            <option key={periodStart} value={periodStart}>
              od {formatIsoDate(periodStart)}
            </option>
          ))}
        </SelectInput>
        <label className="flex items-center gap-2 text-sm text-slate-800">
          <input type="checkbox" {...register("noEndDate")} />
          Bez data ukončení
        </label>
        {!noEndDate ? (
          <SelectInput
            label="Platí do"
            hint={errors.validTo?.message}
            aria-invalid={errors.validTo ? true : undefined}
            {...register("validTo")}
          >
            {validToOptions.map((periodEnd) => (
              <option key={periodEnd} value={periodEnd}>
                do {formatIsoDate(periodEnd)}
              </option>
            ))}
          </SelectInput>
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
            {isSubmitting ? "Ukládáme…" : "Uložit změny"}
          </Button>
        </div>
      </form>
    </Dialog>
  );
}
