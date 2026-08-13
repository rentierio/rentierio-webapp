import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";

import {
  bankStatementImportKeys,
  createBankStatementImport,
  fetchBankStatementImports,
  fetchStagedPaymentCandidates,
  type BankStatementImport,
  type CreateBankStatementImportInput,
} from "@/api/bankStatementImports";
import type { ApiRequestError } from "@/api/http";
import { useAuth } from "@/auth/useAuth";

export function useBankStatementImports() {
  const { authenticatedFetch } = useAuth();
  return useQuery({
    queryKey: bankStatementImportKeys.list,
    queryFn: ({ signal }) => fetchBankStatementImports(authenticatedFetch, signal),
  });
}

export function useCreateBankStatementImport() {
  const { authenticatedFetch } = useAuth();
  const queryClient = useQueryClient();
  return useMutation<BankStatementImport, ApiRequestError, CreateBankStatementImportInput>({
    mutationFn: (input) => createBankStatementImport(authenticatedFetch, input),
    onSuccess: () => {
      void queryClient.invalidateQueries({ queryKey: bankStatementImportKeys.list });
    },
  });
}

/** `importId === null` disables the query entirely (nothing selected
 * yet) — mirrors `usePaymentReallocations`'/`useAllocationPeriods`' own
 * `enabled`-gated shape for a lazily-fetched, click-to-reveal detail. */
export function useStagedPaymentCandidates(importId: string | null) {
  const { authenticatedFetch } = useAuth();
  return useQuery({
    queryKey: bankStatementImportKeys.candidates(importId ?? ""),
    queryFn: ({ signal }) =>
      fetchStagedPaymentCandidates(authenticatedFetch, importId as string, signal),
    enabled: importId !== null,
  });
}
