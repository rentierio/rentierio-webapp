import { useEffect, useRef, useState } from "react";

import type { AllocationPeriod } from "@/api/paymentAllocationPeriods";
import type { Payment, ReallocatePaymentInput } from "@/api/payments";
import { Alert } from "@/components/ui/Alert";
import { Button } from "@/components/ui/Button";
import { Dialog } from "@/components/ui/Dialog";
import { TextareaInput } from "@/components/ui/TextareaInput";
import { TextInput } from "@/components/ui/TextInput";
import { formatIsoDate } from "@/lib/date";
import { formatMinorAsMoney, formatMoney, parseMoneyToMinor } from "@/lib/money";

/** One period's amount input, keyed by `periodStart` — a blank string
 * means "nothing allocated to this period", the same "no zero-amount row"
 * convention the backend's own `payment_allocations` table follows. Always
 * a human-typed decimal string (e.g. "14 500,00"), never a raw minor-unit
 * integer — `parseAllocations` below feeds it through the same
 * `parseMoneyToMinor` every other money input in this app uses. */
type AmountsByPeriod = Record<string, string>;

function initialAmounts(payment: Payment, periods: AllocationPeriod[]): AmountsByPeriod {
  const amounts: AmountsByPeriod = {};
  for (const period of periods) {
    const current = payment.allocations.find((allocation) => allocation.periodStart === period.periodStart);
    amounts[period.periodStart] = current ? formatMinorAsMoney(current.amountMinor) : "";
  }
  return amounts;
}

/** Parses every entered amount, skipping blank periods entirely — returns
 * `null` if any non-blank entry fails to parse as a positive amount. */
function parseAllocations(amounts: AmountsByPeriod): { periodStart: string; amountMinor: number }[] | null {
  const allocations: { periodStart: string; amountMinor: number }[] = [];
  for (const [periodStart, raw] of Object.entries(amounts)) {
    if (raw.trim() === "") continue;
    const amountMinor = parseMoneyToMinor(raw);
    if (amountMinor === null || amountMinor <= 0) return null;
    allocations.push({ periodStart, amountMinor });
  }
  return allocations;
}

export function ReallocatePaymentDialog({
  open,
  payment,
  periods,
  periodsLoading,
  periodsError,
  onRetryPeriods,
  onClose,
  onSubmit,
  isPending,
  errorMessage,
}: {
  open: boolean;
  payment: Payment;
  periods: AllocationPeriod[];
  periodsLoading: boolean;
  periodsError: boolean;
  onRetryPeriods: () => void;
  onClose: () => void;
  onSubmit: (input: ReallocatePaymentInput) => void;
  isPending: boolean;
  errorMessage: string | null;
}) {
  const [reason, setReason] = useState("");
  const [amounts, setAmounts] = useState<AmountsByPeriod>({});
  // `periods` arrives asynchronously (fetched only once the dialog opens),
  // so it's still `[]` on the very first render — seeding `amounts` from a
  // lazy `useState` initializer would freeze it there forever, since React
  // never re-runs that initializer once the real periods land. Seed it
  // exactly once instead, the first time `periods` is non-empty; a `seeded`
  // ref (not a second state variable) guards against re-seeding — and
  // wiping the landlord's in-progress edits — on a later background
  // refetch of the same periods while the dialog is still open.
  const seeded = useRef(false);
  useEffect(() => {
    if (!seeded.current && periods.length > 0) {
      setAmounts(initialAmounts(payment, periods));
      seeded.current = true;
    }
  }, [payment, periods]);

  const parsed = parseAllocations(amounts);
  const totalMinor = parsed?.reduce((sum, entry) => sum + entry.amountMinor, 0) ?? null;
  const remainingMinor = totalMinor === null ? null : payment.amountMinor - totalMinor;
  const valid =
    reason.trim() !== "" &&
    parsed !== null &&
    remainingMinor !== null &&
    remainingMinor >= 0 &&
    periods.length > 0 &&
    !periodsError;

  return (
    <Dialog open={open} onClose={() => { if (!isPending) onClose(); }} title="Přealokovat platbu">
      <form
        onSubmit={(event) => {
          event.preventDefault();
          if (valid && parsed) {
            onSubmit({ reason: reason.trim(), allocations: parsed });
          }
        }}
      >
        <p className="text-sm text-slate-600">
          Platba {formatMoney(payment.amountMinor, payment.currencyCode)} ze dne {formatIsoDate(payment.receivedOn)}.
          Zvolte, na které období se má tato platba počítat.
        </p>
        {periodsLoading ? (
          <p className="mt-4 text-sm text-slate-500">Načítáme dostupná období…</p>
        ) : periodsError ? (
          <div className="mt-4">
            <Alert tone="warning">
              Dostupná období se nepodařilo načíst.{" "}
              <button type="button" className="font-medium underline" onClick={onRetryPeriods}>
                Zkusit znovu
              </button>
            </Alert>
          </div>
        ) : periods.length === 0 ? (
          <div className="mt-4">
            <Alert tone="warning">
              Pro tuto smlouvu ještě nejsou vygenerované žádné předpisy, ke kterým by šlo platbu přiřadit.
            </Alert>
          </div>
        ) : (
          <div className="mt-4 flex flex-col gap-4">
            {periods.map((period) => {
              const ownCurrent =
                payment.allocations.find((allocation) => allocation.periodStart === period.periodStart)
                  ?.amountMinor ?? 0;
              const othersMinor = period.allocatedAmountMinor - ownCurrent;
              return (
                <TextInput
                  key={period.periodStart}
                  label={`Období od ${formatIsoDate(period.periodStart)}`}
                  value={amounts[period.periodStart] ?? ""}
                  onChange={(event) =>
                    setAmounts((prev) => ({ ...prev, [period.periodStart]: event.target.value }))
                  }
                  placeholder="0,00"
                  hint={`Předpis: ${formatMoney(period.expectedAmountMinor, payment.currencyCode)}${
                    othersMinor > 0
                      ? `, již alokováno jinými platbami: ${formatMoney(othersMinor, payment.currencyCode)}`
                      : ""
                  }`}
                />
              );
            })}
            <p className="text-sm text-slate-700">
              {remainingMinor === null
                ? "Zadejte platnou částku pro každé vyplněné období."
                : remainingMinor < 0
                  ? `Součet přesahuje částku platby o ${formatMoney(-remainingMinor, payment.currencyCode)}.`
                  : `Nealokováno zůstane: ${formatMoney(remainingMinor, payment.currencyCode)}.`}
            </p>
          </div>
        )}
        <div className="mt-4">
          <TextareaInput
            label="Důvod přealokace (povinný)"
            value={reason}
            onChange={(event) => setReason(event.target.value)}
          />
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
            {isPending ? "Ukládáme…" : "Uložit přealokaci"}
          </Button>
        </div>
      </form>
    </Dialog>
  );
}
