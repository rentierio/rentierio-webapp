import { useQuery } from "@tanstack/react-query";

import type { PersonDetail } from "@/api/people";
import { fetchPersonDetail, personKeys } from "@/api/people";
import type { ApiRequestError } from "@/api/http";
import { useAuth } from "@/auth/useAuth";

export function usePersonDetail(personId: string | undefined) {
  const { authenticatedFetch } = useAuth();
  return useQuery<PersonDetail, ApiRequestError>({
    queryKey: personKeys.detail(personId ?? ""),
    queryFn: ({ signal }) => fetchPersonDetail(authenticatedFetch, personId as string, signal),
    enabled: personId !== undefined,
  });
}
