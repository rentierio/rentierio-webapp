import { useMutation, useQueryClient } from "@tanstack/react-query";

import type { UnitInput } from "@/api/properties";
import { createUnit, propertyKeys } from "@/api/properties";
import { useAuth } from "@/auth/AuthContext";

export function useCreateUnit(propertyId: string) {
  const { authenticatedFetch } = useAuth();
  const queryClient = useQueryClient();

  return useMutation({
    mutationFn: (unit: UnitInput) => createUnit(authenticatedFetch, propertyId, unit),
    onSuccess: () => {
      void queryClient.invalidateQueries({ queryKey: propertyKeys.detail(propertyId) });
      void queryClient.invalidateQueries({ queryKey: propertyKeys.lists() });
    },
  });
}
