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
  });
}
