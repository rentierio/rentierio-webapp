import { useState } from "react";

import type { PendingPaymentDueDayChange, ProposePaymentDueDayChangeInput } from "@/api/rentalContracts";
import { Alert } from "@/components/ui/Alert";
import { Button } from "@/components/ui/Button";
import { Dialog } from "@/components/ui/Dialog";
import { TextareaInput } from "@/components/ui/TextareaInput";
import { TextInput } from "@/components/ui/TextInput";

/** Proposes (or edits/cancels) a confirmed contract's single pending
 * `paymentDueDay` change — see `ProposeEndsOnChangeDialog`'s doc comment
 * for the shared reasoning. */
export function ProposePaymentDueDayChangeDialog({
  currentPaymentDueDay,
  existingPending,
  isSubmitting,
  submitError,
  fieldErrors,
  onCancel,
  onSubmit,
  onRequestCancelChange,
}: {
  currentPaymentDueDay: number;
  existingPending: PendingPaymentDueDayChange | null;
  isSubmitting: boolean;
  submitError: string | null;
  fieldErrors: Record<string, string> | null;
  onCancel: () => void;
  onSubmit: (input: ProposePaymentDueDayChangeInput) => void;
  /** Opens the confirm dialog for cancelling `existingPending` outright —
   * only relevant when editing an existing proposal. */
  onRequestCancelChange: (() => void) | null;
}) {
  const [paymentDueDay, setPaymentDueDay] = useState(
    String(existingPending?.paymentDueDay ?? currentPaymentDueDay),
  );
  const [note, setNote] = useState(existingPending?.note ?? "");

  const parsedDueDay = Number.parseInt(paymentDueDay, 10);
  const isValid =
    /^\d+$/.test(paymentDueDay.trim()) && parsedDueDay >= 1 && parsedDueDay <= 31 && note.trim() !== "";

  return (
    <Dialog
      open
      onClose={() => {
        if (!isSubmitting) onCancel();
      }}
      title={
        existingPending
          ? "Upravit navrženou změnu dne splatnosti"
          : "Navrhnout změnu dne splatnosti"
      }
    >
      <form
        onSubmit={(event) => {
          event.preventDefault();
          if (!isValid || isSubmitting) {
            return;
          }
          onSubmit({ paymentDueDay: parsedDueDay, note: note.trim() });
        }}
      >
        <p className="mb-4 rounded-md bg-brand-50 p-3 text-sm text-brand-900">
          Tato změna se zatím jen navrhne — smlouva samotná se nemění, do jejího znění se propíše
          až vygenerovaným dodatkem.
        </p>
        <div className="flex flex-col gap-4">
          <TextInput
            label="Nový den splatnosti"
            inputMode="numeric"
            value={paymentDueDay}
            onChange={(event) => setPaymentDueDay(event.target.value)}
            hint={fieldErrors?.paymentDueDay}
            aria-invalid={fieldErrors?.paymentDueDay ? true : undefined}
          />
          <TextareaInput
            label="Důvod (povinný)"
            value={note}
            onChange={(event) => setNote(event.target.value)}
            maxLength={2000}
            hint={fieldErrors?.note}
            aria-invalid={fieldErrors?.note ? true : undefined}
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
