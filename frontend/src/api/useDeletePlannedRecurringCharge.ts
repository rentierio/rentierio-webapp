import { useMutation, useQueryClient } from "@tanstack/react-query";

import { deletePlannedRecurringCharge, recurringChargeKeys } from "@/api/recurringCharges";
import { monthlyObligationKeys } from "@/api/monthlyObligations";
import { useAuth } from "@/auth/useAuth";

export function useDeletePlannedRecurringCharge(contractId: string) {
  const { authenticatedFetch } = useAuth();
  const queryClient = useQueryClient();

  return useMutation({
    mutationFn: (chargeId: string) => deletePlannedRecurringCharge(authenticatedFetch, contractId, chargeId),
    onSuccess: () => {
      void queryClient.invalidateQueries({ queryKey: recurringChargeKeys.forContract(contractId) });
      void queryClient.invalidateQueries({ queryKey: monthlyObligationKeys.forContract(contractId) });
    },
  });
}
