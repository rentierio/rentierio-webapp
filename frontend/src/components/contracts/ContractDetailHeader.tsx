import { useState } from "react";

import { Link } from "@tanstack/react-router";

import type { ContractSummary } from "@/api/rentalContracts";
import { ApiRequestError } from "@/api/http";
import { useCancelContract } from "@/api/useCancelContract";
import { useTerminateContract } from "@/api/useTerminateContract";
import { buttonClasses } from "@/components/ui/buttonVariants";
import { ConfirmDialog } from "@/components/ui/ConfirmDialog";
import { StatusBadge } from "@/components/ui/StatusBadge";
import {
  CONTRACT_STATUS_LABELS,
  TEMPORAL_STATE_LABELS,
  TEMPORAL_STATE_TONES,
  formatContractPeriod,
} from "@/components/contracts/contractOptions";
import { TerminateContractDialog } from "@/components/contracts/TerminateContractDialog";
import type { CurrentChargeTotals } from "@/lib/chargeTotals";
import { utcTodayIsoDate } from "@/lib/date";
import { formatMoney, formatMoneyWithoutCurrency } from "@/lib/money";

// `field.message` on an `ApiFieldError` is English and meant for logs, not
// end users (see http.ts's doc comment) — the only field error reachable
// from this page is `terminatedOn`'s two codes, mapped to Czech text here.
const TERMINATED_ON_ERROR_MESSAGES: Record<string, string> = {
  before_start: "Datum ukončení nesmí předcházet datu zahájení nájmu.",
  after_planned_end: "Datum ukončení nesmí být později než plánovaný konec nájmu.",
};

function describeActionError(error: unknown, fallback: string): string {
  if (!(error instanceof ApiRequestError)) {
    return fallback;
  }
  if (error.code === "invalid_contract_transition") {
    return "Tuto akci nelze na aktuální stav smlouvy provést.";
  }
  if (error.code === "contract_has_held_deposit") {
    return "Smlouvu nelze zrušit, dokud je na ní držená kauce.";
  }
  if (error.code === "validation_failed" && error.fields && error.fields.length > 0) {
    const terminatedOnError = error.fields.find((field) => field.field === "terminatedOn");
    if (terminatedOnError) {
      return TERMINATED_ON_ERROR_MESSAGES[terminatedOnError.code] ?? fallback;
    }
    return fallback;
  }
  return fallback;
}

/** The page-chrome title row shown above the tab bar regardless of which
 * tab is active — owns the cancel/terminate actions since those apply to
 * the contract as a whole, not to any one tab. `totals` is `undefined`
 * while the recurring-charges query the shell fetches for it is still
 * pending, in which case the monthly total is simply omitted rather than
 * showing a stale or zero figure — and omitted the same way whenever the
 * contract isn't currently occupying its unit (upcoming/ended/terminated),
 * since a bare "0,00 Kč / měsíc" next to real agreed rent a few cards down
 * reads as broken, not as "nothing due yet". */
