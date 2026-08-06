import { useQuery } from "@tanstack/react-query";

import type { ContractListFilter, ContractSummary } from "@/api/rentalContracts";
import { contractKeys, fetchContracts } from "@/api/rentalContracts";
import type { ApiRequestError } from "@/api/http";
import { useAuth } from "@/auth/useAuth";

export function useContracts(filter: ContractListFilter = "all") {
  const { authenticatedFetch } = useAuth();
  return useQuery<{ contracts: ContractSummary[] }, ApiRequestError>({
    queryKey: contractKeys.list(filter),
    queryFn: ({ signal }) => fetchContracts(authenticatedFetch, filter, signal),
  });
}
