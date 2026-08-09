import { useState } from "react";

import { Link } from "@tanstack/react-router";

import type {
  ContractSummary,
  ProposeEndsOnChangeInput,
  ProposePaymentDueDayChangeInput,
} from "@/api/rentalContracts";
import { ApiRequestError } from "@/api/http";
import { useCancelPendingEndsOnChange, useProposeEndsOnChange } from "@/api/useEndsOnChange";
import {
  useCancelPendingPaymentDueDayChange,
  useProposePaymentDueDayChange,
} from "@/api/usePaymentDueDayChange";
import { CONTRACT_STATUS_LABELS, formatContractPeriod } from "@/components/contracts/contractOptions";
import { ProposeEndsOnChangeDialog } from "@/components/contracts/ProposeEndsOnChangeDialog";
import { ProposePaymentDueDayChangeDialog } from "@/components/contracts/ProposePaymentDueDayChangeDialog";
import { ConfirmDialog } from "@/components/ui/ConfirmDialog";
import { formatIsoDate } from "@/lib/date";
import { formatMoney } from "@/lib/money";

function describePendingChangeError(error: unknown, fallback: string): string {
  if (!(error instanceof ApiRequestError)) {
    return fallback;
  }
  if (error.code === "invalid_contract_transition") {
    return "Tuto smlouvu již nelze upravit — její stav se mezitím změnil.";
  }
  return fallback;
}

const PENDING_FIELD_ERROR_MESSAGES: Record<string, Record<string, string>> = {
  endsOn: {
    before_start: "Datum nesmí předcházet datu zahájení nájmu.",
    unchanged: "Nové datum se musí lišit od stávajícího konce nájmu.",
  },
  paymentDueDay: {
    out_of_range: "Den splatnosti musí být mezi 1 a 31.",
    unchanged: "Nový den splatnosti se musí lišit od stávajícího.",
  },
  note: {
    required: "Zadejte důvod navržené změny.",
    too_long: "Důvod je příliš dlouhý.",
  },
};

function extractPendingFieldErrors(error: unknown): Record<string, string> | null {
  if (!(error instanceof ApiRequestError) || error.code !== "validation_failed" || !error.fields) {
    return null;
  }
  const mapped: Record<string, string> = {};
  for (const field of error.fields) {
    const message = PENDING_FIELD_ERROR_MESSAGES[field.field]?.[field.code];
    if (message) {
      mapped[field.field] = message;
    }
  }
  return mapped;
}

/** The Přehled tab's "Podmínky smlouvy" card — the design's fixed six
 * fields, plus two conditional ones (skutečné ukončení, poznámka) this
 * codebase already tracked before the redesign and that would otherwise be
 * lost by following the design's field list literally.
 *
 * Once a contract is signed (`status === "confirmed"`), its own
 * `endsOn`/`paymentDueDay` can no longer be edited directly — see
 * CLAUDE.md's "People and rental contracts" section — so this card is
 * where a landlord instead *proposes* a pending change to either field,
 * shown here as an amber preview (mirroring `ChargesSummaryCard`'s own
 * "scheduled change" treatment) until a future amendment-generation
 * feature applies it. Rent has no such flow here: it's already fully
 * handled by the contract's own `rent`-category recurring charge on the
 * Poplatky tab. */
