import { useQuery } from "@tanstack/react-query";

import type { ApiRequestError, PropertyDetail } from "@/api/properties";
import { fetchPropertyDetail, propertyKeys } from "@/api/properties";
import { useAuth } from "@/auth/AuthContext";

/** A single property's detail, including its active units — used by the
 * property detail, edit, and add-unit pages. */
export function usePropertyDetail(propertyId: string | undefined) {
  const { authenticatedFetch } = useAuth();
  return useQuery<PropertyDetail, ApiRequestError>({
    queryKey: propertyKeys.detail(propertyId ?? ""),
    queryFn: ({ signal }) => fetchPropertyDetail(authenticatedFetch, propertyId as string, signal),
    enabled: propertyId !== undefined,
  });
}
