import { useMutation, useQueryClient } from "@tanstack/react-query";

import type { UnitInput } from "@/api/properties";
import { propertyKeys, unitKeys, updateUnit } from "@/api/properties";
import { useAuth } from "@/auth/AuthContext";

export function useUpdateUnit(unitId: string) {
  const { authenticatedFetch } = useAuth();
  const queryClient = useQueryClient();

  return useMutation({
    mutationFn: (unit: UnitInput) => updateUnit(authenticatedFetch, unitId, unit),
    onSuccess: (updated) => {
      queryClient.setQueryData(unitKeys.detail(unitId), updated);
      void queryClient.invalidateQueries({ queryKey: propertyKeys.detail(updated.propertyId) });
    },
  });
}