export function ContractTermsCard({ contract }: { contract: ContractSummary }) {
  const proposeEndsOnChange = useProposeEndsOnChange(contract.id);
  const cancelPendingEndsOnChange = useCancelPendingEndsOnChange(contract.id);
  const proposePaymentDueDayChange = useProposePaymentDueDayChange(contract.id);
  const cancelPendingPaymentDueDayChange = useCancelPendingPaymentDueDayChange(contract.id);

  const [endsOnDialogOpen, setEndsOnDialogOpen] = useState(false);
  const [endsOnError, setEndsOnError] = useState<string | null>(null);
  const [endsOnFieldErrors, setEndsOnFieldErrors] = useState<Record<string, string> | null>(null);
  const [cancelEndsOnOpen, setCancelEndsOnOpen] = useState(false);
  const [cancelEndsOnError, setCancelEndsOnError] = useState<string | null>(null);

  const [dueDayDialogOpen, setDueDayDialogOpen] = useState(false);
  const [dueDayError, setDueDayError] = useState<string | null>(null);
  const [dueDayFieldErrors, setDueDayFieldErrors] = useState<Record<string, string> | null>(null);
  const [cancelDueDayOpen, setCancelDueDayOpen] = useState(false);
  const [cancelDueDayError, setCancelDueDayError] = useState<string | null>(null);

  const canProposeChanges = contract.status === "confirmed";

  function submitEndsOnChange(input: ProposeEndsOnChangeInput) {
    setEndsOnError(null);
    setEndsOnFieldErrors(null);
    proposeEndsOnChange.mutate(input, {
      onSuccess: () => setEndsOnDialogOpen(false),
      onError: (error) => {
        setEndsOnError(describePendingChangeError(error, "Změnu se nepodařilo navrhnout."));
        setEndsOnFieldErrors(extractPendingFieldErrors(error));
      },
    });
  }

  function submitPaymentDueDayChange(input: ProposePaymentDueDayChangeInput) {
    setDueDayError(null);
    setDueDayFieldErrors(null);
    proposePaymentDueDayChange.mutate(input, {
      onSuccess: () => setDueDayDialogOpen(false),
      onError: (error) => {
        setDueDayError(describePendingChangeError(error, "Změnu se nepodařilo navrhnout."));
        setDueDayFieldErrors(extractPendingFieldErrors(error));
      },
    });
  }

  return (
    // A plain div here, not `Card`: passing `p-0` to override `Card`'s own
    // `p-6` doesn't actually win the cascade — see
    // RecurringChargesSection.tsx's identical comment.
    <div className="flex flex-col overflow-hidden rounded-lg border border-slate-200 bg-white shadow-sm">
      <div className="flex items-center justify-between border-b border-slate-200 px-5 py-4">
        <h2 className="text-base font-semibold text-slate-900">Podmínky smlouvy</h2>
        {contract.status === "confirmed" ? (
          <Link
            to="/app/contracts/$contractId/edit"
            params={{ contractId: contract.id }}
            className="text-[13px] font-medium text-brand-600 hover:text-brand-700"
          >
            Upravit
          </Link>
        ) : null}
      </div>
      <div className="grid grid-cols-1 gap-x-6 gap-y-4 px-5 py-5 sm:grid-cols-2">
        <div>
          <p className="text-sm text-slate-500">Stav smlouvy</p>
          <p className="text-sm text-slate-900">{CONTRACT_STATUS_LABELS[contract.status]}</p>
        </div>
        <div>
          <p className="text-sm text-slate-500">Doba nájmu</p>
          <p className="text-sm text-slate-900">
            {formatContractPeriod(contract.startsOn, contract.endsOn)}
          </p>
          {contract.pendingEndsOnChange ? (
            <div className="mt-1.5 rounded-md bg-amber-50 px-2 py-1.5">
              <p className="text-xs text-amber-900">
                Navrženo:{" "}
                {contract.pendingEndsOnChange.endsOn
                  ? `do ${formatIsoDate(contract.pendingEndsOnChange.endsOn)}`
                  : "na dobu neurčitou"}
              </p>
              <p className="text-xs text-amber-800">{contract.pendingEndsOnChange.note}</p>
            </div>
          ) : null}
          {canProposeChanges ? (
            <div className="mt-1 flex gap-3">
              {contract.pendingEndsOnChange ? (
                <>
                  <button
                    type="button"
                    className="text-[13px] font-medium text-brand-600 hover:text-brand-700"
                    onClick={() => {
                      setEndsOnError(null);
                      setEndsOnFieldErrors(null);
                      setEndsOnDialogOpen(true);
                    }}
                  >
                    Upravit
                  </button>
                  <button
                    type="button"
                    className="text-[13px] font-medium text-red-600 hover:text-red-700"
                    onClick={() => {
                      setCancelEndsOnError(null);
                      setCancelEndsOnOpen(true);
                    }}
                  >
                    Zrušit
                  </button>
                </>
              ) : (
                <button
                  type="button"
                  className="text-[13px] font-medium text-brand-600 hover:text-brand-700"
                  onClick={() => {
                    setEndsOnError(null);
                    setEndsOnFieldErrors(null);
                    setEndsOnDialogOpen(true);
                  }}
                >
                  Navrhnout změnu
                </button>
              )}
            </div>
          ) : null}
        </div>
        <div>
          <p className="text-sm text-slate-500">Smluvní měsíční nájemné</p>
          <p className="text-sm text-slate-900">
            {formatMoney(contract.monthlyRentAmountMinor, contract.currencyCode)}
          </p>
        </div>
        <div>
          <p className="text-sm text-slate-500">Vratná kauce (požadováno)</p>
          <p className="text-sm text-slate-900">
            {formatMoney(contract.requiredDepositAmountMinor, contract.currencyCode)}
          </p>
        </div>
        <div>
          <p className="text-sm text-slate-500">Den splatnosti</p>
          <p className="text-sm text-slate-900">{contract.paymentDueDay}. den v měsíci</p>
          {contract.pendingPaymentDueDayChange ? (
            <div className="mt-1.5 rounded-md bg-amber-50 px-2 py-1.5">
              <p className="text-xs text-amber-900">
                Navrženo: {contract.pendingPaymentDueDayChange.paymentDueDay}. den v měsíci
              </p>
              <p className="text-xs text-amber-800">{contract.pendingPaymentDueDayChange.note}</p>
            </div>
          ) : null}
          {canProposeChanges ? (
            <div className="mt-1 flex gap-3">
              {contract.pendingPaymentDueDayChange ? (
                <>
                  <button
                    type="button"
                    className="text-[13px] font-medium text-brand-600 hover:text-brand-700"
                    onClick={() => {
                      setDueDayError(null);
                      setDueDayFieldErrors(null);
                      setDueDayDialogOpen(true);
                    }}
                  >
                    Upravit
                  </button>
                  <button
                    type="button"
                    className="text-[13px] font-medium text-red-600 hover:text-red-700"
                    onClick={() => {
                      setCancelDueDayError(null);
                      setCancelDueDayOpen(true);
                    }}
                  >
                    Zrušit
                  </button>
                </>
              ) : (
                <button
                  type="button"
                  className="text-[13px] font-medium text-brand-600 hover:text-brand-700"
                  onClick={() => {
                    setDueDayError(null);
                    setDueDayFieldErrors(null);
                    setDueDayDialogOpen(true);
                  }}
                >
                  Navrhnout změnu
                </button>
              )}
            </div>
          ) : null}
        </div>
        <div>
          <p className="text-sm text-slate-500">Číslo smlouvy</p>
          <p className="text-sm text-slate-900">{contract.contractNumber ?? "—"}</p>
        </div>
        {contract.terminatedOn ? (
          <div>
            <p className="text-sm text-slate-500">Skutečné ukončení</p>
            <p className="text-sm text-slate-900">{formatIsoDate(contract.terminatedOn)}</p>
          </div>
        ) : null}
        {contract.note ? (
          <div className="sm:col-span-2">
            <p className="text-sm text-slate-500">Poznámka</p>
            <p className="text-sm text-slate-900">{contract.note}</p>
          </div>
        ) : null}
      </div>

      {endsOnDialogOpen ? (
        <ProposeEndsOnChangeDialog
          contractStartsOn={contract.startsOn}
          currentEndsOn={contract.endsOn}
          existingPending={contract.pendingEndsOnChange}
          isSubmitting={proposeEndsOnChange.isPending}
          submitError={endsOnError}
          fieldErrors={endsOnFieldErrors}
          onCancel={() => setEndsOnDialogOpen(false)}
          onSubmit={submitEndsOnChange}
          onRequestCancelChange={
            contract.pendingEndsOnChange
              ? () => {
                  setEndsOnDialogOpen(false);
                  setCancelEndsOnError(null);
                  setCancelEndsOnOpen(true);
                }
              : null
          }
        />
      ) : null}

      {cancelEndsOnOpen ? (
        <ConfirmDialog
          open={cancelEndsOnOpen}
          title="Zrušit navrženou změnu doby nájmu?"
          confirmLabel="Zrušit návrh"
          confirmingLabel="Rušíme…"
          cancelLabel="Zavřít"
          isConfirming={cancelPendingEndsOnChange.isPending}
          errorMessage={cancelEndsOnError}
          onCancel={() => setCancelEndsOnOpen(false)}
          onConfirm={() => {
            setCancelEndsOnError(null);
            cancelPendingEndsOnChange.mutate(undefined, {
              onSuccess: () => setCancelEndsOnOpen(false),
              onError: (error) =>
                setCancelEndsOnError(describePendingChangeError(error, "Návrh se nepodařilo zrušit.")),
            });
          }}
        >
          Opravdu zrušit navrženou změnu doby nájmu?
        </ConfirmDialog>
      ) : null}

      {dueDayDialogOpen ? (
        <ProposePaymentDueDayChangeDialog
          currentPaymentDueDay={contract.paymentDueDay}
          existingPending={contract.pendingPaymentDueDayChange}
          isSubmitting={proposePaymentDueDayChange.isPending}
          submitError={dueDayError}
          fieldErrors={dueDayFieldErrors}
          onCancel={() => setDueDayDialogOpen(false)}
          onSubmit={submitPaymentDueDayChange}
          onRequestCancelChange={
            contract.pendingPaymentDueDayChange
              ? () => {
                  setDueDayDialogOpen(false);
                  setCancelDueDayError(null);
                  setCancelDueDayOpen(true);
                }
              : null
          }
        />
      ) : null}

      {cancelDueDayOpen ? (
        <ConfirmDialog
          open={cancelDueDayOpen}
          title="Zrušit navrženou změnu dne splatnosti?"
          confirmLabel="Zrušit návrh"
          confirmingLabel="Rušíme…"
          cancelLabel="Zavřít"
          isConfirming={cancelPendingPaymentDueDayChange.isPending}
          errorMessage={cancelDueDayError}
          onCancel={() => setCancelDueDayOpen(false)}
          onConfirm={() => {
            setCancelDueDayError(null);
            cancelPendingPaymentDueDayChange.mutate(undefined, {
              onSuccess: () => setCancelDueDayOpen(false),
              onError: (error) =>
                setCancelDueDayError(describePendingChangeError(error, "Návrh se nepodařilo zrušit.")),
            });
          }}
        >
          Opravdu zrušit navrženou změnu dne splatnosti?
        </ConfirmDialog>
      ) : null}
    </div>
  );
}
