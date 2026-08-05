import { useQuery } from "@tanstack/react-query";

import type { ContractSummary } from "@/api/rentalContracts";
import { contractKeys, fetchContractsForUnit } from "@/api/rentalContracts";
import type { ApiRequestError } from "@/api/http";
import { useAuth } from "@/auth/useAuth";

/** A unit's full contract history (current, upcoming, and historical) —
 * used by the unit detail page to derive and display occupancy. Unit
 * occupancy is never stored on the unit itself; this is the only source
 * of truth for it. */
export function useUnitContracts(unitId: string | undefined) {
  const { authenticatedFetch } = useAuth();
  return useQuery<{ contracts: ContractSummary[] }, ApiRequestError>({
    queryKey: contractKeys.forUnit(unitId ?? ""),
    queryFn: ({ signal }) => fetchContractsForUnit(authenticatedFetch, unitId as string, signal),
    enabled: unitId !== undefined,
  });
}
