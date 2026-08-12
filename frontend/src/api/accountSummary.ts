import type { AuthenticatedFetch } from "@/api/http";
import { requestJson } from "@/api/http";
import type { ScheduleStatus } from "@/api/paymentSchedule";

export interface AccountSummaryPeriod {
  periodStart: string;
  dueOn: string;
  currencyCode: string;
  expectedAmountMinor: number;
  paidAmountMinor: number;
  status: ScheduleStatus;
}

export interface AccountSummary {
  asOf: string;
  expectedAmountMinor: number;
  paidAmountMinor: number;
  overdueAmountMinor: number;
  prepaidAmountMinor: number;
  unallocatedAmountMinor: number;
  periods: AccountSummaryPeriod[];
}

export const accountSummaryKeys = {
  detail: (contractId: string, asOf: string) => ["account-summary", contractId, asOf] as const,
  /** The prefix shared by every `asOf` date's own cached summary for a
   * contract — pass this to `invalidateQueries` (which matches by key
   * prefix) after any action that changes what's expected/paid/overdue
   * for that contract (a new payment, a reversal, a reallocation, a new
   * adjustment), rather than tracking every currently-selected `asOf`
   * date across every open tab. */
  forContract: (contractId: string) => ["account-summary", contractId] as const,
};

/** `asOf` defaults to the server's own "today" when omitted — every
 * caller in this codebase passes it explicitly instead, since the date
 * picker driving this query always has a concrete value once the page
 * has rendered once. */
export function fetchAccountSummary(
  fetcher: AuthenticatedFetch,
  contractId: string,
  asOf: string,
  signal?: AbortSignal,
) {
  return requestJson<AccountSummary>(
    fetcher,
    `/rental-contracts/${contractId}/account-summary?asOf=${encodeURIComponent(asOf)}`,
    { signal },
  );
}
