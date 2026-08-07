import { useState } from "react";

import { Link, useParams } from "@tanstack/react-router";

import { ApiRequestError } from "@/api/http";
import { useCancelContract } from "@/api/useCancelContract";
import { useContractDetail } from "@/api/useContractDetail";
import { useTerminateContract } from "@/api/useTerminateContract";
import { Alert } from "@/components/ui/Alert";
import { buttonClasses } from "@/components/ui/buttonVariants";
import { Card } from "@/components/ui/Card";
import { ConfirmDialog } from "@/components/ui/ConfirmDialog";
import { PageHeading } from "@/components/ui/PageHeading";
import { StatusBadge } from "@/components/ui/StatusBadge";
import {
  CONTRACT_STATUS_LABELS,
  formatContractPeriod,
  TEMPORAL_STATE_LABELS,
  TEMPORAL_STATE_TONES,
} from "@/components/contracts/contractOptions";
import { TerminateContractDialog } from "@/components/contracts/TerminateContractDialog";
import { RecurringChargesSection } from "@/components/recurringCharges/RecurringChargesSection";
import { DepositLedgerSection } from "@/components/contracts/DepositLedgerSection";
import { AdjustmentsSection } from "@/components/obligations/AdjustmentsSection";
import { ObligationTimelineSection } from "@/components/obligations/ObligationTimelineSection";
import { formatIsoDate, utcTodayIsoDate } from "@/lib/date";
import { formatMoney } from "@/lib/money";

// `field.message` on an `ApiFieldError` is English and meant for logs, not
// end users (see http.ts's doc comment) — the only field error reachable
// from this page is `terminatedOn`'s two codes, mapped to Czech text here
// rather than ever showing the raw message.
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

export function ContractDetailPage() {
  const { contractId } = useParams({ from: "/app/contracts/$contractId" });
  const contractQuery = useContractDetail(contractId);
  const cancelContract = useCancelContract(contractId);
  const terminateContract = useTerminateContract(contractId);

  const [showCancelConfirm, setShowCancelConfirm] = useState(false);
  const [cancelError, setCancelError] = useState<string | null>(null);
  const [showTerminateDialog, setShowTerminateDialog] = useState(false);
  const [terminateError, setTerminateError] = useState<string | null>(null);
  const [terminatedOn, setTerminatedOn] = useState("");

  if (contractQuery.isPending) {
    return <p className="text-sm text-slate-500">Načítáme smlouvu…</p>;
  }

  if (contractQuery.isError) {
    const notFound = contractQuery.error.code === "contract_not_found";
    return (
      <Alert tone="warning" title={notFound ? "Tato smlouva nebyla nalezena." : "Smlouvu se nepodařilo načíst."}>
        <div className="flex items-center justify-between gap-4">
          <Link to="/app/contracts" className="font-medium underline">
            Zpět na seznam smluv
          </Link>
          {notFound ? null : (
            <button
              type="button"
              className="font-medium underline"
              onClick={() => void contractQuery.refetch()}
            >
              Zkusit znovu
            </button>
          )}
        </div>
      </Alert>
    );
  }

  const contract = contractQuery.data;
  const isConfirmed = contract.status === "confirmed";
  const canCancel = contract.temporalState === "upcoming";
  const today = utcTodayIsoDate();
  const depositClosingEnd = contract.status === "terminated" ? contract.terminatedOn : contract.endsOn;
  const canCloseDeposit = depositClosingEnd !== null && depositClosingEnd < today;

  return (
    <div className="flex flex-col gap-6">
      <div className="flex flex-wrap items-start justify-between gap-4">
        <PageHeading
          title={`${contract.propertyName} · ${contract.unitName}`}
          description={contract.contractNumber ? `Číslo smlouvy: ${contract.contractNumber}` : undefined}
        />
        <div className="flex items-center gap-3">
          <StatusBadge tone={TEMPORAL_STATE_TONES[contract.temporalState]}>
            {TEMPORAL_STATE_LABELS[contract.temporalState]}
          </StatusBadge>
          {isConfirmed ? (
            <>
              <Link
                to="/app/contracts/$contractId/edit"
                params={{ contractId }}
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
            </>
          ) : null}
        </div>
      </div>

      <Card className="grid gap-4 sm:grid-cols-2">
        <div>
          <p className="text-sm text-slate-500">Stav smlouvy</p>
          <p className="text-sm text-slate-900">{CONTRACT_STATUS_LABELS[contract.status]}</p>
        </div>
        <div>
          <p className="text-sm text-slate-500">Doba nájmu</p>
          <p className="text-sm text-slate-900">
            {formatContractPeriod(contract.startsOn, contract.endsOn)}
          </p>
        </div>
        {contract.terminatedOn ? (
          <div>
            <p className="text-sm text-slate-500">Skutečné ukončení</p>
            <p className="text-sm text-slate-900">{formatIsoDate(contract.terminatedOn)}</p>
          </div>
        ) : null}
        <div>
          <p className="text-sm text-slate-500">Měsíční nájemné</p>
          <p className="text-sm text-slate-900">
            {formatMoney(contract.monthlyRentAmountMinor, contract.currencyCode)}
          </p>
        </div>
        <div>
          <p className="text-sm text-slate-500">Vratná kauce</p>
          <p className="text-sm text-slate-900">
            {formatMoney(contract.requiredDepositAmountMinor, contract.currencyCode)}
          </p>
        </div>
        <div>
          <p className="text-sm text-slate-500">Den splatnosti</p>
          <p className="text-sm text-slate-900">{contract.paymentDueDay}. den v měsíci</p>
        </div>
        {contract.note ? (
          <div className="sm:col-span-2">
            <p className="text-sm text-slate-500">Poznámka</p>
            <p className="text-sm text-slate-900">{contract.note}</p>
          </div>
        ) : null}
      </Card>

      <RecurringChargesSection contract={contract} />

      <DepositLedgerSection
        contractId={contractId}
        canRecord={contract.status !== "cancelled"}
        canClose={canCloseDeposit}
        closingEarliestDate={depositClosingEnd ?? today}
      />

      <ObligationTimelineSection
        contractId={contractId}
        currencyCode={contract.currencyCode}
        canGenerate={contract.status !== "cancelled"}
      />

      <AdjustmentsSection
        contractId={contractId}
        currencyCode={contract.currencyCode}
        canRecord={contract.status !== "cancelled"}
      />

      <div>
        <h2 className="text-lg font-semibold text-slate-900">Nájemníci</h2>
      </div>
      <ul className="flex flex-col gap-3">
        {contract.parties.map((party) => (
          <li key={party.personId}>
            <Card className="flex items-center justify-between gap-3">
              <Link
                to="/app/people/$personId"
                params={{ personId: party.personId }}
                className="font-medium text-brand-700 hover:underline"
              >
                {party.firstName} {party.lastName}
              </Link>
              <div className="flex items-center gap-2">
                {party.isPrimaryContact ? <StatusBadge tone="positive">Hlavní kontakt</StatusBadge> : null}
                {party.personStatus !== "active" ? (
                  <StatusBadge tone="neutral">Archivováno</StatusBadge>
                ) : null}
              </div>
            </Card>
          </li>
        ))}
      </ul>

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
