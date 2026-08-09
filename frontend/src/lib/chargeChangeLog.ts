import type { Adjustment } from "@/api/adjustments";
import type { ChargeCategory, RecurringChargeSummary } from "@/api/recurringCharges";
import type { ContractSummary } from "@/api/rentalContracts";
import { groupChargesByDefinition } from "@/components/recurringCharges/chargeCategoryOptions";
import { addDaysToIsoDate, isEffectiveOnDate } from "@/lib/date";

export interface ChargeChangeLogChargeChange {
  logKind: "charge";
  category: ChargeCategory;
  customLabel: string | null;
  kind: "new" | "changed" | "ended";
  /** `null` for `kind: "new"` — there is no predecessor to show. */
  oldAmountMinor: number | null;
  /** `null` for `kind: "ended"` — there is no new amount, the charge simply
   * stops applying. */
  newAmountMinor: number | null;
  /** The classification of whichever version is still current after this
   * entry (`kind: "new"`/`"changed"`) or, for `kind: "ended"`, of the
   * version that just stopped applying. */
  participatesInSettlement: boolean;
  /** The id of the version this line is *about* — the new/changed version
   * itself for `kind: "new"`/`"changed"`, or `null` for `kind: "ended"`
   * (there is no longer a version to act on; ending isn't part of the
   * planned-edit exception, see CLAUDE.md's "Recurring charges" section).
   * Lets the Poplatky tab wire "Upravit"/"Zrušit" to a specific planned
   * (not-yet-effective) log line without re-deriving it from `category`/
   * `customLabel` — only meaningful for a line whose `effectiveFrom` is
   * still in the future *and* whose `versionId` is the definition's
   * currently open version (checked by the caller, not here). */
  versionId: string | null;
}

/** A one-off adjustment's own line in the merged log — deliberately never
 * folded into a `ChargeChangeLogChargeChange`'s amounts or into an entry's
 * `totalMinor`: an adjustment is a one-time event outside the recurring-
 * charge/obligation machinery (see `domain::adjustment`'s module doc
 * comment), so it must not look like it permanently raised or lowered the
 * ongoing monthly total. It gets its own log line instead, showing its own
 * signed amount. */
export interface ChargeChangeLogAdjustment {
  logKind: "adjustment";
  adjustmentId: string;
  kind: "debit" | "credit";
  amountMinor: number;
  reason: string;
}

export type ChargeChangeLogChange = ChargeChangeLogChargeChange | ChargeChangeLogAdjustment;

export interface ChargeChangeLogEntry {
  effectiveFrom: string;
  isInception: boolean;
  /** Only set when `isInception` — the number of charge versions already in
   * place at the contract's own start. `changes` is empty for this entry;
   * a tenancy's first day is a single summary line, not a list of "new"
   * events for every charge that happened to start then. An adjustment
   * dated exactly on the contract's `startsOn` still gets its own line in
   * `changes`, alongside this summary — see `buildChargeChangeLog`. */
  chargeCountAtInception: number | null;
  changes: ChargeChangeLogChange[];
  /** The total effective strictly on `effectiveFrom` — see
   * `computeChargeTotalMinorOnDate`'s own doc comment for why this can't
   * reuse `chargeTotals.ts`'s `computeCurrentChargeTotals`. Never affected
   * by an adjustment on the same date — see `ChargeChangeLogAdjustment`'s
   * doc comment. */
  totalMinor: number;
}

/** The total of every charge effective strictly on `date` (falling back to
 * `contract.monthlyRentAmountMinor` when no `rent`-category charge is
 * effective then — the same contractual-rent-fallback rule
 * `chargeTotals.ts`'s `computeCurrentChargeTotals` applies for "today").
 * Deliberately independent of `computeCurrentChargeTotals`: that function
 * always prefers a charge definition's *open* version regardless of the
 * probed date (so today's header can show a not-yet-effective replacement
 * as "the current figure") — correct for "today", but wrong for evaluating
 * what was actually true on a specific past (or future) log entry's own
 * date, which this function instead computes strictly via
 * `isEffectiveOnDate`. */
export function computeChargeTotalMinorOnDate(
  contract: ContractSummary,
  charges: RecurringChargeSummary[],
  date: string,
): number {
  const groups = groupChargesByDefinition(charges);
  let total = 0;
  let rentEffective = false;
  for (const group of groups) {
    const version = group.versions.find((candidate) =>
      isEffectiveOnDate(candidate.validFrom, candidate.validTo, date),
    );
    if (!version) {
      continue;
    }
    if (group.category === "rent") {
      rentEffective = true;
    }
    total += version.amountMinor;
  }
  if (!rentEffective) {
    total += contract.monthlyRentAmountMinor;
  }
  return total;
}

