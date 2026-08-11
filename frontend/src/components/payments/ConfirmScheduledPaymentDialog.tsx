import { useState } from "react";

import { Alert } from "@/components/ui/Alert";
import { Button } from "@/components/ui/Button";
import { Dialog } from "@/components/ui/Dialog";
import { TextInput } from "@/components/ui/TextInput";
import { utcTodayIsoDate } from "@/lib/date";

export function ConfirmScheduledPaymentDialog({
  open,
  onClose,
  onSubmit,
  isPending,
  errorMessage,
}: {
  open: boolean;
  onClose: () => void;
  onSubmit: (receivedOn: string) => void;
  isPending: boolean;
  errorMessage: string | null;
}) {
  // The server validates `receivedOn` against its own UTC clock — see
  // `CreatePaymentDialog`'s identical comment.
  const today = utcTodayIsoDate();
  const [receivedOn, setReceivedOn] = useState(today);
  const valid = receivedOn !== "" && receivedOn <= today;

  return (
    <Dialog
      open={open}
      onClose={() => {
        if (!isPending) onClose();
      }}
      title="Přišlo — kdy?"
    >
      <form
        onSubmit={(event) => {
          event.preventDefault();
          if (valid && !isPending) onSubmit(receivedOn);
        }}
      >
        <TextInput
          label="Datum přijetí"
          type="date"
          value={receivedOn}
          max={today}
          onChange={(event) => setReceivedOn(event.target.value)}
        />
        {errorMessage ? (
          <div className="mt-3">
            <Alert tone="warning">{errorMessage}</Alert>
          </div>
        ) : null}
        <div className="mt-6 flex justify-end gap-3">
          <Button type="button" variant="secondary" disabled={isPending} onClick={onClose}>
            Zrušit
          </Button>
          <Button type="submit" disabled={!valid || isPending}>
            {isPending ? "Ukládáme…" : "Potvrdit"}
          </Button>
        </div>
      </form>
    </Dialog>
  );
}
