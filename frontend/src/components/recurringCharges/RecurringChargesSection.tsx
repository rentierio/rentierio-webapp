import { Fragment, useState } from "react";

import type { ContractSummary } from "@/api/rentalContracts";
import { ApiRequestError } from "@/api/http";
import type { RecurringChargeSummary } from "@/api/recurringCharges";
import { useCreateRecurringCharge } from "@/api/useCreateRecurringCharge";
import { useEndRecurringCharge } from "@/api/useEndRecurringCharge";
import { useRecurringCharges } from "@/api/useRecurringCharges";
import { useSupersedeRecurringCharge } from "@/api/useSupersedeRecurringCharge";
import { Alert } from "@/components/ui/Alert";
import { buttonClasses } from "@/components/ui/buttonVariants";
import { Card } from "@/components/ui/Card";
import { EmptyState } from "@/components/ui/EmptyState";
import { StatusBadge } from "@/components/ui/StatusBadge";
import { CreateRecurringChargeDialog } from "@/components/recurringCharges/CreateRecurringChargeDialog";
import { EndRecurringChargeDialog } from "@/components/recurringCharges/EndRecurringChargeDialog";
import { SupersedeRecurringChargeDialog } from "@/components/recurringCharges/SupersedeRecurringChargeDialog";
import {
  findScheduledChange,
  formatChargeCategory,
  groupChargesByDefinition,
} from "@/components/recurringCharges/chargeCategoryOptions";
import {
  defaultNewChargeDraft,
  toChargeTermsDraft,
  toCreateChargeInput,
  toSupersedeInput,
} from "@/components/recurringCharges/recurringChargeTermsModel";
import { addDaysToIsoDate, formatIsoDate, isEffectiveOnDate, todayIsoDate } from "@/lib/date";
import { computeCurrentChargeTotals } from "@/lib/chargeTotals";
import { formatMoney } from "@/lib/money";

