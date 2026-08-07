import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";

import {
  closeDeposit,
  createDepositTransaction,
  depositKeys,
  fetchDepositLedger,
  type DepositClosing,
  type DepositClosingInput,
  type DepositTransaction,
  type DepositTransactionInput,
} from "@/api/deposits";
import type { ApiRequestError } from "@/api/http";
import { useAuth } from "@/auth/useAuth";

export function useDepositLedger(contractId: string) {
  const { authenticatedFetch } = useAuth();
  return useQuery({
    queryKey: depositKeys.ledger(contractId),
    queryFn: ({ signal }) => fetchDepositLedger(authenticatedFetch, contractId, signal),
  });
}

export function useCreateDepositTransaction(contractId: string) {
  const { authenticatedFetch } = useAuth();
  const queryClient = useQueryClient();
  return useMutation<DepositTransaction, ApiRequestError, DepositTransactionInput>({
    mutationFn: (input) => createDepositTransaction(authenticatedFetch, contractId, input),
    onSuccess: () => queryClient.invalidateQueries({ queryKey: depositKeys.ledger(contractId) }),
  });
}

export function useCloseDeposit(contractId: string) {
  const { authenticatedFetch } = useAuth();
  const queryClient = useQueryClient();
  return useMutation<DepositClosing, ApiRequestError, DepositClosingInput>({
    mutationFn: (input) => closeDeposit(authenticatedFetch, contractId, input),
    onSuccess: () => queryClient.invalidateQueries({ queryKey: depositKeys.ledger(contractId) }),
  });
}
