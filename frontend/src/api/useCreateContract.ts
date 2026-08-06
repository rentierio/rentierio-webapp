import { useMutation, useQueryClient } from "@tanstack/react-query";

import type { CreateContractRequest } from "@/api/rentalContracts";
import { contractKeys, createContract } from "@/api/rentalContracts";
import { personKeys } from "@/api/people";
import { useAuth } from "@/auth/useAuth";

/** The wizard's final submission: the contract, every new inline person,
 * and every party row are created atomically by the backend (see
 * `db::rental_contracts::create_with_parties`). */
export function useCreateContract() {
  const { authenticatedFetch } = useAuth();
  const queryClient = useQueryClient();

  return useMutation({
    mutationFn: (request: CreateContractRequest) => createContract(authenticatedFetch, request),
    onSuccess: (created) => {
      queryClient.setQueryData(contractKeys.detail(created.id), created);
      void queryClient.invalidateQueries({ queryKey: contractKeys.lists() });
      void queryClient.invalidateQueries({ queryKey: contractKeys.forUnit(created.unitId) });
      // New (and newly-attached existing) people change the people list's
      // "current unit" column and, for an existing person, their own
      // detail page's contract history.
      void queryClient.invalidateQueries({ queryKey: personKeys.all });
    },
  });
}