// `field.message` on an `ApiFieldError` is English and meant for logs, not
// end users (see http.ts's doc comment) — only the codes this page can
// actually trigger from user input are mapped to Czech text here, mirroring
// ContractDetailPage's TERMINATED_ON_ERROR_MESSAGES. Every other field
// (amount, currency, due day) is already validated client-side, so the
// server should not realistically disagree with it.
const FIELD_ERROR_MESSAGES: Record<string, Record<string, string>> = {
  validFrom: {
    before_contract_start: "Datum nesmí předcházet datu zahájení nájmu.",
    not_after_current_version: "Datum musí být později než začátek platnosti stávající verze.",
  },
  validTo: {
    before_valid_from: "Datum ukončení nesmí předcházet datu začátku platnosti.",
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
// version's own `validFrom` — its dialog has no `min` on the date input,
// matching TerminateContractDialog's own lack of one), so its error
// mapping folds the field-error lookup in rather than needing a second
// `fieldErrors` prop on EndRecurringChargeDialog just for one field.
function describeEndChargeError(error: unknown, fallback: string): string {
  return extractChargeFieldErrors(error)?.validTo ?? describeChargeActionError(error, fallback);
}

/** The single row in a definition's version list eligible for `/supersede`
 * or `/end` — the backend defines "currently open" purely as
 * `validTo IS NULL`, regardless of whether `validFrom` has arrived yet. */
function findOpenVersion(versions: RecurringChargeSummary[]): RecurringChargeSummary | undefined {
  return versions.find((version) => version.validTo === null);
}

function versionStateBadge(version: RecurringChargeSummary, today: string) {
  if (version.validTo !== null) {
    return <StatusBadge tone="neutral">Historie</StatusBadge>;
  }
  if (version.validFrom <= today) {
    return <StatusBadge tone="positive">Aktuální</StatusBadge>;
  }
  return <StatusBadge tone="neutral">Od {formatIsoDate(version.validFrom)}</StatusBadge>;
}

function formatChargePeriod(validFrom: string, validTo: string | null): string {
  const end = validTo ? formatIsoDate(validTo) : "neurčito";
  return `${formatIsoDate(validFrom)} – ${end}`;
}

export function RecurringChargesSection({ contract }: { contract: ContractSummary }) {
  const chargesQuery = useRecurringCharges(contract.id);
  const createCharge = useCreateRecurringCharge(contract.id);
  const supersedeCharge = useSupersedeRecurringCharge(contract.id);
  const endCharge = useEndRecurringCharge(contract.id);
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
  const [endError, setEndError] = useState<string | null>(null);

  if (chargesQuery.isPending) {
    return <p className="text-sm text-slate-500">Načítáme poplatky…</p>;
  }

  if (chargesQuery.isError) {
    return (
      <Alert tone="warning" title="Poplatky se nepodařilo načíst.">
        <button
          type="button"
          className="font-medium underline"
          onClick={() => void chargesQuery.refetch()}
        >
          Zkusit znovu
        </button>
      </Alert>
    );
  }

  const groups = groupChargesByDefinition(chargesQuery.data.charges);
  // Cancelling never touches charges, so `create`/`supersede` still exist
  // as API actions on a cancelled contract, but both reject it outright
  // (ContractCancelled) — the tenancy never started, so it can never owe a
  // charge. Offering these buttons there would only ever produce a 409.
  // `end` has no such restriction (closing out a charge that predates a
  // since-cancelled contract is exactly the cleanup it should still
  // allow), so it stays available regardless of status.
  const canCreateOrSupersedeCharges = contract.status !== "cancelled";
  const { isContractCurrentlyActive, rentEffectiveToday, ...todayTotals } = computeCurrentChargeTotals(
    contract,
    chargesQuery.data.charges,
    today,
  );
  // When a charge has a scheduled future change, its row already shows the
  // *new* amount (old struck through) rather than what's effective today —
  // so the totals card below must total the same "once scheduled changes
  // land" state, or it would silently disagree with what the rows above it
  // display. Reusing `computeCurrentChargeTotals` with the earliest
  // scheduled change's own date as the cutoff resolves each group to
  // whichever version is effective *then*, which for an already-open
  // future version is exactly its new terms.
  const scheduledChanges = groups
    .map((group) => findScheduledChange(group, today))
    .filter((change) => change !== null);
  const earliestChangeDate =
    scheduledChanges.length > 0
      ? scheduledChanges.reduce((earliest, change) =>
          change.changeDate < earliest.changeDate ? change : earliest,
        ).changeDate
      : null;
  const { fixedTotalMinor: fixedTotal, settleableTotalMinor: settleableTotal } = earliestChangeDate
    ? computeCurrentChargeTotals(contract, chargesQuery.data.charges, earliestChangeDate)
    : todayTotals;

  return (
    <div className="flex flex-col gap-4">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <h2 className="text-lg font-semibold text-slate-900">Poplatky</h2>
        {canCreateOrSupersedeCharges ? (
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

      <Card className="grid gap-4 sm:grid-cols-3">
        <div>
          <p className="text-sm text-slate-500">Pevné poplatky</p>
          <p className="text-sm text-slate-900">{formatMoney(fixedTotal, contract.currencyCode)}</p>
        </div>
        <div>
          <p className="text-sm text-slate-500">Zálohy k vyúčtování</p>
          <p className="text-sm text-slate-900">{formatMoney(settleableTotal, contract.currencyCode)}</p>
        </div>
        <div>
          <p className="text-sm text-slate-500">
            {earliestChangeDate
              ? `Celkem měsíčně od ${formatIsoDate(earliestChangeDate)}`
              : "Aktuálně celkem měsíčně"}
          </p>
          <p className="text-sm font-semibold text-slate-900">
            {formatMoney(fixedTotal + settleableTotal, contract.currencyCode)}
          </p>
        </div>
        {!isContractCurrentlyActive ? (
          <p className="text-xs text-slate-500 sm:col-span-3">
            Smlouva aktuálně neprobíhá, poplatky se momentálně neúčtují.
          </p>
        ) : !rentEffectiveToday ? (
          <p className="text-xs text-slate-500 sm:col-span-3">
            Zahrnuje smluvní nájemné {formatMoney(contract.monthlyRentAmountMinor, contract.currencyCode)}{" "}
            ze smlouvy, protože poplatek „Nájemné“ nemá pro dnešní den žádnou platnou verzi.
          </p>
        ) : null}
      </Card>

      {groups.length === 0 ? (
        <EmptyState
          title="Zatím žádné poplatky"
          description="Přidejte nájemné nebo služby, které si tento nájemce platí."
        />
      ) : (
        <Card className="overflow-x-auto p-0">
          <table className="w-full text-left text-sm">
            <caption className="sr-only">Poplatky sjednané na této smlouvě</caption>
            <tbody>
              {groups.map((group) => {
                const openVersion = findOpenVersion(group.versions);
                const effectiveVersion = group.versions.find((version) =>
                  isEffectiveOnDate(version.validFrom, version.validTo, today),
                );
                // The most recent version by validFrom (the backend orders a
                // contract's flat charge list by category/customLabel/
                // validFrom, so a group's own versions stay in that order) —
                // the last fallback so an already fully-ended charge still
                // shows its last known amount instead of a blank row.
                const mostRecentVersion = group.versions[group.versions.length - 1];
                const displayVersion = effectiveVersion ?? openVersion ?? mostRecentVersion;
                const scheduledChange = findScheduledChange(group, today);
                // Everything already visible in the main row above — the
                // displayed version, and the open version when a scheduled
                // change shows both its old and new amount there — is
                // excluded here, so a version is never shown twice (once in
                // the row, once again in "Zobrazit historii").
                const visibleVersionIds = new Set(
                  [displayVersion?.id, openVersion?.id].filter((id): id is string => id !== undefined),
                );
                const historicalVersions = group.versions.filter(
                  (version) => !visibleVersionIds.has(version.id),
                );
                const groupKey = `${group.category}:${group.customLabel ?? ""}`;

                return (
                  <Fragment key={groupKey}>
                    <tr className={`border-b border-slate-100 ${scheduledChange ? "bg-amber-50" : ""}`}>
                      <td className="px-6 py-2.5 text-slate-900">
                        {formatChargeCategory(group.category, group.customLabel)}
                        {scheduledChange ? (
                          <span className="ml-2 text-xs text-amber-800">
                            změna od {formatIsoDate(scheduledChange.changeDate)}
                          </span>
                        ) : null}
                      </td>
                      <td className="px-6 py-2.5 text-slate-500">
                        {/* A scheduled change already shows the *new*
                            amount emphasized in the next cell — its type
                            must come from that same (open) version, not
                            the currently-effective one, or the row could
                            label a future fixed payment "Záloha" (or vice
                            versa). */}
                        {(scheduledChange ? openVersion : displayVersion)?.participatesInSettlement
                          ? "Záloha"
                          : "Pevná platba"}
                      </td>
                      <td className="px-6 py-2.5 text-right text-slate-900">
                        {scheduledChange ? (
                          <>
                            <span className="text-slate-400 line-through">
                              {formatMoney(scheduledChange.oldAmountMinor, contract.currencyCode)}
                            </span>{" "}
                            {formatMoney(scheduledChange.newAmountMinor, contract.currencyCode)}
                          </>
                        ) : displayVersion ? (
                          formatMoney(displayVersion.amountMinor, displayVersion.currencyCode)
                        ) : (
                          "—"
                        )}
                      </td>
                      <td className="px-6 py-2.5 text-right">
                        {openVersion ? (
                          <div className="flex items-center justify-end gap-2">
                            {canCreateOrSupersedeCharges ? (
                              <button
                                type="button"
                                className={buttonClasses("ghost")}
                                onClick={() => {
                                  setSupersedeTarget(openVersion);
                                  setSupersedeDialogKey((key) => key + 1);
                                  setSupersedeError(null);
                                  setSupersedeFieldErrors(null);
                                }}
                              >
                                Upravit
                              </button>
                            ) : null}
                            <button
                              type="button"
                              className={buttonClasses("ghost")}
                              onClick={() => {
                                setEndTarget(openVersion);
                                setEndValidTo(today > openVersion.validFrom ? today : openVersion.validFrom);
                                setEndError(null);
                              }}
                            >
                              Ukončit
                            </button>
                          </div>
                        ) : null}
                      </td>
                    </tr>
                    {historicalVersions.length > 0 ? (
                      <tr className="border-b border-slate-100 bg-slate-50">
                        <td colSpan={4} className="px-6 py-2">
                          <details>
                            <summary className="cursor-pointer text-[13px] font-medium text-brand-600">
                              Zobrazit historii ({historicalVersions.length})
                            </summary>
                            <ul className="mt-2 flex flex-col gap-1 pb-1">
                              {historicalVersions.map((version) => (
                                <li
                                  key={version.id}
                                  className="flex flex-wrap items-center justify-between gap-2 text-sm text-slate-700"
                                >
                                  <span>
                                    {formatMoney(version.amountMinor, version.currencyCode)} ·{" "}
                                    {formatChargePeriod(version.validFrom, version.validTo)} · splatnost{" "}
                                    {version.dueDay}. ·{" "}
                                    {version.participatesInSettlement ? "záloha" : "pevná platba"}
                                  </span>
                                  {versionStateBadge(version, today)}
                                </li>
                              ))}
                            </ul>
                          </details>
                        </td>
                      </tr>
                    ) : null}
                  </Fragment>
                );
              })}
            </tbody>
          </table>
        </Card>
      )}

      <CreateRecurringChargeDialog
        key={createDialogKey}
        open={showCreateDialog}
        currencyCode={contract.currencyCode}
        defaultValues={defaultNewChargeDraft(
          contract.paymentDueDay,
          today > contract.startsOn ? today : contract.startsOn,
        )}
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
          defaultValues={{
            ...toChargeTermsDraft(supersedeTarget),
            // The earliest date the server will accept (strictly after the
            // current version's own validFrom) is usually long in the
            // past by the time someone edits a charge — defaulting to it
            // outright would retroactively backdate almost the entire
            // history the moment a user accepts the default. Today is the
            // genuinely forward-looking default whenever it's already past
            // that earliest allowed date.
            validFrom:
              today > addDaysToIsoDate(supersedeTarget.validFrom, 1)
                ? today
                : addDaysToIsoDate(supersedeTarget.validFrom, 1),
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
    </div>
  );
}
