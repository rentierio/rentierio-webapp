import { useMutation, useQueryClient } from "@tanstack/react-query";

import { archiveProperty, propertyKeys, unitKeys } from "@/api/properties";
import { useAuth } from "@/auth/AuthContext";

export function useArchiveProperty(propertyId: string) {
  const { authenticatedFetch } = useAuth();
  const queryClient = useQueryClient();

  return useMutation({
    mutationFn: (cascadeArchiveUnits: boolean) =>
      archiveProperty(authenticatedFetch, propertyId, cascadeArchiveUnits),
    onSuccess: (archived, cascadeArchiveUnits) => {
      queryClient.setQueryData(propertyKeys.detail(propertyId), archived);
      void queryClient.invalidateQueries({ queryKey: propertyKeys.lists() });
      if (cascadeArchiveUnits) {
        // A cascade archives every one of this property's units too — any
        // standalone unit-by-id cache (the /app/units/:unitId/edit page)
        // would otherwise keep showing a stale "active" status.
        void queryClient.invalidateQueries({ queryKey: unitKeys.all });
      }
    },
  });
}
