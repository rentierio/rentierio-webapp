import { useMutation, useQueryClient } from "@tanstack/react-query";

import { accountSummaryKeys } from "@/api/accountSummary";
import type { EditPlannedAdjustmentInput } from "@/api/adjustments";
import { adjustmentKeys, editPlannedAdjustment } from "@/api/adjustments";
import { useAuth } from "@/auth/useAuth";

export function useEditPlannedAdjustment(contractId: string) {
  const { authenticatedFetch } = useAuth();
  const queryClient = useQueryClient();

  return useMutation({
    mutationFn: ({ adjustmentId, input }: { adjustmentId: string; input: EditPlannedAdjustmentInput }) =>
      editPlannedAdjustment(authenticatedFetch, contractId, adjustmentId, input),
    onSuccess: () => {
      void queryClient.invalidateQueries({ queryKey: adjustmentKeys.forContract(contractId) });
      void queryClient.invalidateQueries({ queryKey: accountSummaryKeys.forContract(contractId) });
    },
  });
}
