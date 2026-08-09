import { useState } from "react";

import { useNavigate, useSearch } from "@tanstack/react-router";

import type { Adjustment, CreateAdjustmentInput, EditPlannedAdjustmentInput } from "@/api/adjustments";
import type { ContractSummary } from "@/api/rentalContracts";
import { ApiRequestError } from "@/api/http";
import type { RecurringChargeSummary } from "@/api/recurringCharges";
import { useAdjustments, useCreateAdjustment } from "@/api/useAdjustments";
import { useCreateRecurringCharge } from "@/api/useCreateRecurringCharge";
import { useDeletePlannedAdjustment } from "@/api/useDeletePlannedAdjustment";
import { useDeletePlannedRecurringCharge } from "@/api/useDeletePlannedRecurringCharge";
import { useEditPlannedAdjustment } from "@/api/useEditPlannedAdjustment";
import { useEditPlannedRecurringCharge } from "@/api/useEditPlannedRecurringCharge";
import { useEndRecurringCharge } from "@/api/useEndRecurringCharge";
import { useRecurringCharges } from "@/api/useRecurringCharges";
import { useSupersedeRecurringCharge } from "@/api/useSupersedeRecurringCharge";
import { Alert } from "@/components/ui/Alert";
import { buttonClasses } from "@/components/ui/buttonVariants";
import { ConfirmDialog } from "@/components/ui/ConfirmDialog";
import { EmptyState } from "@/components/ui/EmptyState";
import { StatusBadge } from "@/components/ui/StatusBadge";
import { CreateAdjustmentDialog } from "@/components/obligations/CreateAdjustmentDialog";
import { PlannedAdjustmentEditDialog } from "@/components/obligations/PlannedAdjustmentEditDialog";
import { CreateRecurringChargeDialog } from "@/components/recurringCharges/CreateRecurringChargeDialog";
import { EndRecurringChargeDialog } from "@/components/recurringCharges/EndRecurringChargeDialog";
import { PlannedChargeEditDialog } from "@/components/recurringCharges/PlannedChargeEditDialog";
import { SupersedeRecurringChargeDialog } from "@/components/recurringCharges/SupersedeRecurringChargeDialog";
import { formatChargeCategory, groupChargesByDefinition } from "@/components/recurringCharges/chargeCategoryOptions";
import {
  defaultNewChargeDraft,
  toChargeTermsDraft,
  toCreateChargeInput,
  toSupersedeInput,
} from "@/components/recurringCharges/recurringChargeTermsModel";
import type { ChargeChangeLogAdjustment, ChargeChangeLogChargeChange, ChargeChangeLogEntry } from "@/lib/chargeChangeLog";
import { buildChargeChangeLog, computeChargeTotalMinorOnDate } from "@/lib/chargeChangeLog";
import { computeCurrentChargeTotals } from "@/lib/chargeTotals";
import {
  PERIOD_OPTIONS_COUNT,
  nextPeriodStart,
  periodEndFor,
  periodStartContaining,
  periodStartsFrom,
} from "@/lib/billingPeriods";
import { formatIsoDate, isEffectiveOnDate, todayIsoDate } from "@/lib/date";
import { cn } from "@/lib/cn";
import { formatMoney, formatMoneyWithoutCurrency } from "@/lib/money";

// `field.message` on an `ApiFieldError` is English and meant for logs, not
// end users (see http.ts's doc comment) — only the codes this page can
// actually trigger from user input are mapped to Czech text here, mirroring
// ContractDetailHeader's TERMINATED_ON_ERROR_MESSAGES. Every other field
// (amount, currency, due day) is already validated client-side, so the
// server should not realistically disagree with it.
const FIELD_ERROR_MESSAGES: Record<string, Record<string, string>> = {
  validFrom: {
    before_contract_start: "Datum nesmí předcházet datu zahájení nájmu.",
    not_after_current_version: "Datum musí být později než začátek platnosti stávající verze.",
    not_period_start: "Změna může začít jen od začátku zúčtovacího období.",
  },
  validTo: {
    before_valid_from: "Datum ukončení nesmí předcházet datu začátku platnosti.",
    not_period_end: "Datum ukončení musí být koncem zúčtovacího období.",
  },
  customLabel: {
    required: "Zadejte název vlastního poplatku.",
    not_allowed: "Název lze zadat jen u kategorie „Vlastní poplatek“.",
    too_long: "Název je příliš dlouhý.",
  },
};

function describeChargeActionError(error: unknown, fallback: string): string {
  if (!(error instanceof ApiRequestError)) {
    return fallback;
  }
  switch (error.code) {
    case "contract_cancelled":
      return "Na zrušenou smlouvu nelze poplatek přidat ani upravit.";
    case "recurring_charge_period_conflict":
      return "Zvolené období se překrývá s jinou verzí tohoto poplatku.";
    case "invalid_recurring_charge_transition":
      return "Tento poplatek již nelze upravit — jeho stav se mezitím změnil.";
    case "recurring_charge_version_already_effective":
      return "Tato změna už mezitím začala platit. Upravit ji jde jen novou změnou od dalšího období.";
    case "recurring_charge_not_found":
    case "contract_not_found":
      return "Poplatek nebyl nalezen.";
    default:
      return fallback;
  }
}

