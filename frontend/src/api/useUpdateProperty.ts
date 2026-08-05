import { useMutation, useQueryClient } from "@tanstack/react-query";

import type { PropertyInput } from "@/api/properties";
import { propertyKeys, updateProperty } from "@/api/properties";
import { useAuth } from "@/auth/AuthContext";

export function useUpdateProperty(propertyId: string) {
  const { authenticatedFetch } = useAuth();
  const queryClient = useQueryClient();

  return useMutation({
    mutationFn: (property: PropertyInput) =>
      updateProperty(authenticatedFetch, propertyId, property),
    onSuccess: (updated) => {
      queryClient.setQueryData(propertyKeys.detail(propertyId), updated);
      void queryClient.invalidateQueries({ queryKey: propertyKeys.lists() });
    },
  });
}
