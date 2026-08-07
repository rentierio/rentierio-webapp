import { useMutation, useQueryClient } from "@tanstack/react-query";

import { endRecurringCharge, recurringChargeKeys } from "@/api/recurringCharges";
import { monthlyObligationKeys } from "@/api/monthlyObligations";
import { useAuth } from "@/auth/useAuth";

export function useEndRecurringCharge(contractId: string) {
  const { authenticatedFetch } = useAuth();
  const queryClient = useQueryClient();

  return useMutation({
    mutationFn: ({ chargeId, validTo }: { chargeId: string; validTo: string }) =>
      endRecurringCharge(authenticatedFetch, contractId, chargeId, validTo),
    onSuccess: () => {
      void queryClient.invalidateQueries({ queryKey: recurringChargeKeys.forContract(contractId) });
      // Ending a charge invalidates already-generated obligations from
      // its own ending validTo month onward — refetch so the obligation
      // timeline never keeps showing rows the server has already deleted.
      void queryClient.invalidateQueries({ queryKey: monthlyObligationKeys.forContract(contractId) });
    },
  });
}
