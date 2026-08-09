import { useMutation, useQueryClient } from "@tanstack/react-query";

import type { ProposePaymentDueDayChangeInput } from "@/api/rentalContracts";
import {
  cancelPendingPaymentDueDayChange,
  contractKeys,
  proposePaymentDueDayChange,
} from "@/api/rentalContracts";
import { useAuth } from "@/auth/useAuth";

/** Proposes (or replaces) the contract's single pending `paymentDueDay`
 * change — see `useEndsOnChange.ts`'s doc comment for the shared
 * reasoning. */
export function useProposePaymentDueDayChange(contractId: string) {
  const { authenticatedFetch } = useAuth();
  const queryClient = useQueryClient();

  return useMutation({
    mutationFn: (input: ProposePaymentDueDayChangeInput) =>
      proposePaymentDueDayChange(authenticatedFetch, contractId, input),
    onSuccess: (updated) => {
      queryClient.setQueryData(contractKeys.detail(contractId), updated);
    },
  });
}

export function useCancelPendingPaymentDueDayChange(contractId: string) {
  const { authenticatedFetch } = useAuth();
  const queryClient = useQueryClient();

  return useMutation({
    mutationFn: () => cancelPendingPaymentDueDayChange(authenticatedFetch, contractId),
    onSuccess: (updated) => {
      queryClient.setQueryData(contractKeys.detail(contractId), updated);
    },
  });
}
