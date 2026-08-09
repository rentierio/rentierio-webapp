import { periodStartContaining, previousPeriodStart } from "@/lib/billingPeriods";

/** Unlike a recurring charge (usually planned ahead), the most common
 * one-off adjustment (e.g. a late-payment penalty) is for something that
 * already happened — so its period `<select>` looks a few periods into
 * the past too, not just forward from today like the charge dialogs'.
 * Shared by `CreateAdjustmentDialog` and `PlannedAdjustmentEditDialog` so
 * both build the identical option list rather than two independently
 * drifting computations. */
export const EFFECTIVE_ON_LOOKBACK_PERIODS = 6;

/** The period `<select>`'s earliest offered option: `lookbackPeriods`
 * periods before the one containing `today`, clamped to never go before
 * the contract's own `startsOn` (its very first legal period). */
export function earliestEffectiveOnOption(contractStartsOn: string, today: string, lookbackPeriods: number): string {
  let start = periodStartContaining(contractStartsOn, today > contractStartsOn ? today : contractStartsOn);
  for (let i = 0; i < lookbackPeriods; i += 1) {
    const previous = previousPeriodStart(contractStartsOn, start);
    if (previous < contractStartsOn) {
      break;
    }
    start = previous;
  }
  return start;
}