function extractChargeFieldErrors(error: unknown): Record<string, string> | null {
  if (!(error instanceof ApiRequestError) || error.code !== "validation_failed" || !error.fields) {
    return null;
  }
  const mapped: Record<string, string> = {};
  for (const field of error.fields) {
    const message = FIELD_ERROR_MESSAGES[field.field]?.[field.code];
    if (message) {
      mapped[field.field] = message;
    }
  }
  return mapped;
}

// `end` has only one field a user can get wrong (`validTo` before the
// version's own `validFrom`, or not a period end — its dialog has no
// react-hook-form of its own, matching TerminateContractDialog's lack of
// one), so its error mapping folds the field-error lookup in rather than
// needing a second `fieldErrors` prop on EndRecurringChargeDialog just for
// one field.
function describeEndChargeError(error: unknown, fallback: string): string {
  return extractChargeFieldErrors(error)?.validTo ?? describeChargeActionError(error, fallback);
}

// Mirrors AdjustmentsSection's own former FIELD_ERROR_MESSAGES — only the
// codes the create/edit forms can actually trigger from user input.
const ADJUSTMENT_FIELD_ERROR_MESSAGES: Record<string, Record<string, string>> = {
  amountMinor: {
    out_of_range: "Zadejte kladnou částku, která nepřekračuje maximální povolenou výši.",
  },
  currencyCode: {
    must_match_contract_currency: "Měna úpravy musí odpovídat měně smlouvy.",
  },
  effectiveOn: {
    before_contract_start: "Datum účinnosti nesmí předcházet datu zahájení nájmu.",
    already_effective: "Tato úprava už mezitím začala platit.",
  },
  reason: {
    required: "Zadejte důvod úpravy.",
    too_long: "Důvod je příliš dlouhý.",
  },
};

function describeAdjustmentActionError(error: unknown, fallback: string): string {
  if (!(error instanceof ApiRequestError)) {
    return fallback;
  }
  switch (error.code) {
    case "contract_cancelled":
      return "Na zrušenou smlouvu nelze úpravu přidat.";
    case "adjustment_already_effective":
      return "Tato úprava už mezitím začala platit. Upravit nebo zrušit ji jde jen do doby, než nabude platnosti.";
    case "adjustment_not_found":
    case "contract_not_found":
      return "Úprava nebyla nalezena.";
    default:
      return fallback;
  }
}

function extractAdjustmentFieldErrors(error: unknown): Record<string, string> | null {
  if (!(error instanceof ApiRequestError) || error.code !== "validation_failed" || !error.fields) {
    return null;
  }
  const mapped: Record<string, string> = {};
  for (const field of error.fields) {
    const message = ADJUSTMENT_FIELD_ERROR_MESSAGES[field.field]?.[field.code];
    if (message) {
      mapped[field.field] = message;
    }
  }
  return mapped;
}

/** The single row in a definition's version list eligible for `/supersede`
 * or `/end` — the backend defines "currently open" purely as
 * `validTo IS NULL`, regardless of whether `validFrom` has arrived yet. */
function findOpenVersion(versions: RecurringChargeSummary[]): RecurringChargeSummary | undefined {
  return versions.find((version) => version.validTo === null);
}

/** The ids of every definition's open version that also hasn't started yet
 * — exactly the set the planned-edit/-delete exception applies to (see
 * CLAUDE.md's "Recurring charges" section). A closed-but-still-future
 * "phantom" row from an old `Změnit`-only chain is deliberately excluded:
 * it's no longer the open version, so the backend would reject an edit/
 * delete on it with `invalid_recurring_charge_transition` anyway. */
function plannedOpenVersionIds(charges: RecurringChargeSummary[], today: string): Set<string> {
  const ids = new Set<string>();
  for (const group of groupChargesByDefinition(charges)) {
    const openVersion = findOpenVersion(group.versions);
    if (openVersion && openVersion.validFrom > today) {
      ids.add(openVersion.id);
    }
  }
  return ids;
}

/** Every not-yet-effective adjustment's id — unlike a charge version, an
 * adjustment has no supersession chain or "open version" concept, so the
 * planned-edit exception simply applies to any adjustment whose
 * `effectiveOn` is still in the future. */
function plannedAdjustmentIds(adjustments: Adjustment[], today: string): Set<string> {
  return new Set(adjustments.filter((adjustment) => adjustment.effectiveOn > today).map((adjustment) => adjustment.id));
}

function chargeCountLabel(count: number): string {
  if (count === 1) {
    return "1 poplatek";
  }
  if (count >= 2 && count <= 4) {
    return `${count} poplatky`;
  }
  return `${count} poplatků`;
}

function formatChargeChangeLine(currencyCode: string, change: ChargeChangeLogChargeChange): string {
  const label = formatChargeCategory(change.category, change.customLabel);
  const type = change.participatesInSettlement ? "záloha" : "pevná platba";
  if (change.kind === "new") {
    return `${label} (${type}) nově ${formatMoney(change.newAmountMinor as number, currencyCode)}`;
  }
  if (change.kind === "ended") {
    return `${label} (${type}) ukončeno`;
  }
  return `${label} (${type}) ${formatMoneyWithoutCurrency(change.oldAmountMinor as number)} → ${formatMoney(
    change.newAmountMinor as number,
    currencyCode,
  )}`;
}

