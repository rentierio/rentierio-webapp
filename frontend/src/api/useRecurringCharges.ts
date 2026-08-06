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
  });
}
