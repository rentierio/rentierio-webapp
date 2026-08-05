import { useMutation, useQueryClient } from "@tanstack/react-query";

import type { ContractInput } from "@/api/rentalContracts";
import { contractKeys, updateContract } from "@/api/rentalContracts";
import { useAuth } from "@/auth/useAuth";

export function useUpdateContract(contractId: string) {
  const { authenticatedFetch } = useAuth();
  const queryClient = useQueryClient();

  return useMutation({
    mutationFn: (contract: ContractInput) => updateContract(authenticatedFetch, contractId, contract),
    onSuccess: (updated) => {
      queryClient.setQueryData(contractKeys.detail(contractId), updated);
      void queryClient.invalidateQueries({ queryKey: contractKeys.lists() });
      void queryClient.invalidateQueries({ queryKey: contractKeys.forUnit(updated.unitId) });
    },
  });
}