/** A one-off adjustment's own line — never blended with a charge's amounts
 * (see `ChargeChangeLogAdjustment`'s doc comment), so it always shows its
 * own signed amount and reason instead. */
function formatAdjustmentChangeLine(currencyCode: string, change: ChargeChangeLogAdjustment): string {
  const label = change.kind === "debit" ? "Jednorázová úprava (debet)" : "Jednorázová úprava (kredit)";
  const sign = change.kind === "debit" ? "+" : "−";
  return `${label}: ${change.reason} ${sign}${formatMoney(change.amountMinor, currencyCode)}`;
}

/** A single log row, split into two visual modes: a *planned* row
 * (`isPlanned`, `effectiveFrom` still in the future) shows a "Naplánováno"
 * badge and, per line whose target is still eligible for the planned-edit
 * exception (`plannedChargeIds`/`plannedAdjustmentIds`), "Upravit"/"Zrušit"
 * actions; an already-effective row renders exactly as before — muted, no
 * actions. */
function ChangeLogEntryRow({
  entry,
  currencyCode,
  isPlanned,
  plannedChargeIds,
  plannedAdjustmentIds,
  onEditChargeVersion,
  onDeleteChargeVersion,
  onEditAdjustment,
  onDeleteAdjustment,
}: {
  entry: ChargeChangeLogEntry;
  currencyCode: string;
  isPlanned: boolean;
  plannedChargeIds: Set<string>;
  plannedAdjustmentIds: Set<string>;
  onEditChargeVersion: (versionId: string) => void;
  onDeleteChargeVersion: (versionId: string) => void;
  onEditAdjustment: (adjustmentId: string) => void;
  onDeleteAdjustment: (adjustmentId: string) => void;
}) {
  return (
    <div
      role="row"
      className={cn(
        "grid grid-cols-[130px_1fr_150px_170px] items-start gap-5 border-b border-slate-100 px-5 py-3 last:border-b-0",
        isPlanned ? "text-slate-900" : "text-slate-600",
      )}
    >
      <p role="cell" className={cn("text-right text-[13px] font-semibold", isPlanned ? "text-slate-900" : "text-slate-600")}>
        od {formatIsoDate(entry.effectiveFrom)}
      </p>
      <div role="cell" className="flex flex-col gap-1.5 text-sm">
        {entry.isInception ? (
          <p className={isPlanned ? "text-slate-900" : "text-slate-700"}>
            Zahájení nájmu · {chargeCountLabel(entry.chargeCountAtInception ?? 0)}
          </p>
        ) : null}
        {entry.changes.map((change, index) => (
          <div key={index} className="flex flex-wrap items-center gap-2">
            <p className={isPlanned ? "text-slate-900" : "text-slate-700"}>
              {change.logKind === "charge"
                ? formatChargeChangeLine(currencyCode, change)
                : formatAdjustmentChangeLine(currencyCode, change)}
            </p>
            {isPlanned ? <StatusBadge tone="neutral">Naplánováno</StatusBadge> : null}
          </div>
        ))}
      </div>
      <p role="cell" className="whitespace-nowrap text-[13px] text-slate-500">
        celkem {formatMoney(entry.totalMinor, currencyCode)}
      </p>
      <div role="cell" className="flex flex-col items-end gap-1.5">
        {isPlanned
          ? entry.changes.map((change, index) => {
              if (change.logKind === "charge") {
                return change.versionId && plannedChargeIds.has(change.versionId) ? (
                  <div key={index} className="flex gap-3">
                    <button
                      type="button"
                      className="text-[13px] font-medium text-brand-600 hover:text-brand-700"
                      onClick={() => onEditChargeVersion(change.versionId as string)}
                    >
                      Upravit
                    </button>
                    <button
                      type="button"
                      className="text-[13px] font-medium text-red-600 hover:text-red-700"
                      onClick={() => onDeleteChargeVersion(change.versionId as string)}
                    >
                      Zrušit
                    </button>
                  </div>
                ) : (
                  <div key={index} />
                );
              }
              return plannedAdjustmentIds.has(change.adjustmentId) ? (
                <div key={index} className="flex gap-3">
                  <button
                    type="button"
                    className="text-[13px] font-medium text-brand-600 hover:text-brand-700"
                    onClick={() => onEditAdjustment(change.adjustmentId)}
                  >
                    Upravit
                  </button>
                  <button
                    type="button"
                    className="text-[13px] font-medium text-red-600 hover:text-red-700"
                    onClick={() => onDeleteAdjustment(change.adjustmentId)}
                  >
                    Zrušit
                  </button>
                </div>
              ) : (
                <div key={index} />
              );
            })
          : null}
      </div>
    </div>
  );
}

