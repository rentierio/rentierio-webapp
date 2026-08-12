import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";

import { accountSummaryKeys } from "@/api/accountSummary";
import {
  adjustmentKeys,
  createAdjustment,
  fetchAdjustments,
  type Adjustment,
  type CreateAdjustmentInput,
} from "@/api/adjustments";
import type { ApiRequestError } from "@/api/http";
import { useAuth } from "@/auth/useAuth";

export function useAdjustments(contractId: string | undefined) {
  const { authenticatedFetch } = useAuth();
  return useQuery<{ adjustments: Adjustment[] }, ApiRequestError>({
    queryKey: adjustmentKeys.forContract(contractId ?? ""),
    queryFn: ({ signal }) => fetchAdjustments(authenticatedFetch, contractId as string, signal),
    enabled: contractId !== undefined,
  });
}

export function useCreateAdjustment(contractId: string) {
  const { authenticatedFetch } = useAuth();
  const queryClient = useQueryClient();

  return useMutation<Adjustment, ApiRequestError, CreateAdjustmentInput>({
    mutationFn: (input) => createAdjustment(authenticatedFetch, contractId, input),
    onSuccess: () => {
      void queryClient.invalidateQueries({ queryKey: adjustmentKeys.forContract(contractId) });
      // An adjustment already effective by some `asOf` date changes that
      // date's expected total (Phase 3, PR 3.5) — see
      // `domain::account_summary`'s own module doc comment.
      void queryClient.invalidateQueries({ queryKey: accountSummaryKeys.forContract(contractId) });
    },
  });
}
