import { useMutation, useQueryClient } from "@tanstack/react-query";

import type { PersonInput } from "@/api/people";
import { personKeys, updatePerson } from "@/api/people";
import { contractKeys } from "@/api/rentalContracts";
import { useAuth } from "@/auth/useAuth";

export function useUpdatePerson(personId: string) {
  const { authenticatedFetch } = useAuth();
  const queryClient = useQueryClient();

  return useMutation({
    mutationFn: (person: PersonInput) => updatePerson(authenticatedFetch, personId, person),
    onSuccess: (updated) => {
      queryClient.setQueryData(personKeys.detail(personId), updated);
      void queryClient.invalidateQueries({ queryKey: personKeys.lists() });
      // A renamed person's display name may already be cached inside a
      // contract's party list (list/detail/unit-history responses).
      void queryClient.invalidateQueries({ queryKey: contractKeys.all });
    },
  });
}
