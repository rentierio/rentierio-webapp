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
  list: (contractId: string) => ["payment-allocation-periods", contractId] as const,
};

export function fetchAllocationPeriods(
  fetcher: AuthenticatedFetch,
  contractId: string,
  signal?: AbortSignal,
) {
  return requestJson<AllocationPeriodListResponse>(
    fetcher,
    `/rental-contracts/${contractId}/payment-allocation-periods`,
    { signal },
  );
}
