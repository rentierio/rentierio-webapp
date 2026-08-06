import { Alert } from "@/components/ui/Alert";
import { Button } from "@/components/ui/Button";
import { Dialog } from "@/components/ui/Dialog";
import { TextInput } from "@/components/ui/TextInput";

/** Terminating a contract needs an extra date input (`terminatedOn`) beyond
 * a plain yes/no confirmation, so this builds directly on `Dialog` instead
 * of `ConfirmDialog` — same reasoning as `ArchivePropertyDialog`. The date
 * is fully controlled by the caller (rather than local state reset via an
 * effect keyed on `open`) so re-opening the dialog with a fresh default is
 * just something the "Ukončit" click handler sets directly. */
export function TerminateContractDialog({
  open,
  terminatedOn,
  onTerminatedOnChange,
  isTerminating,
  errorMessage,
  onCancel,
  onConfirm,
}: {
  open: boolean;
  terminatedOn: string;
  onTerminatedOnChange: (terminatedOn: string) => void;
  isTerminating: boolean;
  errorMessage?: string | null;
  onCancel: () => void;
  onConfirm: (terminatedOn: string) => void;
}) {
  return (
    <Dialog open={open} onClose={onCancel} title="Ukončit smlouvu?">
      <p>
        Nájem bude ke zvolenému datu předčasně ukončen. Původně plánované datum ukončení zůstane v
        historii zachováno.
      </p>
      <div className="mt-4">
        <TextInput
          label="Datum ukončení nájmu"
          type="date"
          value={terminatedOn}
          onChange={(event) => onTerminatedOnChange(event.target.value)}
        />
      </div>
      {errorMessage ? (
        <div className="mt-3">
          <Alert tone="warning">{errorMessage}</Alert>
        </div>
      ) : null}
      <div className="mt-6 flex justify-end gap-3">
        <Button type="button" variant="secondary" onClick={onCancel} disabled={isTerminating}>
          Zrušit
        </Button>
        <Button
          type="button"
          variant="primary"
          onClick={() => onConfirm(terminatedOn)}
          disabled={isTerminating || terminatedOn.trim() === ""}
        >
          {isTerminating ? "Ukončujeme…" : "Ukončit smlouvu"}
        </Button>
      </div>
    </Dialog>
  );
}
