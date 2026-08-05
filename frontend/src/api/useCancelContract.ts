import { useMutation, useQueryClient } from "@tanstack/react-query";

import { cancelContract, contractKeys } from "@/api/rentalContracts";
import { personKeys } from "@/api/people";
import { useAuth } from "@/auth/useAuth";

export function useCancelContract(contractId: string) {
  const { authenticatedFetch } = useAuth();
  const queryClient = useQueryClient();

  return useMutation({
    mutationFn: () => cancelContract(authenticatedFetch, contractId),
    onSuccess: (cancelled) => {
      queryClient.setQueryData(contractKeys.detail(contractId), cancelled);
      void queryClient.invalidateQueries({ queryKey: contractKeys.lists() });
      void queryClient.invalidateQueries({ queryKey: contractKeys.forUnit(cancelled.unitId) });
      // Cancelling frees the unit's period, which may change what the
      // people list shows as each party's current unit.
      void queryClient.invalidateQueries({ queryKey: personKeys.lists() });
    },
  });
}
