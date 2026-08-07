import { useState } from "react";

import type { DepositClosingInput } from "@/api/deposits";
import { Alert } from "@/components/ui/Alert";
import { Button } from "@/components/ui/Button";
import { Dialog } from "@/components/ui/Dialog";
import { TextareaInput } from "@/components/ui/TextareaInput";
import { TextInput } from "@/components/ui/TextInput";
import { utcTodayIsoDate } from "@/lib/date";
import { formatMoney, parseMoneyToMinor } from "@/lib/money";

interface DraftDeduction {
  amount: string;
  reason: string;
}

const MAX_CLOSING_DEDUCTIONS = 100;

export function DepositClosingDialog({
  open,
  heldAmountMinor,
  currencyCode,
  earliestOccurredOn,
  isPending,
  errorMessage,
  onClose,
  onSubmit,
}: {
  open: boolean;
  heldAmountMinor: number;
  currencyCode: string;
  earliestOccurredOn: string;
  isPending: boolean;
  errorMessage: string | null;
  onClose: () => void;
  onSubmit: (input: DepositClosingInput) => void;
}) {
  const [occurredOn, setOccurredOn] = useState(utcTodayIsoDate());
  const [deductions, setDeductions] = useState<DraftDeduction[]>([]);
  const parsedDeductions = deductions.map((deduction) => ({
    amountMinor: parseMoneyToMinor(deduction.amount.trim()),
    reason: deduction.reason.trim(),
  }));
  const deductionsValid = parsedDeductions.every(
    (deduction) => deduction.amountMinor !== null && deduction.amountMinor > 0 && deduction.reason !== "",
  );
  const deductedAmountMinor = parsedDeductions.reduce(
    (sum, deduction) => sum + (deduction.amountMinor ?? 0),
    0,
  );
  const returnedAmountMinor = heldAmountMinor - deductedAmountMinor;
  const valid = occurredOn !== "" && deductionsValid && returnedAmountMinor >= 0;

  const updateDeduction = (index: number, patch: Partial<DraftDeduction>) => {
    setDeductions((current) => current.map((deduction, currentIndex) => (
      currentIndex === index ? { ...deduction, ...patch } : deduction
    )));
  };

  return (
    <Dialog
      open={open}
      onClose={() => {
        if (!isPending) onClose();
      }}
      title="Uzavřít kauci"
      className="max-w-2xl"
    >
      <form
        onSubmit={(event) => {
          event.preventDefault();
          if (!valid || isPending) return;
          onSubmit({
            occurredOn,
            deductions: parsedDeductions.map((deduction) => ({
              amountMinor: deduction.amountMinor!,
              reason: deduction.reason,
            })),
          });
        }}
      >
        <p className="rounded-md bg-brand-50 p-3 text-brand-900">
          Zaznamenáme případné srážky a konečné vrácení zbytku. Vznikne jeden neměnný
          uzavírací záznam, na který bude možné později navázat předávací protokol nebo vyúčtování.
        </p>

        <div className="mt-4 grid gap-3 sm:grid-cols-2">
          <div className="rounded-md border border-slate-200 p-3">
            <p className="text-xs font-medium uppercase tracking-wide text-slate-500">Drženo před uzavřením</p>
            <p className="mt-1 text-lg font-semibold text-slate-900">{formatMoney(heldAmountMinor, currencyCode)}</p>
          </div>
          <div className="rounded-md border border-brand-200 bg-brand-50 p-3">
            <p className="text-xs font-medium uppercase tracking-wide text-slate-500">K vrácení nájemci</p>
            <p className="mt-1 text-lg font-semibold text-slate-900">{formatMoney(Math.max(0, returnedAmountMinor), currencyCode)}</p>
          </div>
        </div>

        <div className="mt-4">
          <TextInput label="Datum uzavření" type="date" min={earliestOccurredOn} max={utcTodayIsoDate()} value={occurredOn} onChange={(event) => setOccurredOn(event.target.value)} />
        </div>

        <fieldset className="mt-5">
          <legend className="font-medium text-slate-900">Srážky z kauce</legend>
          <p className="mt-1 text-sm text-slate-500">Přidejte jen částky, které zůstávají pronajímateli. Každá potřebuje důvod. Lze zadat nejvýše 100 srážek.</p>
          <div className="mt-3 flex flex-col gap-3">
            {deductions.map((deduction, index) => (
              <div key={index} className="rounded-md border border-slate-200 p-3">
                <div className="flex items-start justify-between gap-3">
                  <div className="min-w-0 flex-1">
                    <TextInput
                      label={`Částka srážky ${index + 1}`}
                      value={deduction.amount}
                      onChange={(event) => updateDeduction(index, { amount: event.target.value })}
                      placeholder="1 500,00"
                    />
                  </div>
                  <Button
                    type="button"
                    variant="secondary"
                    className="mt-7"
                    disabled={isPending}
                    onClick={() => setDeductions((current) => current.filter((_, currentIndex) => currentIndex !== index))}
                  >
                    Odebrat
                  </Button>
                </div>
                <div className="mt-3">
                  <TextareaInput
                    label={`Důvod srážky ${index + 1}`}
                    value={deduction.reason}
                    onChange={(event) => updateDeduction(index, { reason: event.target.value })}
                  />
                </div>
              </div>
            ))}
          </div>
          <Button
            type="button"
            variant="secondary"
            className="mt-3"
            disabled={isPending || deductions.length >= MAX_CLOSING_DEDUCTIONS}
            onClick={() => setDeductions((current) => [...current, { amount: "", reason: "" }])}
          >
            Přidat srážku
          </Button>
        </fieldset>

        {returnedAmountMinor < 0 ? (
          <div className="mt-4"><Alert tone="warning">Srážky nemohou být vyšší než aktuálně držená kauce.</Alert></div>
        ) : null}
        {errorMessage ? <div className="mt-4"><Alert tone="warning">{errorMessage}</Alert></div> : null}

        <div className="mt-6 flex justify-end gap-3">
          <Button type="button" variant="secondary" disabled={isPending} onClick={onClose}>Zrušit</Button>
          <Button type="submit" disabled={!valid || isPending}>{isPending ? "Uzavíráme…" : "Potvrdit uzavření"}</Button>
        </div>
      </form>
    </Dialog>
  );
}
