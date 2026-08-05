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
