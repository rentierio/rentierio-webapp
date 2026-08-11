import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";

import { allocationPeriodKeys, fetchAllocationPeriods } from "@/api/paymentAllocationPeriods";
import {
  createPayment,
  fetchPaymentReallocations,
  fetchPayments,
  paymentKeys,
  reallocatePayment,
  reversePayment,
  type CreatePaymentInput,
  type Payment,
  type ReallocatePaymentInput,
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

/** The candidate periods a reallocation dialog offers — every period the
 * contract has generated obligations for, with what's already allocated to
 * it across every payment (Phase 3, PR 3.4). */
export function useAllocationPeriods(contractId: string, enabled: boolean) {
  const { authenticatedFetch } = useAuth();
  return useQuery({
    queryKey: allocationPeriodKeys.list(contractId),
    queryFn: ({ signal }) => fetchAllocationPeriods(authenticatedFetch, contractId, signal),
    enabled,
  });
}

/** A single payment's own reallocation history — fetched on demand only
 * when its "Historie přealokací" disclosure is actually opened, not
 * alongside the main payment list. */
export function usePaymentReallocations(contractId: string, paymentId: string, enabled: boolean) {
  const { authenticatedFetch } = useAuth();
  return useQuery({
    queryKey: paymentKeys.reallocations(contractId, paymentId),
    queryFn: ({ signal }) => fetchPaymentReallocations(authenticatedFetch, contractId, paymentId, signal),
    enabled,
  });
}

export function useReallocatePayment(contractId: string) {
  const { authenticatedFetch } = useAuth();
  const queryClient = useQueryClient();
  return useMutation<Payment, ApiRequestError, { paymentId: string } & ReallocatePaymentInput>({
    mutationFn: ({ paymentId, reason, allocations }) =>
      reallocatePayment(authenticatedFetch, contractId, paymentId, { reason, allocations }),
    onSuccess: (_data, { paymentId }) => {
      void queryClient.invalidateQueries({ queryKey: paymentKeys.list(contractId) });
      void queryClient.invalidateQueries({ queryKey: paymentKeys.reallocations(contractId, paymentId) });
      void queryClient.invalidateQueries({ queryKey: allocationPeriodKeys.list(contractId) });
      // A reallocation can move money into or out of "this month"/"next
      // month" — the same cache staleness `useReversePayment` already
      // documents for the "Platby" page's schedule view.
      void queryClient.invalidateQueries({ queryKey: paymentScheduleKeys.list });
    },
  });
}
