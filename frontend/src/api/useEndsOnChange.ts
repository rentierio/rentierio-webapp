import { useMutation, useQueryClient } from "@tanstack/react-query";

import type { ProposeEndsOnChangeInput } from "@/api/rentalContracts";
import { cancelPendingEndsOnChange, contractKeys, proposeEndsOnChange } from "@/api/rentalContracts";
import { useAuth } from "@/auth/useAuth";

/** Proposes (or replaces) the contract's single pending `endsOn` change —
 * not yet real, so unlike `useUpdateContract` this never touches
 * `monthly_obligations` and only needs the contract detail cache updated. */
export function useProposeEndsOnChange(contractId: string) {
  const { authenticatedFetch } = useAuth();
  const queryClient = useQueryClient();

  return useMutation({
    mutationFn: (input: ProposeEndsOnChangeInput) =>
      proposeEndsOnChange(authenticatedFetch, contractId, input),
    onSuccess: (updated) => {
      queryClient.setQueryData(contractKeys.detail(contractId), updated);
    },
  });
}

export function useCancelPendingEndsOnChange(contractId: string) {
  const { authenticatedFetch } = useAuth();
  const queryClient = useQueryClient();

  return useMutation({
    mutationFn: () => cancelPendingEndsOnChange(authenticatedFetch, contractId),
    onSuccess: (updated) => {
      queryClient.setQueryData(contractKeys.detail(contractId), updated);
    },
  });
}
