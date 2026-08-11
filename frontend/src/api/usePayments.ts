import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";

import {
  createPayment,
  fetchPayments,
  paymentKeys,
  reversePayment,
  type CreatePaymentInput,
  type Payment,
  type ReversePaymentInput,
} from "@/api/payments";
import { paymentScheduleKeys } from "@/api/paymentSchedule";
import type { ApiRequestError } from "@/api/http";
import { useAuth } from "@/auth/useAuth";

export function usePayments(contractId: string) {
  const { authenticatedFetch } = useAuth();
  return useQuery({
    queryKey: paymentKeys.list(contractId),
    queryFn: ({ signal }) => fetchPayments(authenticatedFetch, contractId, signal),
  });
}

export function useCreatePayment(contractId: string) {
  const { authenticatedFetch } = useAuth();
  const queryClient = useQueryClient();
  return useMutation<Payment, ApiRequestError, CreatePaymentInput>({
    mutationFn: (input) => createPayment(authenticatedFetch, contractId, input),
    onSuccess: () => {
      void queryClient.invalidateQueries({ queryKey: paymentKeys.list(contractId) });
      // An ad-hoc payment is now auto-allocated across the contract's
      // outstanding periods (PR 3.3) — the "Platby" page's cached view
      // would otherwise still show those periods as unpaid.
      void queryClient.invalidateQueries({ queryKey: paymentScheduleKeys.list });
    },
  });
}

export function useReversePayment(contractId: string) {
  const { authenticatedFetch } = useAuth();
  const queryClient = useQueryClient();
  return useMutation<Payment, ApiRequestError, { paymentId: string } & ReversePaymentInput>({
    mutationFn: ({ paymentId, reason }) => reversePayment(authenticatedFetch, contractId, paymentId, { reason }),
    onSuccess: () => {
      void queryClient.invalidateQueries({ queryKey: paymentKeys.list(contractId) });
      // A reversed payment's allocations are mirrored onto the reversal
      // row — the "Platby" page's cached view of those periods would
      // otherwise still show them as paid until its own unrelated refetch
      // happens to run.
      void queryClient.invalidateQueries({ queryKey: paymentScheduleKeys.list });
    },
  });
}
