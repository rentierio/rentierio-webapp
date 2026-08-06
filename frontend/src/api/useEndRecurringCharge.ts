import { useMutation, useQueryClient } from "@tanstack/react-query";

import { endRecurringCharge, recurringChargeKeys } from "@/api/recurringCharges";
import { useAuth } from "@/auth/useAuth";

export function useEndRecurringCharge(contractId: string) {
  const { authenticatedFetch } = useAuth();
  const queryClient = useQueryClient();

  return useMutation({
    mutationFn: ({ chargeId, validTo }: { chargeId: string; validTo: string }) =>
      endRecurringCharge(authenticatedFetch, contractId, chargeId, validTo),
    onSuccess: () => {
      void queryClient.invalidateQueries({ queryKey: recurringChargeKeys.forContract(contractId) });
    },
  });
}
