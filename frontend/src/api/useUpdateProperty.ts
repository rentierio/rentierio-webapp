import { useMutation, useQueryClient } from "@tanstack/react-query";

import type { PropertyInput } from "@/api/properties";
import { propertyKeys, updateProperty } from "@/api/properties";
import { contractKeys } from "@/api/rentalContracts";
import { personKeys } from "@/api/people";
import { useAuth } from "@/auth/useAuth";

export function useUpdateProperty(propertyId: string) {
  const { authenticatedFetch } = useAuth();
  const queryClient = useQueryClient();

  return useMutation({
    mutationFn: (property: PropertyInput) =>
      updateProperty(authenticatedFetch, propertyId, property),
    onSuccess: (updated) => {
      queryClient.setQueryData(propertyKeys.detail(propertyId), updated);
      void queryClient.invalidateQueries({ queryKey: propertyKeys.lists() });
      // Contract summaries and the people list cache this property's name
      // (propertyName / currentPropertyName) — a rename must refresh both.
      void queryClient.invalidateQueries({ queryKey: contractKeys.all });
      void queryClient.invalidateQueries({ queryKey: personKeys.all });
    },
  });
}
