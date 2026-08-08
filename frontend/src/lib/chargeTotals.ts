import type { RecurringChargeSummary } from "@/api/recurringCharges";
import type { ContractSummary } from "@/api/rentalContracts";
import { isCurrentlyOccupying } from "@/components/contracts/contractOptions";
import { groupChargesByDefinition, resolveChargeGroupDisplay } from "@/components/recurringCharges/chargeCategoryOptions";

export interface CurrentChargeTotals {
  /** Whether `contract` occupies its unit on `today` at all — mirrors
   * `isCurrentlyOccupying`. When `false`, every total below is zero: a
   * tenancy that isn't occupying today doesn't currently owe anything.
   * Callers should show an explanation instead of a bare zero in this
   * case (see `RecurringChargesSection`'s "Smlouva aktuálně neprobíhá…"
   * note) rather than let a signed contract with real charges appear to
   * cost nothing. */
  isContractCurrentlyActive: boolean;
  /** Whether a `rent`-category charge is effective today — when `false`
   * (and the contract is currently active), `fixedTotalMinor` already
   * includes `contract.monthlyRentAmountMinor` as the fallback. */
  rentEffectiveToday: boolean;
  fixedTotalMinor: number;
  settleableTotalMinor: number;
  totalMinor: number;
  /** The earliest `validFrom` among charges included in the total that
   * haven't started yet (a scheduled replacement or a brand-new charge),
   * or `null` if every included charge is already in effect today. Lets a
   * caller label a total "Celkem měsíčně od <date>" instead of implying
   * it's already due — see `RecurringChargesSection`/`ChargesSummaryCard`. */
  earliestFutureDate: string | null;
}

/** The "what is currently owed monthly" computation shared by the contract
 * header, the Přehled tab's Poplatky summary card, and the Poplatky tab
 * itself — extracted so all three surfaces agree, instead of each
 * reimplementing `domain::recurring_charge`'s module doc comment's
 * contractual-rent-fallback rule independently.
 *
 * Each charge definition contributes its `resolveChargeGroupDisplay`
 * resolution — the exact same version every row-rendering surface shows —
 * so the total can never disagree with what's displayed above it. A
 * definition that has fully ended with no successor still renders a row
 * (for history) but is excluded here, since it no longer costs anything;
 * a definition that hasn't started yet (a new charge, or a scheduled
 * replacement) *is* included, since its row already shows that amount as
 * the current figure — `earliestFutureDate` is how callers flag that part
 * of the total isn't due quite yet. */
export function computeCurrentChargeTotals(
  contract: ContractSummary,
  charges: RecurringChargeSummary[],
  today: string,
): CurrentChargeTotals {
  const isContractCurrentlyActive = isCurrentlyOccupying(contract, today);
  let fixedTotalMinor = 0;
  let settleableTotalMinor = 0;
  let rentEffectiveToday = false;
  let earliestFutureDate: string | null = null;

  if (isContractCurrentlyActive) {
    const groups = groupChargesByDefinition(charges);
    for (const group of groups) {
      const { version, isFutureDated, isEffectiveToday } = resolveChargeGroupDisplay(group, today);
      if (group.category === "rent" && isEffectiveToday) {
        rentEffectiveToday = true;
      }
      // A fully-ended definition with no successor (`!isEffectiveToday &&
      // !isFutureDated`) still gets a row for history, but no longer
      // costs anything — excluded from the total on that basis alone.
      if (!isEffectiveToday && !isFutureDated) {
        continue;
      }
      if (version.participatesInSettlement) {
        settleableTotalMinor += version.amountMinor;
      } else {
        fixedTotalMinor += version.amountMinor;
      }
      if (isFutureDated && (earliestFutureDate === null || version.validFrom < earliestFutureDate)) {
        earliestFutureDate = version.validFrom;
      }
    }
    // `rent`-category charges are the source of truth for what rent is due
    // once one exists (domain::recurring_charge's module doc comment), but
    // the contract's own monthlyRentAmountMinor remains the fallback
    // whenever none is effective today — whether none exists at all, only
    // a future one does, or a gap exists between two versions. Rent is
    // never a settled zálohová platba, so the fallback always counts as
    // fixed.
    if (!rentEffectiveToday) {
      fixedTotalMinor += contract.monthlyRentAmountMinor;
    }
  }

  return {
    isContractCurrentlyActive,
    rentEffectiveToday,
    fixedTotalMinor,
    settleableTotalMinor,
    totalMinor: fixedTotalMinor + settleableTotalMinor,
    earliestFutureDate,
  };
}
