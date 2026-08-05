import { Alert } from "@/components/ui/Alert";
import { Button } from "@/components/ui/Button";
import { Dialog } from "@/components/ui/Dialog";
import { activeUnitCountPhraseAccusative } from "@/components/properties/unitOptions";

/** The property archive flow needs a cascade choice when active units
 * exist (see CLAUDE.md's archive-property rule), which is more than
 * `ConfirmDialog`'s plain confirm/cancel shape — so this builds directly
 * on the `Dialog` primitive instead. */
export function ArchivePropertyDialog({
  open,
  activeUnitCount,
  isArchiving,
  errorMessage,
  onConfirm,
  onCancel,
}: {
  open: boolean;
  activeUnitCount: number;
  isArchiving: boolean;
  errorMessage?: string | null;
  onConfirm: (cascadeArchiveUnits: boolean) => void;
  onCancel: () => void;
}) {
  const hasActiveUnits = activeUnitCount > 0;

  return (
    <Dialog open={open} onClose={onCancel} title="Archivovat nemovitost?">
      {hasActiveUnits ? (
        <p>
          Tato nemovitost má {activeUnitCount} {activeUnitCountPhraseAccusative(activeUnitCount)}.
          Archivací nemovitosti se archivují i všechny její aktivní jednotky. Nemovitost i jednotky
          zmizí z aktivních seznamů, ale historická data zůstanou zachována — nic se fyzicky
          nemaže.
        </p>
      ) : (
        <p>
          Nemovitost zmizí z aktivního seznamu. Historická data zůstanou zachována — nic se
          fyzicky nemaže.
        </p>
      )}
      {errorMessage ? (
        <div className="mt-3">
          <Alert tone="warning">{errorMessage}</Alert>
        </div>
      ) : null}
      <div className="mt-6 flex justify-end gap-3">
        <Button type="button" variant="secondary" onClick={onCancel} disabled={isArchiving}>
          Zrušit
        </Button>
        <Button
          type="button"
          variant="primary"
          onClick={() => onConfirm(hasActiveUnits)}
          disabled={isArchiving}
        >
          {isArchiving ? "Archivujeme…" : hasActiveUnits ? "Archivovat i jednotky" : "Archivovat"}
        </Button>
      </div>
    </Dialog>
  );
}
