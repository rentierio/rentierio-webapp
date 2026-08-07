import { useState } from "react";

import type { DepositTransactionInput, DepositTransactionKind } from "@/api/deposits";
import { Alert } from "@/components/ui/Alert";
import { Button } from "@/components/ui/Button";
import { Dialog } from "@/components/ui/Dialog";
import { SelectInput } from "@/components/ui/SelectInput";
import { TextareaInput } from "@/components/ui/TextareaInput";
import { TextInput } from "@/components/ui/TextInput";
import { parseMoneyToMinor } from "@/lib/money";
import { todayIsoDate } from "@/lib/date";

const EXPLANATIONS: Record<Exclude<DepositTransactionKind, "reversal">, string> = {
  receipt: "První přijetí kauce od nájemce zvyšuje drženou částku.",
  increase: "Dodatečně přijatá část kauce zvyšuje drženou částku.",
  partial_return: "Část kauce vrácená nájemci snižuje drženou částku.",
  final_return: "Konečné vrácení kauce sníží zůstatek, ale nemůže vrátit více, než je aktuálně drženo.",
  deduction: "Částka použitá na škodu nebo dluh snižuje drženou kauci. Důvod je povinný.",
  correction: "Oprava může zůstatek zvýšit nebo snížit. Pro snížení zadejte částku se znaménkem minus.",
};

export function DepositTransactionDialog({ open, onClose, onSubmit, isPending, errorMessage }: {
  open: boolean; onClose: () => void; onSubmit: (input: DepositTransactionInput) => void;
  isPending: boolean; errorMessage: string | null;
}) {
  const [kind, setKind] = useState<Exclude<DepositTransactionKind, "reversal">>("receipt");
  const [amount, setAmount] = useState("");
  const [occurredOn, setOccurredOn] = useState(todayIsoDate());
  const [reason, setReason] = useState("");
  const normalizedAmount = amount.trim();
  const negativeCorrection = kind === "correction" && normalizedAmount.startsWith("-");
  const absoluteAmount = parseMoneyToMinor(
    negativeCorrection ? normalizedAmount.slice(1) : normalizedAmount,
  );
  const amountMinor = absoluteAmount === null ? null : negativeCorrection ? -absoluteAmount : absoluteAmount;
  const reasonRequired = kind === "deduction" || kind === "correction";
  const valid = amountMinor !== null && amountMinor !== 0 && occurredOn !== "" && (!reasonRequired || reason.trim() !== "");

  return <Dialog open={open} onClose={() => { if (!isPending) onClose(); }} title="Zapsat pohyb kauce">
    <form onSubmit={(event) => { event.preventDefault(); if (valid && !isPending) onSubmit({ kind, amountMinor, occurredOn, reason: reason.trim() || null, reversesTransactionId: null }); }}>
    <p className="mb-4 rounded-md bg-brand-50 p-3 text-brand-900">{EXPLANATIONS[kind]}</p>
    <div className="flex flex-col gap-4">
      <SelectInput label="Typ pohybu" value={kind} onChange={(event) => setKind(event.target.value as typeof kind)}>
        <option value="receipt">Přijetí kauce</option><option value="increase">Navýšení kauce</option>
        <option value="partial_return">Částečné vrácení</option><option value="final_return">Konečné vrácení</option>
        <option value="deduction">Srážka z kauce</option><option value="correction">Oprava záznamu</option>
      </SelectInput>
      <TextInput label="Částka" value={amount} onChange={(event) => setAmount(event.target.value)} placeholder="29 000,00" hint={kind === "correction" ? "Záporná částka zůstatek sníží." : undefined} />
      <TextInput label="Datum pohybu" type="date" value={occurredOn} onChange={(event) => setOccurredOn(event.target.value)} />
      <TextareaInput label={reasonRequired ? "Důvod (povinný)" : "Poznámka"} value={reason} onChange={(event) => setReason(event.target.value)} />
    </div>
    {errorMessage ? <div className="mt-3"><Alert tone="warning">{errorMessage}</Alert></div> : null}
    <div className="mt-6 flex justify-end gap-3"><Button type="button" variant="secondary" onClick={onClose} disabled={isPending}>Zrušit</Button>
      <Button type="submit" disabled={!valid || isPending}>{isPending ? "Ukládáme…" : "Uložit pohyb"}</Button></div>
    </form>
  </Dialog>;
}
