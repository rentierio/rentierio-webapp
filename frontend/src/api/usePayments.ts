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
    onSuccess: () => queryClient.invalidateQueries({ queryKey: paymentKeys.list(contractId) }),
  });
}
