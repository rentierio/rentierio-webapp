import { useQuery } from "@tanstack/react-query";

import type { ApiRequestError } from "@/api/http";
import type { RecurringChargeSummary } from "@/api/recurringCharges";
import { fetchRecurringCharges, recurringChargeKeys } from "@/api/recurringCharges";
import { useAuth } from "@/auth/useAuth";

export function useRecurringCharges(contractId: string | undefined) {
  const { authenticatedFetch } = useAuth();
  return useQuery<{ charges: RecurringChargeSummary[] }, ApiRequestError>({
    queryKey: recurringChargeKeys.forContract(contractId ?? ""),
    queryFn: ({ signal }) => fetchRecurringCharges(authenticatedFetch, contractId as string, signal),
    enabled: contractId !== undefined,
    // Same reasoning as `useContractDetail`'s own `staleTime`: the
    // contract-detail shell (for the header/tab-count) and both the
    // Přehled and Poplatky tabs all call this hook independently — without
    // a staleTime, switching tabs would refire this request every time
    // even though nothing changed. Every mutation that touches a charge
    // already invalidates this key directly, so this can't show stale
    // data after a real edit.
    staleTime: 30_000,
  });
}
