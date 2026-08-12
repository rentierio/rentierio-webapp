import { useQuery } from "@tanstack/react-query";

import { accountSummaryKeys, fetchAccountSummary } from "@/api/accountSummary";
import { useAuth } from "@/auth/useAuth";

export function useAccountSummary(contractId: string, asOf: string) {
  const { authenticatedFetch } = useAuth();
  return useQuery({
    queryKey: accountSummaryKeys.detail(contractId, asOf),
    queryFn: ({ signal }) => fetchAccountSummary(authenticatedFetch, contractId, asOf, signal),
  });
}
