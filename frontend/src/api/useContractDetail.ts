import { useQuery } from "@tanstack/react-query";

import type { ContractSummary } from "@/api/rentalContracts";
import { contractKeys, fetchContractDetail } from "@/api/rentalContracts";
import type { ApiRequestError } from "@/api/http";
import { useAuth } from "@/auth/useAuth";

export function useContractDetail(contractId: string | undefined) {
  const { authenticatedFetch } = useAuth();
  return useQuery<ContractSummary, ApiRequestError>({
    queryKey: contractKeys.detail(contractId ?? ""),
    queryFn: ({ signal }) => fetchContractDetail(authenticatedFetch, contractId as string, signal),
    enabled: contractId !== undefined,
    // The contract-detail shell and every one of its tabs call this hook
    // with the same key — TanStack Query only dedupes *simultaneous*
    // fetches, not a tab mounting after the shell's own fetch already
    // resolved, so without a staleTime every tab switch would refire this
    // request. Any mutation that actually changes the contract already
    // invalidates this key directly, so a short staleTime doesn't risk
    // showing stale data after an edit — it only skips the redundant
    // refetch while nothing has changed.
    staleTime: 30_000,
  });
}
