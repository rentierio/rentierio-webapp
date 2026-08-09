import { useMutation, useQueryClient } from "@tanstack/react-query";

import type { ProposeMonthlyRentAmountChangeInput } from "@/api/rentalContracts";
import {
  cancelPendingMonthlyRentAmountChange,
  contractKeys,
  proposeMonthlyRentAmountChange,
} from "@/api/rentalContracts";
import { useAuth } from "@/auth/useAuth";

/** Proposes (or replaces) the contract's single pending
 * `monthlyRentAmountMinor` change — see `useProposeEndsOnChange`'s doc
 * comment for the shared reasoning. Deliberately independent of the
 * `rent`-category recurring charge, which remains the sole mechanism
 * actually pricing what's billed. */
export function useProposeMonthlyRentAmountChange(contractId: string) {
  const { authenticatedFetch } = useAuth();
  const queryClient = useQueryClient();

  return useMutation({
    mutationFn: (input: ProposeMonthlyRentAmountChangeInput) =>
      proposeMonthlyRentAmountChange(authenticatedFetch, contractId, input),
    onSuccess: (updated) => {
      queryClient.setQueryData(contractKeys.detail(contractId), updated);
    },
  });
}

export function useCancelPendingMonthlyRentAmountChange(contractId: string) {
  const { authenticatedFetch } = useAuth();
  const queryClient = useQueryClient();

  return useMutation({
    mutationFn: () => cancelPendingMonthlyRentAmountChange(authenticatedFetch, contractId),
    onSuccess: (updated) => {
      queryClient.setQueryData(contractKeys.detail(contractId), updated);
    },
  });
}
