import { useState } from "react";

import type { CreatePaymentInput, PaymentMethod } from "@/api/payments";
import { Alert } from "@/components/ui/Alert";
import { Button } from "@/components/ui/Button";
import { Dialog } from "@/components/ui/Dialog";
import { SelectInput } from "@/components/ui/SelectInput";
import { TextareaInput } from "@/components/ui/TextareaInput";
import { TextInput } from "@/components/ui/TextInput";
import { utcTodayIsoDate } from "@/lib/date";
import { parseMoneyToMinor } from "@/lib/money";

const METHOD_OPTIONS: Record<PaymentMethod, string> = {
  bank_transfer: "Bankovní převod",
  cash: "Hotovost",
  card: "Platební karta",
  other: "Jiný způsob",
};

export function CreatePaymentDialog({
  open,
  currencyCode,
  onClose,
  onSubmit,
  isPending,
  errorMessage,
}: {
  open: boolean;
  currencyCode: string;
  onClose: () => void;
  onSubmit: (input: CreatePaymentInput) => void;
  isPending: boolean;
  errorMessage: string | null;
}) {
  // The server validates `receivedOn` against its own UTC clock
  // (`Utc::now().date_naive()`), not the browser's local timezone — using
  // `todayIsoDate()` here would let a Prague user pick a date the server
  // still considers "in the future" between midnight and ~2am local time.
  const today = utcTodayIsoDate();
  const [amount, setAmount] = useState("");
  const [receivedOn, setReceivedOn] = useState(today);
  const [method, setMethod] = useState<PaymentMethod>("bank_transfer");
  const [reference, setReference] = useState("");
  const [note, setNote] = useState("");

  const amountMinor = parseMoneyToMinor(amount);
  const valid = amountMinor !== null && amountMinor > 0 && receivedOn !== "" && receivedOn <= today;

  return (
    <Dialog open={open} onClose={() => { if (!isPending) onClose(); }} title="Zapsat přijatou platbu">
      <form
        onSubmit={(event) => {
          event.preventDefault();
          if (valid && !isPending) {
            onSubmit({
              amountMinor,
              currencyCode,
              receivedOn,
              method,
              reference: reference.trim() || null,
              note: note.trim() || null,
            });
          }
        }}
      >
        <div className="flex flex-col gap-4">
          <TextInput
            label="Částka"
            value={amount}
            onChange={(event) => setAmount(event.target.value)}
            placeholder="14 500,00"
            hint={`Měna se přebírá ze smlouvy (${currencyCode}).`}
          />
          <TextInput
            label="Datum přijetí"
            type="date"
            value={receivedOn}
            max={today}
            onChange={(event) => setReceivedOn(event.target.value)}
            hint="Nelze zadat datum v budoucnosti."
          />
          <SelectInput
            label="Způsob platby"
            value={method}
            onChange={(event) => setMethod(event.target.value as PaymentMethod)}
          >
            {Object.entries(METHOD_OPTIONS).map(([value, label]) => (
              <option key={value} value={value}>
                {label}
              </option>
            ))}
          </SelectInput>
          <TextInput
            label="Variabilní symbol / reference"
            value={reference}
            onChange={(event) => setReference(event.target.value)}
            placeholder="Nepovinné"
          />
          <TextareaInput label="Poznámka" value={note} onChange={(event) => setNote(event.target.value)} />
        </div>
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
            {isPending ? "Ukládáme…" : "Uložit platbu"}
          </Button>
        </div>
      </form>
    </Dialog>
  );
}
