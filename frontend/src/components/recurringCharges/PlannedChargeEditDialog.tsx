import { zodResolver } from "@hookform/resolvers/zod";
import { useForm, useWatch } from "react-hook-form";
import { z } from "zod";

import type { RecurringChargeSummary } from "@/api/recurringCharges";
import type { ContractSummary } from "@/api/rentalContracts";
import { Alert } from "@/components/ui/Alert";
import { Button } from "@/components/ui/Button";
import { Dialog } from "@/components/ui/Dialog";
import { SelectInput } from "@/components/ui/SelectInput";
import { TextInput } from "@/components/ui/TextInput";
import { formatChargeCategory } from "@/components/recurringCharges/chargeCategoryOptions";
import { computeChargeTotalMinorOnDate } from "@/lib/chargeChangeLog";
import {
  PERIOD_OPTIONS_COUNT,
  nextPeriodStart,
  periodStartContaining,
  periodStartsFrom,
} from "@/lib/billingPeriods";
import { formatIsoDate, isEffectiveOnDate } from "@/lib/date";
import { formatMinorAsMoney, formatMoney, parseMoneyToMinor } from "@/lib/money";

// Mirrors recurringChargeTermsSchema.ts's own amount check — see that
// file's comment on why this constant is intentionally duplicated rather
// than imported from crates/domain (frontend validation improves usability
// but never replaces the backend's authoritative one).
const MAX_AMOUNT_MINOR = 10_000_000_000;

const plannedEditSchema = z.object({
  amount: z.string().refine((value) => {
    const minor = parseMoneyToMinor(value);
    return minor !== null && minor > 0 && minor <= MAX_AMOUNT_MINOR;
  }, "Zadejte kladnou částku poplatku."),
  validFrom: z.string().min(1, "Zvolte období, od kterého má změna platit."),
});

export interface PlannedChargeEditValues {
  amount: string;
  validFrom: string;
}

/**
 * Edits or cancels a not-yet-effective planned change — the narrow
 * exception to "a version is never overwritten in place" (see CLAUDE.md's
 * "Recurring charges" section). Unlike `SupersedeRecurringChargeDialog`,
 * this is a `PATCH`/`DELETE` on `target` itself, not a new version: only
 * its amount and period are editable, since every other field (category,
 * `customLabel`, currency, due day, settlement participation) is fixed
 * either by the definition's own identity or by simply not being exposed
 * here.
 */
export function PlannedChargeEditDialog({
  target,
  contract,
  charges,
  today,
  isSubmitting,
  submitError,
  onCancel,
  onSubmit,
  onRequestCancelChange,
}: {
  target: RecurringChargeSummary;
  contract: ContractSummary;
  charges: RecurringChargeSummary[];
  today: string;
  isSubmitting: boolean;
  submitError: string | null;
  onCancel: () => void;
  onSubmit: (values: { amountMinor: number; validFrom: string }) => void;
  /** Opens the confirm dialog for deleting `target` outright — handled by
   * the parent (`RecurringChargesSection`), which owns that confirm state
   * so the same flow is reachable from the log row's own "Zrušit" link. */
  onRequestCancelChange: () => void;
}) {
  const validFromOptions = periodStartsFrom(
    contract.startsOn,
    nextPeriodStart(contract.startsOn, periodStartContaining(contract.startsOn, today)),
    PERIOD_OPTIONS_COUNT,
  );
  const {
    register,
    control,
    handleSubmit,
    formState: { errors },
  } = useForm<PlannedChargeEditValues>({
    resolver: zodResolver(plannedEditSchema),
    defaultValues: {
      amount: formatMinorAsMoney(target.amountMinor),
      validFrom: validFromOptions.includes(target.validFrom) ? target.validFrom : (validFromOptions[0] ?? target.validFrom),
    },
  });
  const watchedAmount = useWatch({ control, name: "amount" });
  const watchedValidFrom = useWatch({ control, name: "validFrom" });

  const previousVersion = charges.find(
    (charge) =>
      charge.id !== target.id &&
      charge.category === target.category &&
      (charge.customLabel ?? "").toLowerCase() === (target.customLabel ?? "").toLowerCase() &&
      isEffectiveOnDate(charge.validFrom, charge.validTo, today),
  );

  const typedAmountMinor = parseMoneyToMinor(watchedAmount);
  const projectedValidFrom = watchedValidFrom || target.validFrom;
  const projectedCharges =
    typedAmountMinor === null
      ? charges
      : charges.map((charge) =>
          charge.id === target.id
            ? { ...charge, amountMinor: typedAmountMinor, validFrom: projectedValidFrom }
            : charge,
        );
  const projectedTotalMinor = computeChargeTotalMinorOnDate(contract, projectedCharges, projectedValidFrom);

  return (
    <Dialog
      open
      onClose={onCancel}
      title="Upravit naplánovanou změnu"
      className="max-w-[520px]"
    >
      <p className="mb-4 text-sm text-slate-600">
        {formatChargeCategory(target.category, target.customLabel)} · zatím nezačala platit
      </p>

      <form
        onSubmit={(event) =>
          void handleSubmit((values) => {
            // The zod resolver above already guarantees `parseMoneyToMinor`
            // succeeds and is positive by the time `handleSubmit` calls
            // this — the `?? 0` fallback is unreachable, just enough to
            // satisfy the return type without a non-null assertion.
            onSubmit({ amountMinor: parseMoneyToMinor(values.amount) ?? 0, validFrom: values.validFrom });
          })(event)
        }
        noValidate
        className="flex flex-col gap-4"
      >
        {submitError ? <Alert tone="warning">{submitError}</Alert> : null}

        <div className="grid gap-3.5 sm:grid-cols-2">
          <TextInput
            label="Nová částka"
            inputMode="decimal"
            hint={errors.amount?.message}
            aria-invalid={errors.amount ? true : undefined}
            {...register("amount")}
          />
          <SelectInput
            label="Platí od období"
            hint={errors.validFrom?.message}
            aria-invalid={errors.validFrom ? true : undefined}
            {...register("validFrom")}
          >
            {validFromOptions.map((periodStart) => (
              <option key={periodStart} value={periodStart}>
                od {formatIsoDate(periodStart)}
              </option>
            ))}
          </SelectInput>
        </div>

        <div className="rounded-md border border-slate-200 bg-slate-50 px-3.5 py-3 text-sm text-slate-700">
          <p>
            {previousVersion
              ? `Dnes platí ${formatMoney(previousVersion.amountMinor, contract.currencyCode)}.`
              : "Dnes se tento poplatek ještě neplatí."}{" "}
            Od {formatIsoDate(projectedValidFrom)} bude celkem
          </p>
          <p className="font-semibold text-slate-900">
            {typedAmountMinor === null ? "—" : `${formatMoney(projectedTotalMinor, contract.currencyCode)} měsíčně`}
          </p>
        </div>

        <div className="flex items-center justify-between">
          <button
            type="button"
            className="text-[13px] font-medium text-red-600 hover:text-red-700"
            onClick={onRequestCancelChange}
            disabled={isSubmitting}
          >
            Zrušit naplánovanou změnu
          </button>
          <div className="flex gap-3">
            <Button type="button" variant="secondary" onClick={onCancel} disabled={isSubmitting}>
              Zavřít
            </Button>
            <Button type="submit" disabled={isSubmitting}>
              {isSubmitting ? "Ukládáme…" : "Uložit změnu"}
            </Button>
          </div>
        </div>
      </form>
    </Dialog>
  );
}
