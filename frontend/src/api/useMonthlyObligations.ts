import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";

import type { ApiRequestError } from "@/api/http";
import {
  fetchMonthlyObligations,
  generateMonthlyObligations,
  monthlyObligationKeys,
  type MonthlyObligationSummary,
} from "@/api/monthlyObligations";
import { useAuth } from "@/auth/useAuth";

export function useMonthlyObligations(contractId: string | undefined) {
  const { authenticatedFetch } = useAuth();
  return useQuery<{ obligations: MonthlyObligationSummary[] }, ApiRequestError>({
    queryKey: monthlyObligationKeys.forContract(contractId ?? ""),
    queryFn: ({ signal }) =>
      fetchMonthlyObligations(authenticatedFetch, contractId as string, signal),
    enabled: contractId !== undefined,
  });
}

export function useGenerateMonthlyObligations(contractId: string) {
  const { authenticatedFetch } = useAuth();
  const queryClient = useQueryClient();

  return useMutation<{ obligations: MonthlyObligationSummary[] }, ApiRequestError, string>({
    mutationFn: (period) => generateMonthlyObligations(authenticatedFetch, contractId, period),
    onSuccess: () => {
      void queryClient.invalidateQueries({
        queryKey: monthlyObligationKeys.forContract(contractId),
      });
    },
  });
}
