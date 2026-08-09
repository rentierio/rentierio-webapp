import { useState } from "react";

import type { Adjustment, AdjustmentKind, EditPlannedAdjustmentInput } from "@/api/adjustments";
import { Alert } from "@/components/ui/Alert";
import { Button } from "@/components/ui/Button";
import { Dialog } from "@/components/ui/Dialog";
import { SelectInput } from "@/components/ui/SelectInput";
import { TextareaInput } from "@/components/ui/TextareaInput";
import { TextInput } from "@/components/ui/TextInput";
import { EFFECTIVE_ON_LOOKBACK_PERIODS, earliestEffectiveOnOption } from "@/lib/adjustmentEffectiveOnOptions";
import { PERIOD_OPTIONS_COUNT, periodStartsFrom } from "@/lib/billingPeriods";
import { formatIsoDate, todayIsoDate } from "@/lib/date";
import { formatMinorAsMoney, parseMoneyToMinor } from "@/lib/money";

const KIND_EXPLANATIONS: Record<AdjustmentKind, string> = {
  debit: "Jednorázová položka navíc, kterou nájemce dluží — např. pokuta z prodlení.",
  credit: "Jednorázová sleva nebo dobropis, který snižuje, co nájemce dluží.",
};

/**
 * Edits or cancels a not-yet-effective one-off adjustment — the narrow
 * exception to "an adjustment is immutable, append-only history" (see
 * CLAUDE.md's "One-off adjustments" section). Unlike a recurring charge's
 * planned-edit (amount/period only), every field is editable here: an
 * adjustment has no supersession chain or identity another row keys off
 * of, so there is nothing a wholesale rewrite could break.
 */
export function PlannedAdjustmentEditDialog({
  target,
  contractStartsOn,
  currencyCode,
  isSubmitting,
  submitError,
  fieldErrors,
  onCancel,
  onSubmit,
  onRequestCancelChange,
}: {
  target: Adjustment;
  contractStartsOn: string;
  currencyCode: string;
  isSubmitting: boolean;
  submitError: string | null;
  fieldErrors: Record<string, string> | null;
  onCancel: () => void;
  onSubmit: (input: EditPlannedAdjustmentInput) => void;
  /** Opens the confirm dialog for deleting `target` outright — handled by
   * the parent (`RecurringChargesSection`), which owns that confirm state
   * so the same flow is reachable from the log row's own "Zrušit" link. */
  onRequestCancelChange: () => void;
}) {
  const today = todayIsoDate();
  const effectiveOnOptionsStart = earliestEffectiveOnOption(contractStartsOn, today, EFFECTIVE_ON_LOOKBACK_PERIODS);
  const effectiveOnOptions = periodStartsFrom(contractStartsOn, effectiveOnOptionsStart, PERIOD_OPTIONS_COUNT);
  const defaultEffectiveOn = effectiveOnOptions.includes(target.effectiveOn)
    ? target.effectiveOn
    : (effectiveOnOptions[0] ?? target.effectiveOn);

  const [kind, setKind] = useState<AdjustmentKind>(target.kind);
  const [amount, setAmount] = useState(formatMinorAsMoney(target.amountMinor));
  const [effectiveOn, setEffectiveOn] = useState(defaultEffectiveOn);
  const [reason, setReason] = useState(target.reason);

  const amountMinor = parseMoneyToMinor(amount);
  const isValid = amountMinor !== null && amountMinor > 0 && effectiveOn !== "" && reason.trim() !== "";

  return (
    <Dialog open onClose={() => { if (!isSubmitting) onCancel(); }} title="Upravit naplánovanou úpravu">
      <form
        onSubmit={(event) => {
          event.preventDefault();
          if (!isValid || isSubmitting) {
            return;
          }
          onSubmit({
            kind,
            amountMinor: amountMinor as number,
            currencyCode,
            effectiveOn,
            reason: reason.trim(),
          });
        }}
      >
        <p className="mb-4 rounded-md bg-brand-50 p-3 text-sm text-brand-900">
          {KIND_EXPLANATIONS[kind]}
        </p>
        <div className="flex flex-col gap-4">
          <SelectInput
            label="Typ úpravy"
            value={kind}
            onChange={(event) => setKind(event.target.value as AdjustmentKind)}
          >
            <option value="debit">Dluží více (debet)</option>
            <option value="credit">Dluží méně (kredit)</option>
          </SelectInput>
          <TextInput
            label="Částka"
            value={amount}
            onChange={(event) => setAmount(event.target.value)}
            placeholder="500,00"
            inputMode="decimal"
            hint={fieldErrors?.amountMinor ?? `Měna se přebírá ze smlouvy (${currencyCode}).`}
            aria-invalid={fieldErrors?.amountMinor ? true : undefined}
          />
          <SelectInput
            label="Datum účinnosti"
            value={effectiveOn}
            onChange={(event) => setEffectiveOn(event.target.value)}
            hint={fieldErrors?.effectiveOn}
            aria-invalid={fieldErrors?.effectiveOn ? true : undefined}
          >
            {effectiveOnOptions.map((periodStart) => (
              <option key={periodStart} value={periodStart}>
                od {formatIsoDate(periodStart)}
              </option>
            ))}
          </SelectInput>
          <TextareaInput
            label="Důvod (povinný)"
            value={reason}
            onChange={(event) => setReason(event.target.value)}
            maxLength={2000}
            hint={fieldErrors?.reason}
            aria-invalid={fieldErrors?.reason ? true : undefined}
          />
        </div>
        {submitError ? (
          <div className="mt-3">
            <Alert tone="warning">{submitError}</Alert>
          </div>
        ) : null}
        <div className="mt-6 flex items-center justify-between">
          <button
            type="button"
            className="text-[13px] font-medium text-red-600 hover:text-red-700"
            onClick={onRequestCancelChange}
            disabled={isSubmitting}
          >
            Zrušit naplánovanou úpravu
          </button>
          <div className="flex gap-3">
            <Button type="button" variant="secondary" onClick={onCancel} disabled={isSubmitting}>
              Zavřít
            </Button>
            <Button type="submit" disabled={!isValid || isSubmitting}>
              {isSubmitting ? "Ukládáme…" : "Uložit úpravu"}
            </Button>
          </div>
        </div>
      </form>
    </Dialog>
  );
}
