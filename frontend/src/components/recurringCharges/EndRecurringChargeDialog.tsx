import { Alert } from "@/components/ui/Alert";
import { Button } from "@/components/ui/Button";
import { Dialog } from "@/components/ui/Dialog";
import { TextInput } from "@/components/ui/TextInput";

/** Ends a charge definition's currently open version with no replacement —
 * mirrors `TerminateContractDialog`'s shape exactly (one extra date field
 * beyond a plain confirm), including keeping `validTo` fully controlled by
 * the caller rather than reset via an effect keyed on `open`. */
export function EndRecurringChargeDialog({
  open,
  title,
  validTo,
  onValidToChange,
  isEnding,
  errorMessage,
  onCancel,
  onConfirm,
}: {
  open: boolean;
  title: string;
  validTo: string;
  onValidToChange: (validTo: string) => void;
  isEnding: boolean;
  errorMessage?: string | null;
  onCancel: () => void;
  onConfirm: (validTo: string) => void;
}) {
  return (
    <Dialog open={open} onClose={onCancel} title={title}>
      <p>Poplatek se od zvoleného data dále neuplatní. Dosavadní historie zůstane zachována.</p>
      <div className="mt-4">
        <TextInput
          label="Platí do"
          type="date"
          value={validTo}
          onChange={(event) => onValidToChange(event.target.value)}
        />
      </div>
      {errorMessage ? (
        <div className="mt-3">
          <Alert tone="warning">{errorMessage}</Alert>
        </div>
      ) : null}
      <div className="mt-6 flex justify-end gap-3">
        <Button type="button" variant="secondary" onClick={onCancel} disabled={isEnding}>
          Zrušit
        </Button>
        <Button
          type="button"
          variant="primary"
          onClick={() => onConfirm(validTo)}
          disabled={isEnding || validTo.trim() === ""}
        >
          {isEnding ? "Ukončujeme…" : "Ukončit poplatek"}
        </Button>
      </div>
    </Dialog>
  );
}
