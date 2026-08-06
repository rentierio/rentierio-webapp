import { useMutation, useQueryClient } from "@tanstack/react-query";

import { archivePerson, personKeys } from "@/api/people";
import { contractKeys } from "@/api/rentalContracts";
import { useAuth } from "@/auth/useAuth";

export function useArchivePerson() {
  const { authenticatedFetch } = useAuth();
  const queryClient = useQueryClient();

  return useMutation({
    mutationFn: (personId: string) => archivePerson(authenticatedFetch, personId),
    onSuccess: (archived) => {
      queryClient.setQueryData(personKeys.detail(archived.id), archived);
      void queryClient.invalidateQueries({ queryKey: personKeys.lists() });
      // Existing contracts show this person's current (now archived)
      // status in their party list.
      void queryClient.invalidateQueries({ queryKey: contractKeys.all });
    },
  });
}
