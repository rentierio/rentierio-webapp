import { useMutation, useQueryClient } from "@tanstack/react-query";

import { archiveProperty, propertyKeys } from "@/api/properties";
import { useAuth } from "@/auth/AuthContext";

export function useArchiveProperty(propertyId: string) {
  const { authenticatedFetch } = useAuth();
  const queryClient = useQueryClient();

  return useMutation({
    mutationFn: (cascadeArchiveUnits: boolean) =>
      archiveProperty(authenticatedFetch, propertyId, cascadeArchiveUnits),
    onSuccess: (archived) => {
      queryClient.setQueryData(propertyKeys.detail(propertyId), archived);
      void queryClient.invalidateQueries({ queryKey: propertyKeys.lists() });
    },
  });
}
