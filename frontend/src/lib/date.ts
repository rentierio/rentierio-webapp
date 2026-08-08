/**
 * Formats a `YYYY-MM-DD` date string (the wire format for every date-only
 * field — contract dates, a person's date of birth) as a Czech "D. M.
 * RRRR" string, entirely through string splitting — never through a
 * `Date` object, which would risk shifting the day when the runtime's
 * local timezone has a negative UTC offset from parsing a date-only
 * string as UTC midnight.
 */
export function formatIsoDate(isoDate: string): string {
  const [year, month, day] = isoDate.split("-");
  if (!year || !month || !day) {
    return isoDate;
  }
  return `${Number(day)}. ${Number(month)}. ${year}`;
}

/**
 * Today's date as a `YYYY-MM-DD` string in the browser's local timezone —
 * NOT `new Date().toISOString().slice(0, 10)`, which reads UTC and would
 * be a day behind local midnight-to-~2am in Prague (UTC+1/+2).
 */
export function todayIsoDate(): string {
  const now = new Date();
  const year = now.getFullYear();
  const month = String(now.getMonth() + 1).padStart(2, "0");
  const day = String(now.getDate()).padStart(2, "0");
  return `${year}-${month}-${day}`;
}

/**
 * Today's date according to the API's current UTC business clock. Use this
 * only for controls whose server-side validation also uses UTC; ordinary UI
 * date defaults should remain in the user's local timezone.
 */
export function utcTodayIsoDate(): string {
  return new Date().toISOString().slice(0, 10);
}

/**
 * Adds `days` (possibly negative) to a `YYYY-MM-DD` string and returns the
 * result in the same format — built entirely on `Date.UTC`/`toISOString`
 * (never the local-time `Date` constructor) so the calculation can't shift
 * by a day under a negative UTC offset, the same risk `formatIsoDate`'s
 * doc comment describes for parsing.
 */
export function addDaysToIsoDate(isoDate: string, days: number): string {
  const [year, month, day] = isoDate.split("-");
  const shifted = new Date(Date.UTC(Number(year), Number(month) - 1, Number(day) + days));
  return shifted.toISOString().slice(0, 10);
}

/**
 * The number of whole calendar days from `today` until `isoDate` (negative
 * when `isoDate` is in the past) — built on `Date.UTC` (never the
 * local-time `Date` constructor), the same reasoning `addDaysToIsoDate`
 * above already documents, so the count can't shift by a day under a
 * negative UTC offset.
 */
export function daysUntilIsoDate(isoDate: string, today: string): number {
  const [year, month, day] = isoDate.split("-");
  const [todayYear, todayMonth, todayDay] = today.split("-");
  const target = Date.UTC(Number(year), Number(month) - 1, Number(day));
  const from = Date.UTC(Number(todayYear), Number(todayMonth) - 1, Number(todayDay));
  return Math.round((target - from) / (24 * 60 * 60 * 1000));
}

/** Whether `today` falls within `validFrom..=validTo` (inclusive on both
 * ends, `validTo === null` meaning open-ended) — the frontend mirror of
 * `domain::recurring_charge::is_effective_on`. Compares the `YYYY-MM-DD`
 * strings directly, which is safe and simpler than parsing into `Date`
 * objects since ISO date strings already sort lexicographically. */
export function isEffectiveOnDate(
  validFrom: string,
  validTo: string | null,
  today: string,
): boolean {
  return validFrom <= today && (validTo === null || today <= validTo);
}