export function RecurringChargesSection({ contract }: { contract: ContractSummary }) {
  const search = useSearch({ from: "/app/contracts/$contractId/poplatky" });
  const navigate = useNavigate({ from: "/app/contracts/$contractId/poplatky" });
  const chargesQuery = useRecurringCharges(contract.id);
  const adjustmentsQuery = useAdjustments(contract.id);
  const createCharge = useCreateRecurringCharge(contract.id);
  const supersedeCharge = useSupersedeRecurringCharge(contract.id);
  const endCharge = useEndRecurringCharge(contract.id);
  const editPlannedCharge = useEditPlannedRecurringCharge(contract.id);
  const deletePlannedCharge = useDeletePlannedRecurringCharge(contract.id);
  const createAdjustment = useCreateAdjustment(contract.id);
  const editPlannedAdjustment = useEditPlannedAdjustment(contract.id);
  const deletePlannedAdjustment = useDeletePlannedAdjustment(contract.id);
  const today = todayIsoDate();

  const [createDialogKey, setCreateDialogKey] = useState(0);
  const [showCreateDialog, setShowCreateDialog] = useState(false);
  const [createError, setCreateError] = useState<string | null>(null);
  const [createFieldErrors, setCreateFieldErrors] = useState<Record<string, string> | null>(null);

  const [supersedeTarget, setSupersedeTarget] = useState<RecurringChargeSummary | null>(null);
  const [supersedeDialogKey, setSupersedeDialogKey] = useState(0);
  const [supersedeError, setSupersedeError] = useState<string | null>(null);
  const [supersedeFieldErrors, setSupersedeFieldErrors] = useState<Record<string, string> | null>(null);

  const [endTarget, setEndTarget] = useState<RecurringChargeSummary | null>(null);
  const [endValidTo, setEndValidTo] = useState("");
  const [endValidToOptions, setEndValidToOptions] = useState<string[]>([]);
  const [endError, setEndError] = useState<string | null>(null);

  const [editPlannedError, setEditPlannedError] = useState<string | null>(null);
  const [cancelPlannedTarget, setCancelPlannedTarget] = useState<RecurringChargeSummary | null>(null);
  const [cancelPlannedError, setCancelPlannedError] = useState<string | null>(null);

  const [createAdjustmentDialogKey, setCreateAdjustmentDialogKey] = useState(0);
  const [showCreateAdjustmentDialog, setShowCreateAdjustmentDialog] = useState(false);
  const [createAdjustmentError, setCreateAdjustmentError] = useState<string | null>(null);
  const [createAdjustmentFieldErrors, setCreateAdjustmentFieldErrors] = useState<Record<string, string> | null>(null);

  const [editingAdjustment, setEditingAdjustment] = useState<Adjustment | null>(null);
  const [editAdjustmentError, setEditAdjustmentError] = useState<string | null>(null);
  const [editAdjustmentFieldErrors, setEditAdjustmentFieldErrors] = useState<Record<string, string> | null>(null);

  const [cancelPlannedAdjustmentTarget, setCancelPlannedAdjustmentTarget] = useState<Adjustment | null>(null);
  const [cancelPlannedAdjustmentError, setCancelPlannedAdjustmentError] = useState<string | null>(null);

  function closeEditVersion() {
    void navigate({ search: (prev) => ({ ...prev, editVersion: undefined }) });
  }

  function openCancelPlanned(target: RecurringChargeSummary) {
    closeEditVersion();
    setCancelPlannedError(null);
    setCancelPlannedTarget(target);
  }

  function openEditAdjustment(target: Adjustment) {
    setEditAdjustmentError(null);
    setEditAdjustmentFieldErrors(null);
    setEditingAdjustment(target);
  }

  function openCancelPlannedAdjustment(target: Adjustment) {
    setEditingAdjustment(null);
    setCancelPlannedAdjustmentError(null);
    setCancelPlannedAdjustmentTarget(target);
  }

  if (chargesQuery.isPending || adjustmentsQuery.isPending) {
    return <p className="text-sm text-slate-500">Načítáme poplatky…</p>;
  }

  if (chargesQuery.isError || adjustmentsQuery.isError) {
    return (
      <Alert tone="warning" title="Poplatky se nepodařilo načíst.">
        <button
          type="button"
          className="font-medium underline"
          onClick={() => {
            void chargesQuery.refetch();
            void adjustmentsQuery.refetch();
          }}
        >
          Zkusit znovu
        </button>
      </Alert>
    );
  }

  const charges = chargesQuery.data.charges;
  const adjustments = adjustmentsQuery.data.adjustments;
  // The "Aktuální poplatky" table shows only what's genuinely effective
  // *today* — a scheduled future change or a brand-new not-yet-started
  // charge doesn't belong here yet (it only appears once its own
  // `validFrom` arrives); a fully-ended definition with no successor no
  // longer belongs here either. Both cases still have their own change-log
  // entry below, which is where "not effective yet"/"no longer effective"
  // context lives now. Filtered up front so a charge list with nothing
  // currently effective correctly shows the empty state instead of a table
  // with a header/footer and zero rows.
  const currentGroups = groupChargesByDefinition(charges).filter((group) =>
    group.versions.some((version) => isEffectiveOnDate(version.validFrom, version.validTo, today)),
  );
  // Cancelling never touches charges or adjustments, so `create`/
  // `supersede` still exist as API actions on a cancelled contract, but
  // both reject it outright (ContractCancelled) — the tenancy never
  // started, so it can never owe a charge or an adjustment either.
  // Offering these buttons there would only ever produce a 409. `end` has
  // no such restriction (closing out a charge that predates a
  // since-cancelled contract is exactly the cleanup it should still
  // allow), so it stays available regardless of status.
  const canCreateFinancialRecords = contract.status !== "cancelled";
  const totals = computeCurrentChargeTotals(contract, charges, today);
  // The table's own footer total: strictly what's effective *today*, never
  // a scheduled-but-not-yet-effective replacement — unlike
  // `computeCurrentChargeTotals` (still used just above for
  // `isContractCurrentlyActive`), which deliberately prefers a
  // definition's open version regardless of date for `ChargesSummaryCard`'s
  // own "od <date>" preview. Gated the same way: a tenancy that isn't
  // occupying today owes nothing, full stop.
  const currentTotalMinor = totals.isContractCurrentlyActive
    ? computeChargeTotalMinorOnDate(contract, charges, today)
    : 0;
  const changeLog = buildChargeChangeLog(contract, charges, adjustments);
  // The most recent entry already in effect today — the change log is
  // sorted newest first, so this is simply the first match; falls back to
  // the (always-present) inception entry for a contract that hasn't
  // started yet.
  const currentEntry = changeLog.find((entry) => entry.effectiveFrom <= today) ?? changeLog[changeLog.length - 1];
  const plannedEntries = changeLog.filter((entry) => entry.effectiveFrom > today);
  const pastEntries = changeLog.filter((entry) => entry.effectiveFrom <= today);
  const plannedChargeIds = plannedOpenVersionIds(charges, today);
  const plannedAdjustmentIdSet = plannedAdjustmentIds(adjustments, today);
  // Only a version that's still genuinely the open, not-yet-started one
  // (`plannedChargeIds`) opens the dialog — a stale `?editVersion=`
  // (already superseded/ended since the link was shared, or simply
  // malformed) silently does nothing, the same "malformed search param"
  // treatment every other URL-driven dialog in this app already gives.
  const editingVersion = search.editVersion
    ? (charges.find((charge) => charge.id === search.editVersion && plannedChargeIds.has(charge.id)) ?? null)
    : null;

  const createDefaultValidFrom = periodStartContaining(
    contract.startsOn,
    today > contract.startsOn ? today : contract.startsOn,
  );

  return (
    <div className="flex flex-col gap-4">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div>
          <h2 className="text-base font-semibold text-slate-900">Poplatky</h2>
          {!totals.isContractCurrentlyActive ? (
            <p className="text-[13px] text-slate-500">
              Smlouva aktuálně neprobíhá, poplatky se momentálně neúčtují.
            </p>
          ) : currentEntry ? (
            <p className="text-[13px] text-slate-500">
              Platné od {formatIsoDate(currentEntry.effectiveFrom)} ·{" "}
              {formatMoney(currentEntry.totalMinor, contract.currencyCode)} měsíčně
            </p>
          ) : null}
        </div>
        {canCreateFinancialRecords ? (
          <button
            type="button"
            className={buttonClasses("secondary")}
            onClick={() => {
              setCreateDialogKey((key) => key + 1);
              setCreateError(null);
              setCreateFieldErrors(null);
              setShowCreateDialog(true);
            }}
          >
            Přidat poplatek
          </button>
        ) : null}
      </div>

      {currentGroups.length === 0 ? (
        <EmptyState
          title="Zatím žádné poplatky"
          description="Přidejte nájemné nebo služby, které si tento nájemce platí."
        />
      ) : (
        // A plain div here, not `Card`: Tailwind gives `.p-6` (Card's own
        // default) and a `p-0` override equal specificity, and `.p-6`
        // happens to be generated later in the compiled stylesheet, so
        // `className="p-0"` never actually wins the cascade — the table
        // would render with an unwanted 24px whitespace border on every
        // side. `overflow-hidden` on the outer element clips the header's
        // rounded corners; `overflow-x-auto` lives on the inner scrolling
        // wrapper instead, so the two don't fight each other.
        <div className="overflow-hidden rounded-lg border border-slate-200 bg-white shadow-sm">
          <div className="overflow-x-auto">
          <div role="table" aria-label="Aktuální poplatky" className="min-w-[640px]">
            <div
              role="row"
              className="grid grid-cols-[1fr_150px_150px_150px] border-b border-slate-200 bg-slate-50 px-5 py-2 text-xs font-medium uppercase tracking-[0.04em] text-slate-500"
            >
              <span role="columnheader">Poplatek</span>
              <span role="columnheader">Typ</span>
              <span role="columnheader" className="text-right">
                Částka
              </span>
              <span role="columnheader" aria-hidden="true" />
            </div>
            {currentGroups.map((group) => {
              // Never undefined: `currentGroups` already filtered to only
              // groups with a version effective today.
              const version = group.versions.find((candidate) =>
                isEffectiveOnDate(candidate.validFrom, candidate.validTo, today),
              ) as RecurringChargeSummary;
              const openVersion = findOpenVersion(group.versions);
              const groupKey = `${group.category}:${group.customLabel ?? ""}`;

              return (
                <div
                  key={groupKey}
                  role="row"
                  className="grid grid-cols-[1fr_150px_150px_150px] items-center border-b border-slate-100 px-5 py-[11px] text-sm"
                >
                  <span role="cell" className="text-slate-900">
                    {formatChargeCategory(group.category, group.customLabel)}
                    {group.category === "rent" ? (
                      <span className="ml-2 text-[13px] text-slate-500">ze smlouvy</span>
                    ) : null}
                  </span>
                  <span role="cell" className="text-slate-500">
                    {version.participatesInSettlement ? "Záloha" : "Pevná platba"}
                  </span>
                  <span role="cell" className="text-right text-slate-900">
                    {formatMoney(version.amountMinor, version.currencyCode)}
                  </span>
                  <span role="cell" className="flex items-center justify-end gap-3">
                    {openVersion ? (
                      <>
                        {canCreateFinancialRecords ? (
                          <button
                            type="button"
                            className="text-[13px] font-medium text-brand-600 hover:text-brand-700"
                            onClick={() => {
                              setSupersedeTarget(openVersion);
                              setSupersedeDialogKey((key) => key + 1);
                              setSupersedeError(null);
                              setSupersedeFieldErrors(null);
                            }}
                          >
                            Změnit
                          </button>
                        ) : null}
                        <button
                          type="button"
                          className="text-[13px] font-medium text-brand-600 hover:text-brand-700"
                          onClick={() => {
                            const earliestSelectable =
                              today > openVersion.validFrom ? today : openVersion.validFrom;
                            const periodStart = periodStartContaining(contract.startsOn, earliestSelectable);
                            const options = periodStartsFrom(
                              contract.startsOn,
                              periodStart,
                              PERIOD_OPTIONS_COUNT,
                            ).map((start) => periodEndFor(contract.startsOn, start));
                            setEndTarget(openVersion);
                            setEndValidToOptions(options);
                            setEndValidTo(options[0] ?? "");
                            setEndError(null);
                          }}
                        >
                          Ukončit
                        </button>
                      </>
                    ) : null}
                  </span>
                </div>
              );
            })}
            <div
              role="row"
              className="grid grid-cols-[1fr_150px_150px_150px] bg-slate-50 px-5 py-3 text-sm font-semibold text-slate-900"
            >
              <span role="cell">Celkem měsíčně</span>
              <span role="cell" />
              <span role="cell" className="text-right">
                {formatMoney(currentTotalMinor, contract.currencyCode)}
              </span>
              <span role="cell" />
            </div>
          </div>
          </div>
        </div>
      )}

      {/* The heading sits outside the table, exactly like "Poplatky"
          above — not inside a shared bordered box with it. */}
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div>
          <h2 className="text-base font-semibold text-slate-900">Historie změn</h2>
          <p className="text-[13px] text-slate-500">Změna platí vždy od začátku zúčtovacího období.</p>
        </div>
        {canCreateFinancialRecords ? (
          <button
            type="button"
            className={buttonClasses("secondary")}
            onClick={() => {
              setCreateAdjustmentDialogKey((key) => key + 1);
              setCreateAdjustmentError(null);
              setCreateAdjustmentFieldErrors(null);
              setShowCreateAdjustmentDialog(true);
            }}
          >
            Přidat úpravu
          </button>
        ) : null}
      </div>

      {/* Same role="table"/role="row" grid-div pattern (and colors,
          padding, typography) as the "Aktuální poplatky" table above —
          including its own column-header row — not a Card. */}
      <div className="overflow-hidden rounded-lg border border-slate-200 bg-white shadow-sm">
        <div className="overflow-x-auto">
          <div role="table" aria-label="Historie změn" className="min-w-[640px]">
            <div
              role="row"
              className="grid grid-cols-[130px_1fr_150px_170px] gap-5 border-b border-slate-200 bg-slate-50 px-5 py-2 text-xs font-medium uppercase tracking-[0.04em] text-slate-500"
            >
              <span role="columnheader" className="text-right">
                Datum
              </span>
              <span role="columnheader">Změna</span>
              <span role="columnheader" className="text-right">
                Celkem
              </span>
              <span role="columnheader" aria-hidden="true" />
            </div>
            {plannedEntries.map((entry) => (
              <ChangeLogEntryRow
                key={entry.effectiveFrom}
                entry={entry}
                currencyCode={contract.currencyCode}
                isPlanned
                plannedChargeIds={plannedChargeIds}
                plannedAdjustmentIds={plannedAdjustmentIdSet}
                onEditChargeVersion={(versionId) =>
                  void navigate({ search: (prev) => ({ ...prev, editVersion: versionId }) })
                }
                onDeleteChargeVersion={(versionId) => {
                  const target = charges.find((charge) => charge.id === versionId);
                  if (target) {
                    openCancelPlanned(target);
                  }
                }}
                onEditAdjustment={(adjustmentId) => {
                  const target = adjustments.find((adjustment) => adjustment.id === adjustmentId);
                  if (target) {
                    openEditAdjustment(target);
                  }
                }}
                onDeleteAdjustment={(adjustmentId) => {
                  const target = adjustments.find((adjustment) => adjustment.id === adjustmentId);
                  if (target) {
                    openCancelPlannedAdjustment(target);
                  }
                }}
              />
            ))}
            {/* A boundary, not a group header — shown even when one side is
                empty, so "nothing planned yet"/"everything already applied"
                are both visible states rather than the divider only
                appearing once there's something on both sides of it. */}
            <div className="flex items-center gap-3 border-b border-slate-100 bg-slate-50 px-5 py-2">
              <span className="text-xs font-medium uppercase tracking-[0.04em] text-slate-500">
                Dnes {formatIsoDate(today)}
              </span>
              <span className="h-px flex-1 bg-slate-200" />
              <span className="text-xs text-slate-400">níže už začalo platit</span>
            </div>
            {pastEntries.map((entry) => (
              <ChangeLogEntryRow
                key={entry.effectiveFrom}
                entry={entry}
                currencyCode={contract.currencyCode}
                isPlanned={false}
                plannedChargeIds={plannedChargeIds}
                plannedAdjustmentIds={plannedAdjustmentIdSet}
                onEditChargeVersion={() => {}}
                onDeleteChargeVersion={() => {}}
                onEditAdjustment={() => {}}
                onDeleteAdjustment={() => {}}
              />
            ))}
          </div>
        </div>
      </div>
      <p className="text-[13px] text-slate-500">
        Nad čarou jde změna přepsat nebo zrušit beze stopy. Pod čarou už se opravuje jen novou změnou od dalšího
        období.
      </p>

      <CreateRecurringChargeDialog
        key={createDialogKey}
        open={showCreateDialog}
        currencyCode={contract.currencyCode}
        contractStartsOn={contract.startsOn}
        defaultValues={defaultNewChargeDraft(contract.paymentDueDay, createDefaultValidFrom)}
        isSubmitting={createCharge.isPending}
        submitError={createError}
        fieldErrors={createFieldErrors}
        onCancel={() => setShowCreateDialog(false)}
        onSubmit={(draft) => {
          setCreateError(null);
          setCreateFieldErrors(null);
          createCharge.mutate(toCreateChargeInput(contract.currencyCode, draft), {
            onSuccess: () => setShowCreateDialog(false),
            onError: (error) => {
              setCreateError(describeChargeActionError(error, "Poplatek se nepodařilo přidat."));
              setCreateFieldErrors(extractChargeFieldErrors(error));
            },
          });
        }}
      />

      {supersedeTarget ? (
        <SupersedeRecurringChargeDialog
          key={`${supersedeTarget.id}:${supersedeDialogKey}`}
          open={supersedeTarget !== null}
          title={`Upravit poplatek: ${formatChargeCategory(supersedeTarget.category, supersedeTarget.customLabel)}`}
          currencyCode={contract.currencyCode}
          contractStartsOn={contract.startsOn}
          defaultValues={{
            ...toChargeTermsDraft(supersedeTarget),
            // "The nearest period that hasn't started yet" — the period
            // after whichever one contains today, or after the one
            // containing the existing version's own validFrom if that's
            // later (a charge already scheduled to start in the future can
            // still be edited again before it ever takes effect; defaulting
            // to a period at or before its own start would be rejected by
            // `validate_supersession`'s "strictly after" rule).
            validFrom: nextPeriodStart(
              contract.startsOn,
              periodStartContaining(
                contract.startsOn,
                today > supersedeTarget.validFrom ? today : supersedeTarget.validFrom,
              ),
            ),
          }}
          isSubmitting={supersedeCharge.isPending}
          submitError={supersedeError}
          fieldErrors={supersedeFieldErrors}
          onCancel={() => setSupersedeTarget(null)}
          onSubmit={(draft) => {
            setSupersedeError(null);
            setSupersedeFieldErrors(null);
            supersedeCharge.mutate(
              {
                chargeId: supersedeTarget.id,
                input: toSupersedeInput(contract.currencyCode, draft),
              },
              {
                onSuccess: () => setSupersedeTarget(null),
                onError: (error) => {
                  setSupersedeError(describeChargeActionError(error, "Poplatek se nepodařilo upravit."));
                  setSupersedeFieldErrors(extractChargeFieldErrors(error));
                },
              },
            );
          }}
        />
      ) : null}

      {endTarget ? (
        <EndRecurringChargeDialog
          open={endTarget !== null}
          title={`Ukončit poplatek: ${formatChargeCategory(endTarget.category, endTarget.customLabel)}?`}
          validTo={endValidTo}
          validToOptions={endValidToOptions}
          onValidToChange={setEndValidTo}
          isEnding={endCharge.isPending}
          errorMessage={endError}
          onCancel={() => setEndTarget(null)}
          onConfirm={(validTo) => {
            setEndError(null);
            endCharge.mutate(
              { chargeId: endTarget.id, validTo },
              {
                onSuccess: () => setEndTarget(null),
                onError: (error) =>
                  setEndError(describeEndChargeError(error, "Poplatek se nepodařilo ukončit.")),
              },
            );
          }}
        />
      ) : null}

      {editingVersion ? (
        <PlannedChargeEditDialog
          key={editingVersion.id}
          target={editingVersion}
          contract={contract}
          charges={charges}
          today={today}
          isSubmitting={editPlannedCharge.isPending}
          submitError={editPlannedError}
          onCancel={closeEditVersion}
          onRequestCancelChange={() => openCancelPlanned(editingVersion)}
          onSubmit={({ amountMinor, validFrom }) => {
            setEditPlannedError(null);
            editPlannedCharge.mutate(
              { chargeId: editingVersion.id, input: { amountMinor, validFrom } },
              {
                onSuccess: () => closeEditVersion(),
                onError: (error) =>
                  setEditPlannedError(describeChargeActionError(error, "Změnu se nepodařilo uložit.")),
              },
            );
          }}
        />
      ) : null}

      {cancelPlannedTarget ? (
        <ConfirmDialog
          open={cancelPlannedTarget !== null}
          title="Zrušit naplánovanou změnu?"
          confirmLabel="Zrušit změnu"
          confirmingLabel="Rušíme…"
          cancelLabel="Zavřít"
          isConfirming={deletePlannedCharge.isPending}
          errorMessage={cancelPlannedError}
          onCancel={() => setCancelPlannedTarget(null)}
          onConfirm={() => {
            setCancelPlannedError(null);
            deletePlannedCharge.mutate(cancelPlannedTarget.id, {
              onSuccess: () => setCancelPlannedTarget(null),
              onError: (error) =>
                setCancelPlannedError(describeChargeActionError(error, "Změnu se nepodařilo zrušit.")),
            });
          }}
        >
          Opravdu zrušit naplánovanou změnu? V historii po ní nezůstane stopa.
        </ConfirmDialog>
      ) : null}

      <CreateAdjustmentDialog
        key={createAdjustmentDialogKey}
        open={showCreateAdjustmentDialog}
        currencyCode={contract.currencyCode}
        contractStartsOn={contract.startsOn}
        isSubmitting={createAdjustment.isPending}
        submitError={createAdjustmentError}
        fieldErrors={createAdjustmentFieldErrors}
        onCancel={() => setShowCreateAdjustmentDialog(false)}
        onSubmit={(input: CreateAdjustmentInput) => {
          setCreateAdjustmentError(null);
          setCreateAdjustmentFieldErrors(null);
          createAdjustment.mutate(input, {
            onSuccess: () => setShowCreateAdjustmentDialog(false),
            onError: (error) => {
              setCreateAdjustmentError(describeAdjustmentActionError(error, "Úpravu se nepodařilo uložit."));
              setCreateAdjustmentFieldErrors(extractAdjustmentFieldErrors(error));
            },
          });
        }}
      />

      {editingAdjustment ? (
        <PlannedAdjustmentEditDialog
          key={editingAdjustment.id}
          target={editingAdjustment}
          contractStartsOn={contract.startsOn}
          currencyCode={contract.currencyCode}
          isSubmitting={editPlannedAdjustment.isPending}
          submitError={editAdjustmentError}
          fieldErrors={editAdjustmentFieldErrors}
          onCancel={() => setEditingAdjustment(null)}
          onRequestCancelChange={() => openCancelPlannedAdjustment(editingAdjustment)}
          onSubmit={(input: EditPlannedAdjustmentInput) => {
            setEditAdjustmentError(null);
            setEditAdjustmentFieldErrors(null);
            editPlannedAdjustment.mutate(
              { adjustmentId: editingAdjustment.id, input },
              {
                onSuccess: () => setEditingAdjustment(null),
                onError: (error) => {
                  setEditAdjustmentError(describeAdjustmentActionError(error, "Úpravu se nepodařilo uložit."));
                  setEditAdjustmentFieldErrors(extractAdjustmentFieldErrors(error));
                },
              },
            );
          }}
        />
      ) : null}

      {cancelPlannedAdjustmentTarget ? (
        <ConfirmDialog
          open={cancelPlannedAdjustmentTarget !== null}
          title="Zrušit naplánovanou úpravu?"
          confirmLabel="Zrušit úpravu"
          confirmingLabel="Rušíme…"
          cancelLabel="Zavřít"
          isConfirming={deletePlannedAdjustment.isPending}
          errorMessage={cancelPlannedAdjustmentError}
          onCancel={() => setCancelPlannedAdjustmentTarget(null)}
          onConfirm={() => {
            setCancelPlannedAdjustmentError(null);
            deletePlannedAdjustment.mutate(cancelPlannedAdjustmentTarget.id, {
              onSuccess: () => setCancelPlannedAdjustmentTarget(null),
              onError: (error) =>
                setCancelPlannedAdjustmentError(describeAdjustmentActionError(error, "Úpravu se nepodařilo zrušit.")),
            });
          }}
        >
          Opravdu zrušit naplánovanou úpravu? V historii po ní nezůstane stopa.
        </ConfirmDialog>
      ) : null}
    </div>
  );
}