export function ContractDetailHeader({
  contract,
  totals,
}: {
  contract: ContractSummary;
  totals: CurrentChargeTotals | undefined;
}) {
  const cancelContract = useCancelContract(contract.id);
  const terminateContract = useTerminateContract(contract.id);

  const [showCancelConfirm, setShowCancelConfirm] = useState(false);
  const [cancelError, setCancelError] = useState<string | null>(null);
  const [showTerminateDialog, setShowTerminateDialog] = useState(false);
  const [terminateError, setTerminateError] = useState<string | null>(null);
  const [terminatedOn, setTerminatedOn] = useState("");

  const isConfirmed = contract.status === "confirmed";
  const canCancel = contract.temporalState === "upcoming";
  const today = utcTodayIsoDate();
  const primaryParty = contract.parties.find((party) => party.isPrimaryContact) ?? contract.parties[0];

  return (
    <div className="flex flex-wrap items-end justify-between gap-x-6 gap-y-3 px-6 pb-4 pt-2">
      <div className="flex flex-col gap-1.5">
        <div className="flex items-center gap-2.5">
          <h1 className="text-2xl font-semibold tracking-tight text-slate-900">
            {contract.propertyName} · {contract.unitName}
          </h1>
          <StatusBadge tone={TEMPORAL_STATE_TONES[contract.temporalState]}>
            {TEMPORAL_STATE_LABELS[contract.temporalState]}
          </StatusBadge>
        </div>
        <p className="text-sm text-slate-500">
          {CONTRACT_STATUS_LABELS[contract.status]} · {formatContractPeriod(contract.startsOn, contract.endsOn)}
          {" "}· splatnost {contract.paymentDueDay}. v měsíci
          {primaryParty ? ` · ${primaryParty.firstName} ${primaryParty.lastName}` : ""}
        </p>
      </div>

      <div className="flex flex-wrap items-start gap-x-6 gap-y-3 sm:items-end sm:justify-end">
        {totals && totals.isContractCurrentlyActive ? (
          // Left-aligned once this wraps onto its own line on a narrow
          // screen (matching every other left-aligned block in this
          // header) — right-aligned only from `sm` up, where it sits
          // beside the title instead of stacking below it.
          <div className="text-left sm:text-right">
            <p className="text-2xl font-semibold text-slate-900">
              {formatMoney(totals.totalMinor, contract.currencyCode)}{" "}
              <span className="text-sm font-normal text-slate-500">/ měsíc</span>
            </p>
            <p className="mt-0.5 text-[13px] text-slate-500">
              {formatMoneyWithoutCurrency(totals.fixedTotalMinor)} pevné ·{" "}
              {formatMoneyWithoutCurrency(totals.settleableTotalMinor)} zálohy
            </p>
          </div>
        ) : null}

        {isConfirmed ? (
          <div className="flex flex-wrap items-center justify-end gap-2.5">
            <Link
              to="/app/contracts/$contractId/edit"
              params={{ contractId: contract.id }}
              className={buttonClasses("secondary")}
            >
              Upravit
            </Link>
            <button
              type="button"
              className={buttonClasses("secondary")}
              onClick={() => {
                setTerminatedOn(today);
                setShowTerminateDialog(true);
              }}
            >
              Ukončit
            </button>
            {canCancel ? (
              <button
                type="button"
                className={buttonClasses("secondary")}
                onClick={() => setShowCancelConfirm(true)}
              >
                Zrušit smlouvu
              </button>
            ) : null}
          </div>
        ) : null}
      </div>

      <ConfirmDialog
        open={showCancelConfirm}
        title="Zrušit smlouvu?"
        confirmLabel="Zrušit smlouvu"
        confirmingLabel="Rušíme…"
        isConfirming={cancelContract.isPending}
        errorMessage={cancelError}
        onCancel={() => {
          setShowCancelConfirm(false);
          setCancelError(null);
        }}
        onConfirm={() => {
          setCancelError(null);
          cancelContract.mutate(undefined, {
            onSuccess: () => setShowCancelConfirm(false),
            onError: (error) =>
              setCancelError(describeActionError(error, "Smlouvu se nepodařilo zrušit.")),
          });
        }}
      >
        Smlouva bude označena jako zrušená — použijte tuto akci, pokud nájem ve skutečnosti nikdy
        nezačal. Pro předčasné ukončení již probíhajícího nájmu použijte volbu „Ukončit“.
      </ConfirmDialog>

      <TerminateContractDialog
        open={showTerminateDialog}
        terminatedOn={terminatedOn}
        onTerminatedOnChange={setTerminatedOn}
        isTerminating={terminateContract.isPending}
        errorMessage={terminateError}
        onCancel={() => {
          setShowTerminateDialog(false);
          setTerminateError(null);
        }}
        onConfirm={(terminatedOn) => {
          setTerminateError(null);
          terminateContract.mutate(terminatedOn, {
            onSuccess: () => setShowTerminateDialog(false),
            onError: (error) =>
              setTerminateError(describeActionError(error, "Smlouvu se nepodařilo ukončit.")),
          });
        }}
      />
    </div>
  );
}
