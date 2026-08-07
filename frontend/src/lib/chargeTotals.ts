import type { RecurringChargeSummary } from "@/api/recurringCharges";
import type { ContractSummary } from "@/api/rentalContracts";
import { isCurrentlyOccupying } from "@/components/contracts/contractOptions";
import { groupChargesByDefinition } from "@/components/recurringCharges/chargeCategoryOptions";
import { isEffectiveOnDate } from "@/lib/date";

export interface CurrentChargeTotals {
  /** Whether `contract` occupies its unit on `today` at all — mirrors
   * `isCurrentlyOccupying`. When `false`, every total below is zero: a
   * tenancy that isn't occupying today doesn't currently owe anything. */
  isContractCurrentlyActive: boolean;
  /** Whether a `rent`-category charge is effective today — when `false`
   * (and the contract is currently active), `fixedTotalMinor` already
   * includes `contract.monthlyRentAmountMinor` as the fallback. */
  rentEffectiveToday: boolean;
  fixedTotalMinor: number;
  settleableTotalMinor: number;
  totalMinor: number;
}

/** The "what is currently owed monthly" computation shared by the contract
 * header, the Přehled tab's Poplatky summary card, and the Poplatky tab
 * itself — extracted so all three surfaces agree, instead of each
 * reimplementing `domain::recurring_charge`'s module doc comment's
 * contractual-rent-fallback rule independently. */
export function computeCurrentChargeTotals(
  contract: ContractSummary,
  charges: RecurringChargeSummary[],
  today: string,
): CurrentChargeTotals {
  const isContractCurrentlyActive = isCurrentlyOccupying(contract, today);
  let fixedTotalMinor = 0;
  let settleableTotalMinor = 0;
  let rentEffectiveToday = false;

  if (isContractCurrentlyActive) {
    const groups = groupChargesByDefinition(charges);
    for (const group of groups) {
      const effective = group.versions.find((version) =>
        isEffectiveOnDate(version.validFrom, version.validTo, today),
      );
      if (!effective) {
        continue;
      }
      if (group.category === "rent") {
        rentEffectiveToday = true;
      }
      if (effective.participatesInSettlement) {
        settleableTotalMinor += effective.amountMinor;
      } else {
        fixedTotalMinor += effective.amountMinor;
      }
    }
    // `rent`-category charges are the source of truth for what rent is due
    // once one exists (domain::recurring_charge's module doc comment), but
    // the contract's own monthlyRentAmountMinor remains the fallback
    // whenever none is effective today. Rent is never a settled zálohová
    // platba, so the fallback always counts as fixed.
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
  };
}
