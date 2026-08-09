import { useState } from "react";

import type {
  PendingMonthlyRentAmountChange,
  ProposeMonthlyRentAmountChangeInput,
} from "@/api/rentalContracts";
import { Alert } from "@/components/ui/Alert";
import { Button } from "@/components/ui/Button";
import { Dialog } from "@/components/ui/Dialog";
import { TextInput } from "@/components/ui/TextInput";
import { formatMinorAsMoney, parseMoneyToMinor } from "@/lib/money";

// Mirrors domain::rental_contract::MAX_AMOUNT_MINOR — see
// recurringChargeTermsSchema.ts's identical comment on why this constant
// is intentionally duplicated rather than imported from crates/domain
// (frontend validation improves usability but never replaces the
// backend's authoritative one).
const MAX_AMOUNT_MINOR = 10_000_000_000;

/** Proposes (or edits/cancels) a confirmed contract's single pending
 * `monthlyRentAmountMinor` change — see `ProposeEndsOnChangeDialog`'s doc
 * comment for the shared reasoning. Deliberately independent of the
 * `rent`-category recurring charge (Poplatky tab), which remains the sole
 * mechanism actually pricing what's billed. */
export function ProposeMonthlyRentAmountChangeDialog({
  currentMonthlyRentAmountMinor,
  currencyCode,
  existingPending,
  isSubmitting,
  submitError,
  fieldErrors,
  onCancel,
  onSubmit,
  onRequestCancelChange,
}: {
  currentMonthlyRentAmountMinor: number;
  currencyCode: string;
  existingPending: PendingMonthlyRentAmountChange | null;
  isSubmitting: boolean;
  submitError: string | null;
  fieldErrors: Record<string, string> | null;
  onCancel: () => void;
  onSubmit: (input: ProposeMonthlyRentAmountChangeInput) => void;
  /** Opens the confirm dialog for cancelling `existingPending` outright —
   * only relevant when editing an existing proposal. */
  onRequestCancelChange: (() => void) | null;
}) {
  const [amount, setAmount] = useState(
    formatMinorAsMoney(
      existingPending?.monthlyRentAmountMinor ?? currentMonthlyRentAmountMinor,
    ),
  );

  const amountMinor = parseMoneyToMinor(amount);
  const isValid = amountMinor !== null && amountMinor > 0 && amountMinor <= MAX_AMOUNT_MINOR;

  return (
    <Dialog
      open
      onClose={() => {
        if (!isSubmitting) onCancel();
      }}
      title={
        existingPending
          ? "Upravit navrženou změnu nájemného"
          : "Navrhnout změnu nájemného"
      }
    >
      <form
        onSubmit={(event) => {
          event.preventDefault();
          if (!isValid || isSubmitting) {
            return;
          }
          onSubmit({ monthlyRentAmountMinor: amountMinor });
        }}
      >
        <p className="mb-4 rounded-md bg-brand-50 p-3 text-sm text-brand-900">
          Tato změna se zatím jen navrhne — smlouva samotná se nemění, do jejího znění se propíše
          až vygenerovaným dodatkem. Skutečně účtované nájemné se řídí poplatkem na záložce
          Poplatky.
        </p>
        <div className="flex flex-col gap-4">
          <TextInput
            label={`Nové měsíční nájemné (${currencyCode})`}
            inputMode="decimal"
            value={amount}
            onChange={(event) => setAmount(event.target.value)}
            hint={fieldErrors?.monthlyRentAmountMinor}
            aria-invalid={fieldErrors?.monthlyRentAmountMinor ? true : undefined}
          />
        </div>
        {submitError ? (
          <div className="mt-3">
            <Alert tone="warning">{submitError}</Alert>
          </div>
        ) : null}
        <div className="mt-6 flex items-center justify-between">
          {onRequestCancelChange ? (
            <button
              type="button"
              className="text-[13px] font-medium text-red-600 hover:text-red-700"
              onClick={onRequestCancelChange}
              disabled={isSubmitting}
            >
              Zrušit navrženou změnu
            </button>
          ) : (
            <span />
          )}
          <div className="flex gap-3">
            <Button type="button" variant="secondary" onClick={onCancel} disabled={isSubmitting}>
              Zavřít
            </Button>
            <Button type="submit" disabled={!isValid || isSubmitting}>
              {isSubmitting ? "Ukládáme…" : "Navrhnout změnu"}
            </Button>
          </div>
        </div>
      </form>
    </Dialog>
  );
}
