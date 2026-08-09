import { useState } from "react";

import type { AdjustmentKind, CreateAdjustmentInput } from "@/api/adjustments";
import { Alert } from "@/components/ui/Alert";
import { Button } from "@/components/ui/Button";
import { Dialog } from "@/components/ui/Dialog";
import { SelectInput } from "@/components/ui/SelectInput";
import { TextareaInput } from "@/components/ui/TextareaInput";
import { TextInput } from "@/components/ui/TextInput";
import {
  PERIOD_OPTIONS_COUNT,
  periodStartContaining,
  periodStartsFrom,
  previousPeriodStart,
} from "@/lib/billingPeriods";
import { formatIsoDate, todayIsoDate } from "@/lib/date";
import { parseMoneyToMinor } from "@/lib/money";

const KIND_EXPLANATIONS: Record<AdjustmentKind, string> = {
  debit: "Jednorázová položka navíc, kterou nájemce dluží — např. pokuta z prodlení.",
  credit: "Jednorázová sleva nebo dobropis, který snižuje, co nájemce dluží.",
};

/** Unlike a recurring charge (usually planned ahead), the most common
 * one-off adjustment (e.g. a late-payment penalty) is for something that
 * already happened — so its period `<select>` looks a few periods into
 * the past too, not just forward from today like the charge dialogs'. */
const EFFECTIVE_ON_LOOKBACK_PERIODS = 6;

/** The period `<select>`'s earliest offered option: `lookbackPeriods`
 * periods before the one containing `today`, clamped to never go before
 * the contract's own `startsOn` (its very first legal period). */
function earliestEffectiveOnOption(contractStartsOn: string, today: string, lookbackPeriods: number): string {
  let start = periodStartContaining(contractStartsOn, today > contractStartsOn ? today : contractStartsOn);
  for (let i = 0; i < lookbackPeriods; i += 1) {
    const previous = previousPeriodStart(contractStartsOn, start);
    if (previous < contractStartsOn) {
      break;
    }
    start = previous;
  }
  return start;
}

export function CreateAdjustmentDialog({
  open,
  currencyCode,
  contractStartsOn,
  isSubmitting,
  submitError,
  fieldErrors,
  onCancel,
  onSubmit,
}: {
  open: boolean;
  currencyCode: string;
  contractStartsOn: string;
  isSubmitting: boolean;
  submitError: string | null;
  fieldErrors: Record<string, string> | null;
  onCancel: () => void;
  onSubmit: (input: CreateAdjustmentInput) => void;
}) {
  const today = todayIsoDate();
  // An adjustment's `effectiveOn` has no domain-level period-alignment rule
  // of its own (unlike a recurring charge's `validFrom`/`validTo` — see
  // CLAUDE.md's "Billing periods" note) — the backend only requires
  // `effectiveOn >= contract.startsOn`. Offering a period `<select>` here
  // anyway is a deliberate UI-consistency choice with the charge dialogs,
  // not a new backend constraint: every option is already a legal date on
  // its own, just conveniently pre-aligned to a billing period boundary
  // instead of a free date picker.
  const defaultEffectiveOn = periodStartContaining(
    contractStartsOn,
    today > contractStartsOn ? today : contractStartsOn,
  );
  const effectiveOnOptionsStart = earliestEffectiveOnOption(contractStartsOn, today, EFFECTIVE_ON_LOOKBACK_PERIODS);
  const effectiveOnOptions = periodStartsFrom(contractStartsOn, effectiveOnOptionsStart, PERIOD_OPTIONS_COUNT);

  const [kind, setKind] = useState<AdjustmentKind>("debit");
  const [amount, setAmount] = useState("");
  const [effectiveOn, setEffectiveOn] = useState(defaultEffectiveOn);
  const [reason, setReason] = useState("");

  const amountMinor = parseMoneyToMinor(amount);
  const isValid = amountMinor !== null && amountMinor > 0 && effectiveOn !== "" && reason.trim() !== "";

  return (
    <Dialog open={open} onClose={() => { if (!isSubmitting) onCancel(); }} title="Přidat jednorázovou úpravu">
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
            // The field error takes over the hint slot when present —
            // `TextInput` already wires `hint` to `aria-describedby`, so a
            // screen reader announces the actual reason instead of just
            // `aria-invalid`'s bare "invalid".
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
        <div className="mt-6 flex justify-end gap-3">
          <Button type="button" variant="secondary" onClick={onCancel} disabled={isSubmitting}>
            Zrušit
          </Button>
          <Button type="submit" disabled={!isValid || isSubmitting}>
            {isSubmitting ? "Ukládáme…" : "Uložit úpravu"}
          </Button>
        </div>
      </form>
    </Dialog>
  );
}
