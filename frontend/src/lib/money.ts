/**
 * Money is always an integer count of minor units on the wire (haléře for
 * CZK — see CLAUDE.md's "money as integer minor units, never floats" rule
 * and `crates/domain/src/rental_contract.rs`'s `MAX_AMOUNT_MINOR`). These
 * two functions are the only place the frontend converts between that
 * integer and the decimal string a human types or reads — both work on
 * strings/integers throughout, never via `parseFloat`/division, so a typed
 * amount can never drift by a cent through binary floating-point rounding.
 */

const MINOR_UNITS_PER_MAJOR = 100;

/**
 * Parses a decimal amount (accepts both "," and "." as the decimal
 * separator, per Czech typing conventions, and ignores spaces used as a
 * thousands separator — the same style the financial step's own hint text
 * suggests, e.g. "14 500,00") into an integer count of minor units. Returns
 * `null` for anything that isn't a plain non-negative decimal with at most
 * two fractional digits — callers treat `null` as "not a valid amount"
 * (e.g. a Zod `.refine`), not as zero.
 */
export function parseMoneyToMinor(input: string): number | null {
  const trimmed = input.trim().replace(/\s/g, "").replace(",", ".");
  if (!/^\d+(\.\d{1,2})?$/.test(trimmed)) {
    return null;
  }
  const [wholePart, fractionalPart = ""] = trimmed.split(".");
  const paddedFractional = fractionalPart.padEnd(2, "0");
  const minor = Number.parseInt(wholePart + paddedFractional, 10);
  return Number.isSafeInteger(minor) ? minor : null;
}

/**
 * Formats an integer count of minor units back into a "whole,fractional"
 * decimal string (e.g. `145000` -> `"1450,00"`, `-50` -> `"-0,50"`) for
 * display and for pre-filling an edit form — the inverse of
 * `parseMoneyToMinor`. Every amount `parseMoneyToMinor` itself produces is
 * non-negative, but a *computed* amount (e.g. a deposit transaction's own
 * signed `balanceEffectMinor`) can legitimately go negative, so the sign is
 * handled explicitly here rather than assuming
 * it away: `Math.trunc(-0.5)` is `-0`, which would otherwise silently drop
 * the sign for any negative amount under one major unit.
 */
export function formatMinorAsMoney(minor: number): string {
  const sign = minor < 0 ? "-" : "";
  const absMinor = Math.abs(minor);
  const wholePart = Math.trunc(absMinor / MINOR_UNITS_PER_MAJOR);
  const fractionalPart = (absMinor % MINOR_UNITS_PER_MAJOR).toString().padStart(2, "0");
  return `${sign}${wholePart},${fractionalPart}`;
}

/**
 * Formats an integer count of minor units with a thousands-separated whole
 * part but no currency suffix (e.g. `145000000` -> `"1 450 000,00"`) — for
 * the rare display spot that shows two amounts side by side with only the
 * leading one carrying the currency (e.g. a struck-through old amount next
 * to its replacement), so the unit isn't stated twice.
 */
export function formatMoneyWithoutCurrency(minor: number): string {
  const sign = minor < 0 ? "-" : "";
  const [wholePart, fractionalPart] = formatMinorAsMoney(Math.abs(minor)).split(",");
  const withThousands = (wholePart ?? "").replace(/\B(?=(\d{3})+(?!\d))/g, " ");
  return `${sign}${withThousands},${fractionalPart}`;
}

/**
 * Formats an integer count of minor units as a display amount with a
 * thousands-separated whole part and a currency suffix (e.g. `145000000`,
 * `"CZK"` -> `"1 450 000,00 Kč"`, `-145000000` -> `"-1 450 000,00 Kč"`) —
 * used wherever a contract's financial terms, or a computed total, are
 * shown read-only.
 */
export function formatMoney(minor: number, currencyCode: string): string {
  const suffix = currencyCode === "CZK" ? "Kč" : currencyCode;
  return `${formatMoneyWithoutCurrency(minor)} ${suffix}`;
}
