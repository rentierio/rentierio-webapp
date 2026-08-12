import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";

import { accountSummaryKeys } from "@/api/accountSummary";
import type { ApiRequestError } from "@/api/http";
import {
  confirmScheduledPayment,
  fetchPaymentSchedule,
  paymentScheduleKeys,
  type ConfirmScheduledPaymentInput,
} from "@/api/paymentSchedule";
import { paymentKeys, type Payment } from "@/api/payments";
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
    onSuccess: (_result, { contractId }) => {
      void queryClient.invalidateQueries({ queryKey: paymentScheduleKeys.list });
      // A confirmation inserts an ordinary payment — the contract's own
      // "Předpisy a platby" ledger would otherwise miss it until its own
      // unrelated refetch happens to run.
      void queryClient.invalidateQueries({ queryKey: paymentKeys.list(contractId) });
      void queryClient.invalidateQueries({ queryKey: accountSummaryKeys.forContract(contractId) });
    },
  });
}
