import { useQuery } from "@tanstack/react-query";

import type { ApiRequestError, PropertySummary } from "@/api/properties";
import { fetchProperties, propertyKeys } from "@/api/properties";
import { useAuth } from "@/auth/AuthContext";

/** Active properties for the current workspace, used by the properties
 * list page. */
export function useProperties() {
  const { authenticatedFetch } = useAuth();
  return useQuery<{ properties: PropertySummary[] }, ApiRequestError>({
    queryKey: propertyKeys.lists(),
    queryFn: ({ signal }) => fetchProperties(authenticatedFetch, signal),
  });
}
