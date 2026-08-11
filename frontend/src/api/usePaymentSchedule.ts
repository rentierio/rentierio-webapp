import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";

import type { ApiRequestError } from "@/api/http";
import {
  confirmScheduledPayment,
  fetchPaymentSchedule,
  paymentScheduleKeys,
  type ConfirmScheduledPaymentInput,
} from "@/api/paymentSchedule";
import type { Payment } from "@/api/payments";
import { useAuth } from "@/auth/useAuth";

export function usePaymentSchedule() {
  const { authenticatedFetch } = useAuth();
  return useQuery({
    queryKey: paymentScheduleKeys.list,
    queryFn: ({ signal }) => fetchPaymentSchedule(authenticatedFetch, signal),
  });
}

export function useConfirmScheduledPayment() {
  const { authenticatedFetch } = useAuth();
  const queryClient = useQueryClient();
  return useMutation<
    Payment,
    ApiRequestError,
    { contractId: string; periodStart: string } & ConfirmScheduledPaymentInput
  >({
    mutationFn: ({ contractId, periodStart, receivedOn }) =>
      confirmScheduledPayment(authenticatedFetch, contractId, periodStart, { receivedOn }),
    onSuccess: () => queryClient.invalidateQueries({ queryKey: paymentScheduleKeys.list }),
  });
}
