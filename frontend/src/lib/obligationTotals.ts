import type { Adjustment } from "@/api/adjustments";
import type { MonthlyObligationSummary } from "@/api/monthlyObligations";

export interface MonthlyTotal {
  periodStart: string;
  obligationsTotalMinor: number;
  adjustmentsTotalMinor: number;
  totalMinor: number;
}

/** A debit increases what's owed, a credit decreases it — the frontend
 * mirror of `domain::adjustment::AdjustmentKind::signed_amount_minor`, the
 * same relationship `lib/date.ts`'s `isEffectiveOnDate` has to
 * `domain::recurring_charge::is_effective_on`. Keep the two in sync if
 * either changes. */
function adjustmentSignedAmountMinor(adjustment: Adjustment): number {
  return adjustment.kind === "debit" ? adjustment.amountMinor : -adjustment.amountMinor;
}

/** The first day of the calendar month containing `isoDate` (`YYYY-MM-DD`),
 * built through string splitting like `lib/date.ts`'s helpers, never a
 * `Date` object, to avoid a timezone-driven day shift. */
export function monthStartOf(isoDate: string): string {
  const [year, month] = isoDate.split("-");
  return `${year}-${month}-01`;
}

/**
 * One row per calendar month that has either a generated obligation or an
 * effective adjustment, sorted chronologically — the "expected totals by
 * month" PR 2.5 calls for (see `.agents/roadmap.md`), computed entirely
 * client-side from the two lists this page already fetches. There is no
 * backend aggregation endpoint for this: see CLAUDE.md's "Properties and
 * units"/architecture "small system" rationale — a single-workspace-at-a-
 * time computation over two already-small lists doesn't need one.
 *
 * A month with no generated obligations (never generated, or generated and
 * later invalidated — see CLAUDE.md's "Monthly obligations" rules) simply
 * has `obligationsTotalMinor: 0`; this reflects what has actually been
 * computed, not a promise about what the contract will eventually owe.
 */
export function computeMonthlyTotals(
  obligations: MonthlyObligationSummary[],
  adjustments: Adjustment[],
): MonthlyTotal[] {
  const totals = new Map<string, MonthlyTotal>();
  const entryFor = (periodStart: string): MonthlyTotal => {
    let entry = totals.get(periodStart);
    if (!entry) {
      entry = { periodStart, obligationsTotalMinor: 0, adjustmentsTotalMinor: 0, totalMinor: 0 };
      totals.set(periodStart, entry);
    }
    return entry;
  };

  for (const obligation of obligations) {
    const entry = entryFor(obligation.periodStart);
    entry.obligationsTotalMinor += obligation.amountMinor;
    entry.totalMinor += obligation.amountMinor;
  }
  for (const adjustment of adjustments) {
    const entry = entryFor(monthStartOf(adjustment.effectiveOn));
    const signed = adjustmentSignedAmountMinor(adjustment);
    entry.adjustmentsTotalMinor += signed;
    entry.totalMinor += signed;
  }

  return [...totals.values()].sort((a, b) => a.periodStart.localeCompare(b.periodStart));
}

/**
 * Total expected as of `asOfDate` (`YYYY-MM-DD`, inclusive): every
 * generated obligation due on or before that date, plus every adjustment
 * effective on or before it. An obligation for a month nobody has
 * generated yet is simply absent from `obligations` and never counted —
 * the same on-demand-only model `domain::monthly_obligation` itself
 * follows (see CLAUDE.md's "Monthly obligations" rules).
 */
export function computeTotalAsOfDate(
  obligations: MonthlyObligationSummary[],
  adjustments: Adjustment[],
  asOfDate: string,
): number {
  let total = 0;
  for (const obligation of obligations) {
    if (obligation.dueOn <= asOfDate) {
      total += obligation.amountMinor;
    }
  }
  for (const adjustment of adjustments) {
    if (adjustment.effectiveOn <= asOfDate) {
      total += adjustmentSignedAmountMinor(adjustment);
    }
  }
  return total;
}
