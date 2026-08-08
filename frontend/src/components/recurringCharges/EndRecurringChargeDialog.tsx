import { Alert } from "@/components/ui/Alert";
import { Button } from "@/components/ui/Button";
import { Dialog } from "@/components/ui/Dialog";
import { SelectInput } from "@/components/ui/SelectInput";
import { formatIsoDate } from "@/lib/date";

/** Ends a charge definition's currently open version with no replacement —
 * mirrors `TerminateContractDialog`'s shape exactly (one extra field beyond
 * a plain confirm), including keeping `validTo` fully controlled by the
 * caller rather than reset via an effect keyed on `open`. `validTo` is a
 * period-end `<select>`, not a free date — see
 * `CreateRecurringChargeDialog`'s identical comment — populated by the
 * caller via `validToOptions`. */
export function EndRecurringChargeDialog({
  open,
  title,
  validTo,
  validToOptions,
  onValidToChange,
  isEnding,
  errorMessage,
  onCancel,
  onConfirm,
}: {
  open: boolean;
  title: string;
  validTo: string;
  validToOptions: string[];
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
        <SelectInput
          label="Platí do"
          value={validTo}
          onChange={(event) => onValidToChange(event.target.value)}
        >
          {validToOptions.map((periodEnd) => (
            <option key={periodEnd} value={periodEnd}>
              do {formatIsoDate(periodEnd)}
            </option>
          ))}
        </SelectInput>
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
