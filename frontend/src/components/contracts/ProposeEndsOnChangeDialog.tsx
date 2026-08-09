import { useState } from "react";

import type { PendingEndsOnChange, ProposeEndsOnChangeInput } from "@/api/rentalContracts";
import { Alert } from "@/components/ui/Alert";
import { Button } from "@/components/ui/Button";
import { Dialog } from "@/components/ui/Dialog";
import { TextareaInput } from "@/components/ui/TextareaInput";
import { TextInput } from "@/components/ui/TextInput";

/**
 * Proposes (or edits/cancels) a confirmed contract's single pending
 * `endsOn` change — the narrow exception to "a signed contract's terms
 * can't change" (see CLAUDE.md's "People and rental contracts" section).
 * The proposal itself never touches the real contract; it only becomes
 * real once a future, not-yet-built amendment-generation feature applies
 * it, so this dialog is reachable indefinitely, with no "already
 * effective" race to guard against (unlike a recurring charge's
 * planned-edit).
 */
export function ProposeEndsOnChangeDialog({
  contractStartsOn,
  currentEndsOn,
  existingPending,
  isSubmitting,
  submitError,
  fieldErrors,
  onCancel,
  onSubmit,
  onRequestCancelChange,
}: {
  contractStartsOn: string;
  currentEndsOn: string | null;
  existingPending: PendingEndsOnChange | null;
  isSubmitting: boolean;
  submitError: string | null;
  fieldErrors: Record<string, string> | null;
  onCancel: () => void;
  onSubmit: (input: ProposeEndsOnChangeInput) => void;
  /** Opens the confirm dialog for cancelling `existingPending` outright —
   * only relevant when editing an existing proposal, not when proposing a
   * brand-new one. */
  onRequestCancelChange: (() => void) | null;
}) {
  const initialEndsOn = existingPending ? existingPending.endsOn : currentEndsOn;
  const [isIndefinite, setIsIndefinite] = useState(initialEndsOn === null);
  const [endsOn, setEndsOn] = useState(initialEndsOn ?? "");
  const [note, setNote] = useState(existingPending?.note ?? "");

  const isValid = (isIndefinite || endsOn.trim() !== "") && note.trim() !== "";

  return (
    <Dialog
      open
      onClose={() => {
        if (!isSubmitting) onCancel();
      }}
      title={existingPending ? "Upravit navrženou změnu doby nájmu" : "Navrhnout změnu doby nájmu"}
    >
      <form
        onSubmit={(event) => {
          event.preventDefault();
          if (!isValid || isSubmitting) {
            return;
          }
          onSubmit({ endsOn: isIndefinite ? null : endsOn, note: note.trim() });
        }}
      >
        <p className="mb-4 rounded-md bg-brand-50 p-3 text-sm text-brand-900">
          Tato změna se zatím jen navrhne — smlouva samotná se nemění, do jejího znění se propíše
          až vygenerovaným dodatkem.
        </p>
        <div className="flex flex-col gap-4">
          <label className="flex items-center gap-2 text-sm text-slate-800">
            <input
              type="checkbox"
              checked={isIndefinite}
              onChange={(event) => setIsIndefinite(event.target.checked)}
            />
            Na dobu neurčitou
          </label>
          {!isIndefinite ? (
            <TextInput
              label="Nové datum ukončení"
              type="date"
              value={endsOn}
              onChange={(event) => setEndsOn(event.target.value)}
              min={contractStartsOn}
              hint={fieldErrors?.endsOn}
              aria-invalid={fieldErrors?.endsOn ? true : undefined}
            />
          ) : null}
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
