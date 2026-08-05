import { useMutation, useQueryClient } from "@tanstack/react-query";

import { archiveUnit, propertyKeys, unitKeys } from "@/api/properties";
import { useAuth } from "@/auth/AuthContext";

export function useArchiveUnit() {
  const { authenticatedFetch } = useAuth();
  const queryClient = useQueryClient();

  return useMutation({
    mutationFn: (unitId: string) => archiveUnit(authenticatedFetch, unitId),
    onSuccess: (archived) => {
      queryClient.setQueryData(unitKeys.detail(archived.id), archived);
      void queryClient.invalidateQueries({ queryKey: propertyKeys.detail(archived.propertyId) });
      void queryClient.invalidateQueries({ queryKey: propertyKeys.lists() });
    },
  });
}
