import { useQuery } from "@tanstack/react-query";

import type { ApiRequestError, UnitSummary } from "@/api/properties";
import { fetchUnit, unitKeys } from "@/api/properties";
import { useAuth } from "@/auth/AuthContext";

/** A single unit by id, independent of its parent property — used by the
 * standalone unit edit page (`/app/units/:unitId/edit`), whose route only
 * carries a unit id. */
export function useUnit(unitId: string | undefined) {
  const { authenticatedFetch } = useAuth();
  return useQuery<UnitSummary, ApiRequestError>({
    queryKey: unitKeys.detail(unitId ?? ""),
    queryFn: ({ signal }) => fetchUnit(authenticatedFetch, unitId as string, signal),
    enabled: unitId !== undefined,
  });
}
