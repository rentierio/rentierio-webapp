import { addDaysToIsoDate } from "@/lib/date";

/**
 * A billing period is one calendar month, starting on the same day-of-month
 * as a rental contract's own `startsOn` (clamped to a shorter month's last
 * day) — the frontend mirror of
 * `domain::recurring_charge`'s "billing periods" doc section and
 * `period_start_in_month`/`is_period_start`. A charge's rate never changes
 * partway through a period, so every `validFrom`/`validTo` this app writes
 * must land exactly on one of these boundaries.
 */

/** How many period options a create/supersede/end dialog's `<select>`
 * offers — one year's worth, a generous but bounded choice. */
export const PERIOD_OPTIONS_COUNT = 12;

function daysInMonth(year: number, month: number): number {
  // Day 0 of the *next* month is the last day of `month` — the same
  // one-past-the-end trick `domain::monthly_obligation::end_of_month` uses,
  // just expressed with `Date.UTC`'s own day-rollover instead of `pred_opt`.
  return new Date(Date.UTC(year, month, 0)).getUTCDate();
}

function periodStartInMonth(contractStartsOn: string, year: number, month: number): string {
  const [, , startDayPart] = contractStartsOn.split("-");
  const startDay = Number(startDayPart);
  const day = Math.min(startDay, daysInMonth(year, month));
  return `${String(year).padStart(4, "0")}-${String(month).padStart(2, "0")}-${String(day).padStart(2, "0")}`;
}

/** Whether `candidate` is the start of one of `contractStartsOn`'s billing
 * periods. */
export function isPeriodStart(contractStartsOn: string, candidate: string): boolean {
  const [yearPart, monthPart] = candidate.split("-");
  return candidate === periodStartInMonth(contractStartsOn, Number(yearPart), Number(monthPart));
}

/** The very next period's start after the period that itself starts at
 * `periodStartIso` — advances exactly one calendar month, then re-clamps for
 * that month's own length. */
export function nextPeriodStart(contractStartsOn: string, periodStartIso: string): string {
  const [yearPart, monthPart] = periodStartIso.split("-");
  const year = Number(yearPart);
  const month = Number(monthPart);
  const nextYear = month === 12 ? year + 1 : year;
  const nextMonth = month === 12 ? 1 : month + 1;
  return periodStartInMonth(contractStartsOn, nextYear, nextMonth);
}

/** The billing period immediately before the one starting at
 * `periodStartIso` — the inverse of `nextPeriodStart`. Used to build a
 * period `<select>` that also offers a few recent, already-started
 * periods (e.g. for backfilling a one-off adjustment for something that
 * already happened), not just future ones. */
export function previousPeriodStart(contractStartsOn: string, periodStartIso: string): string {
  const [yearPart, monthPart] = periodStartIso.split("-");
  const year = Number(yearPart);
  const month = Number(monthPart);
  const prevYear = month === 1 ? year - 1 : year;
  const prevMonth = month === 1 ? 12 : month - 1;
  return periodStartInMonth(contractStartsOn, prevYear, prevMonth);
}

/** The end of the period that starts at `periodStartIso` — the day before
 * the next period's own start. */
export function periodEndFor(contractStartsOn: string, periodStartIso: string): string {
  return addDaysToIsoDate(nextPeriodStart(contractStartsOn, periodStartIso), -1);
}

/** The period-start date whose period contains `date` — `date` itself when
 * it already is a period start, otherwise the most recent period start
 * before it. */
export function periodStartContaining(contractStartsOn: string, date: string): string {
  const [yearPart, monthPart] = date.split("-");
  const year = Number(yearPart);
  const month = Number(monthPart);
  const candidate = periodStartInMonth(contractStartsOn, year, month);
  if (date >= candidate) {
    return candidate;
  }
  // `date` falls before this month's own anchor day, so it's still within
  // the tail end of the previous month's period.
  const prevYear = month === 1 ? year - 1 : year;
  const prevMonth = month === 1 ? 12 : month - 1;
  return periodStartInMonth(contractStartsOn, prevYear, prevMonth);
}

/** `count` consecutive period-start dates, beginning at `fromPeriodStartIso`
 * itself (inclusive) — `fromPeriodStartIso` must already be a period start
 * (see `periodStartContaining`); used to populate a dialog's period
 * `<select>`. */
export function periodStartsFrom(
  contractStartsOn: string,
  fromPeriodStartIso: string,
  count: number,
): string[] {
  const result: string[] = [];
  let candidate = fromPeriodStartIso;
  for (let i = 0; i < count; i += 1) {
    result.push(candidate);
    candidate = nextPeriodStart(contractStartsOn, candidate);
  }
  return result;
}
