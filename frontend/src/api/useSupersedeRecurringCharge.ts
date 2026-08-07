import { useMutation, useQueryClient } from "@tanstack/react-query";

import type { SupersedeRecurringChargeInput } from "@/api/recurringCharges";
import { recurringChargeKeys, supersedeRecurringCharge } from "@/api/recurringCharges";
import { monthlyObligationKeys } from "@/api/monthlyObligations";
import { useAuth } from "@/auth/useAuth";

export function useSupersedeRecurringCharge(contractId: string) {
  const { authenticatedFetch } = useAuth();
  const queryClient = useQueryClient();

  return useMutation({
    mutationFn: ({ chargeId, input }: { chargeId: string; input: SupersedeRecurringChargeInput }) =>
      supersedeRecurringCharge(authenticatedFetch, contractId, chargeId, input),
    onSuccess: () => {
      // Both the closed previous version and the new current one live
      // under the same list query — refetching it is simpler than
      // patching two rows into the cached array by hand.
      void queryClient.invalidateQueries({ queryKey: recurringChargeKeys.forContract(contractId) });
      // A supersession invalidates already-generated obligations from the
      // new version's own validFrom month onward — refetch so the
      // obligation timeline never keeps showing rows the server has
      // already deleted.
      void queryClient.invalidateQueries({ queryKey: monthlyObligationKeys.forContract(contractId) });
    },
  });
}
