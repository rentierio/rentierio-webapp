import { useMutation, useQueryClient } from "@tanstack/react-query";

import type { UnitInput } from "@/api/properties";
import { propertyKeys, unitKeys, updateUnit } from "@/api/properties";
import { contractKeys } from "@/api/rentalContracts";
import { personKeys } from "@/api/people";
import { useAuth } from "@/auth/useAuth";

export function useUpdateUnit(unitId: string) {
  const { authenticatedFetch } = useAuth();
  const queryClient = useQueryClient();

  return useMutation({
    mutationFn: (unit: UnitInput) => updateUnit(authenticatedFetch, unitId, unit),
    onSuccess: (updated) => {
      queryClient.setQueryData(unitKeys.detail(unitId), updated);
      void queryClient.invalidateQueries({ queryKey: propertyKeys.detail(updated.propertyId) });
      // Contract summaries and the people list cache this unit's name
      // (unitName / currentUnitName) — a rename must refresh both.
      void queryClient.invalidateQueries({ queryKey: contractKeys.all });
      void queryClient.invalidateQueries({ queryKey: personKeys.all });
    },
  });
}
