import { useMutation, useQueryClient } from "@tanstack/react-query";

import type { PropertyInput, UnitInput } from "@/api/properties";
import { createProperty, propertyKeys } from "@/api/properties";
import { useAuth } from "@/auth/AuthContext";

/** The wizard's final submission: property and all initial units in one
 * atomic backend request (see `crates/api/src/properties/routes.rs`'s
 * `create_property`). */
export function useCreateProperty() {
  const { authenticatedFetch } = useAuth();
  const queryClient = useQueryClient();

  return useMutation({
    mutationFn: ({ property, units }: { property: PropertyInput; units: UnitInput[] }) =>
      createProperty(authenticatedFetch, property, units),
    onSuccess: (created) => {
      queryClient.setQueryData(propertyKeys.detail(created.id), created);
      void queryClient.invalidateQueries({ queryKey: propertyKeys.lists() });
    },
  });
}
