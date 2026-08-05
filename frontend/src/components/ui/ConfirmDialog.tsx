import type { ReactNode } from "react";

import { Alert } from "@/components/ui/Alert";
import { Button } from "@/components/ui/Button";
import { Dialog } from "@/components/ui/Dialog";

export interface ConfirmDialogProps {
  open: boolean;
  title: string;
  children: ReactNode;
  confirmLabel: string;
  confirmingLabel: string;
  cancelLabel?: string;
  isConfirming: boolean;
  /** Shown inside the dialog (instead of silently doing nothing) when a
   * previous confirm attempt failed — the dialog stays open so the user
   * can retry without re-opening it. */
  errorMessage?: string | null;
  onConfirm: () => void;
  onCancel: () => void;
}

/** A generic confirm/cancel dialog for destructive-ish actions (archiving)
 * that don't need more than a description and two buttons — used for unit
 * archival. The property archive flow needs a richer body (an optional
 * cascade choice), so it builds directly on `Dialog` instead of this. */
export function ConfirmDialog({
  open,
  title,
  children,
  confirmLabel,
  confirmingLabel,
  cancelLabel = "Zrušit",
  isConfirming,
  errorMessage,
  onConfirm,
  onCancel,
}: ConfirmDialogProps) {
  return (
    <Dialog open={open} onClose={onCancel} title={title}>
      {children}
      {errorMessage ? (
        <div className="mt-3">
          <Alert tone="warning">{errorMessage}</Alert>
        </div>
      ) : null}
      <div className="mt-6 flex justify-end gap-3">
        <Button type="button" variant="secondary" onClick={onCancel} disabled={isConfirming}>
          {cancelLabel}
        </Button>
        <Button type="button" variant="primary" onClick={onConfirm} disabled={isConfirming}>
          {isConfirming ? confirmingLabel : confirmLabel}
        </Button>
      </div>
    </Dialog>
  );
}