/** Merges every recurring charge's version history, plus every one-off
 * adjustment, for `contract` into one change log, newest first — replaces
 * the old per-charge "Zobrazit historii" disclosures with a single,
 * period-based timeline, and folds adjustments into the same timeline so
 * "co se změnilo a kdy" has one place to look, per the landlord's request.
 * The oldest entry is always the contract's own `startsOn` ("Zahájení
 * nájmu"), regardless of whether any charge or adjustment happens to start
 * exactly then. */
export function buildChargeChangeLog(
  contract: ContractSummary,
  charges: RecurringChargeSummary[],
  adjustments: Adjustment[] = [],
): ChargeChangeLogEntry[] {
  const groups = groupChargesByDefinition(charges).map((group) => ({
    ...group,
    versions: [...group.versions].sort((a, b) => (a.validFrom < b.validFrom ? -1 : a.validFrom > b.validFrom ? 1 : 0)),
  }));

  const entriesByDate = new Map<string, ChargeChangeLogChange[]>();
  const addChange = (date: string, change: ChargeChangeLogChange) => {
    const existing = entriesByDate.get(date);
    if (existing) {
      existing.push(change);
    } else {
      entriesByDate.set(date, [change]);
    }
  };

  let chargeCountAtInception = 0;

  for (const group of groups) {
    for (const version of group.versions) {
      if (version.validFrom === contract.startsOn) {
        chargeCountAtInception += 1;
        continue;
      }
      const previousDay = addDaysToIsoDate(version.validFrom, -1);
      const priorVersion = group.versions.find((candidate) =>
        isEffectiveOnDate(candidate.validFrom, candidate.validTo, previousDay),
      );
      addChange(version.validFrom, {
        logKind: "charge",
        category: group.category,
        customLabel: group.customLabel,
        kind: priorVersion ? "changed" : "new",
        oldAmountMinor: priorVersion ? priorVersion.amountMinor : null,
        newAmountMinor: version.amountMinor,
        participatesInSettlement: version.participatesInSettlement,
        versionId: version.id,
      });
    }

    for (const version of group.versions) {
      if (version.validTo === null) {
        continue;
      }
      const endDate = addDaysToIsoDate(version.validTo, 1);
      const successor = group.versions.find((candidate) => candidate.validFrom === endDate);
      if (successor) {
        // Already represented as a "changed" event at `endDate` above.
        continue;
      }
      addChange(endDate, {
        logKind: "charge",
        category: group.category,
        customLabel: group.customLabel,
        kind: "ended",
        oldAmountMinor: version.amountMinor,
        newAmountMinor: null,
        participatesInSettlement: version.participatesInSettlement,
        versionId: null,
      });
    }
  }

  for (const adjustment of adjustments) {
    addChange(adjustment.effectiveOn, {
      logKind: "adjustment",
      adjustmentId: adjustment.id,
      kind: adjustment.kind,
      amountMinor: adjustment.amountMinor,
      reason: adjustment.reason,
    });
  }

  // An adjustment dated exactly on the contract's own startsOn belongs on
  // the inception entry (there is no earlier entry to attach it to), but
  // the inception entry isn't built from `entriesByDate` below — pull its
  // lines out first so they aren't rendered a second time as their own,
  // separate entry.
  const inceptionChanges = entriesByDate.get(contract.startsOn) ?? [];
  entriesByDate.delete(contract.startsOn);

  const entries: ChargeChangeLogEntry[] = Array.from(entriesByDate.entries()).map(
    ([effectiveFrom, changes]) => ({
      effectiveFrom,
      isInception: false,
      chargeCountAtInception: null,
      changes,
      totalMinor: computeChargeTotalMinorOnDate(contract, charges, effectiveFrom),
    }),
  );

  entries.push({
    effectiveFrom: contract.startsOn,
    isInception: true,
    chargeCountAtInception,
    changes: inceptionChanges,
    totalMinor: computeChargeTotalMinorOnDate(contract, charges, contract.startsOn),
  });

  return entries.sort((a, b) => (a.effectiveFrom < b.effectiveFrom ? 1 : a.effectiveFrom > b.effectiveFrom ? -1 : 0));
}
