import { useMutation, useQueryClient } from "@tanstack/react-query";

import { contractKeys, terminateContract } from "@/api/rentalContracts";
import { personKeys } from "@/api/people";
import { useAuth } from "@/auth/useAuth";

export function useTerminateContract(contractId: string) {
  const { authenticatedFetch } = useAuth();
  const queryClient = useQueryClient();

  return useMutation({
    mutationFn: (terminatedOn: string) => terminateContract(authenticatedFetch, contractId, terminatedOn),
    onSuccess: (terminated) => {
      queryClient.setQueryData(contractKeys.detail(contractId), terminated);
      void queryClient.invalidateQueries({ queryKey: contractKeys.lists() });
      void queryClient.invalidateQueries({ queryKey: contractKeys.forUnit(terminated.unitId) });
      void queryClient.invalidateQueries({ queryKey: personKeys.lists() });
    },
  });
}
