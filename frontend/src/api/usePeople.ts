import { useQuery } from "@tanstack/react-query";

import type { PersonListFilter, PersonSummary } from "@/api/people";
import { fetchPeople, personKeys } from "@/api/people";
import type { ApiRequestError } from "@/api/http";
import { useAuth } from "@/auth/useAuth";

/** People for the current workspace — defaults to active people, used by
 * the people list page and the contract wizard's tenant selector. */
export function usePeople(filter: PersonListFilter = "active") {
  const { authenticatedFetch } = useAuth();
  return useQuery<{ people: PersonSummary[] }, ApiRequestError>({
    queryKey: personKeys.list(filter),
    queryFn: ({ signal }) => fetchPeople(authenticatedFetch, filter, signal),
  });
}
