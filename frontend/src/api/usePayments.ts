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
    onSuccess: () => queryClient.invalidateQueries({ queryKey: paymentKeys.list(contractId) }),
  });
}

export function useReversePayment(contractId: string) {
  const { authenticatedFetch } = useAuth();
  const queryClient = useQueryClient();
  return useMutation<Payment, ApiRequestError, { paymentId: string } & ReversePaymentInput>({
    mutationFn: ({ paymentId, reason }) => reversePayment(authenticatedFetch, contractId, paymentId, { reason }),
    onSuccess: () => {
      void queryClient.invalidateQueries({ queryKey: paymentKeys.list(contractId) });
      // A reversed payment may have been a schedule confirmation (its
      // `coversPeriodStart` carries over onto the reversal row) — the
      // "Platby" page's cached view of that period would otherwise still
      // show it as paid until its own unrelated refetch happens to run.
      void queryClient.invalidateQueries({ queryKey: paymentScheduleKeys.list });
    },
  });
}
