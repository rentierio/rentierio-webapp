import { useMutation, useQueryClient } from "@tanstack/react-query";

import { accountSummaryKeys } from "@/api/accountSummary";
import { adjustmentKeys, deletePlannedAdjustment } from "@/api/adjustments";
import { useAuth } from "@/auth/useAuth";

export function useDeletePlannedAdjustment(contractId: string) {
  const { authenticatedFetch } = useAuth();
  const queryClient = useQueryClient();

  return useMutation({
    mutationFn: (adjustmentId: string) => deletePlannedAdjustment(authenticatedFetch, contractId, adjustmentId),
    onSuccess: () => {
      void queryClient.invalidateQueries({ queryKey: adjustmentKeys.forContract(contractId) });
      void queryClient.invalidateQueries({ queryKey: accountSummaryKeys.forContract(contractId) });
    },
  });
}
