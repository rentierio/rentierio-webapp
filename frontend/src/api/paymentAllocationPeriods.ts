import type { AuthenticatedFetch } from "@/api/http";
import { requestJson } from "@/api/http";

/** One calendar-month period a contract has generated `monthly_obligations`
 * for, with its expected total and what's currently allocated to it across
 * every payment — the candidate periods a reallocation dialog offers, so
 * the frontend never has to guess which `periodStart` values the backend
 * would actually accept (see `domain::payment_allocation`'s module doc
 * comment). */
export interface AllocationPeriod {
  periodStart: string;
  expectedAmountMinor: number;
  allocatedAmountMinor: number;
}

export interface AllocationPeriodListResponse {
  periods: AllocationPeriod[];
}

export const allocationPeriodKeys = {
  list: (contractId: string, paymentId: string) =>
    ["payment-allocation-periods", contractId, paymentId] as const,
  /** The prefix shared by every payment's own cached period list for a
   * contract — pass this to `invalidateQueries` (which matches by key
   * prefix) to invalidate all of them at once, e.g. after any action that
   * changes what's outstanding contract-wide (a new payment, a reversal)
   * rather than just one specific payment's own reallocation. */
  forContract: (contractId: string) => ["payment-allocation-periods", contractId] as const,
};

/** `paymentId` scopes the result to that specific payment's own
 * reallocation candidates — the backend keeps a period in the list if
 * it's still genuinely outstanding across every payment, OR if this
 * payment already has a live allocation there (even if fully covered by
 * that allocation alone), so the dialog never hides where its own target
 * payment's money currently sits. Without it, only outstanding periods
 * come back. See `db::payment_allocations::relevant_periods_for_reallocation`'s
 * doc comment for why this is bounded at all, rather than every period
 * the contract has ever generated obligations for. */
export function fetchAllocationPeriods(
  fetcher: AuthenticatedFetch,
  contractId: string,
  paymentId: string,
  signal?: AbortSignal,
) {
  return requestJson<AllocationPeriodListResponse>(
    fetcher,
    `/rental-contracts/${contractId}/payment-allocation-periods?paymentId=${encodeURIComponent(paymentId)}`,
    { signal },
  );
}
