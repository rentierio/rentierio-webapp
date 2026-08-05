import { useMutation, useQueryClient } from "@tanstack/react-query";

import type { PersonInput } from "@/api/people";
import { createPerson, personKeys } from "@/api/people";
import { useAuth } from "@/auth/useAuth";

export function useCreatePerson() {
  const { authenticatedFetch } = useAuth();
  const queryClient = useQueryClient();

  return useMutation({
    mutationFn: (person: PersonInput) => createPerson(authenticatedFetch, person),
    onSuccess: (created) => {
      queryClient.setQueryData(personKeys.detail(created.id), created);
      void queryClient.invalidateQueries({ queryKey: personKeys.lists() });
    },
  });
}
