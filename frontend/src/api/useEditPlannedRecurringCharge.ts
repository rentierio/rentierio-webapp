import { useMutation, useQueryClient } from "@tanstack/react-query";

import type { EditPlannedRecurringChargeInput } from "@/api/recurringCharges";
import { editPlannedRecurringCharge, recurringChargeKeys } from "@/api/recurringCharges";
import { monthlyObligationKeys } from "@/api/monthlyObligations";
import { useAuth } from "@/auth/useAuth";

export function useEditPlannedRecurringCharge(contractId: string) {
  const { authenticatedFetch } = useAuth();
  const queryClient = useQueryClient();

  return useMutation({
    mutationFn: ({ chargeId, input }: { chargeId: string; input: EditPlannedRecurringChargeInput }) =>
      editPlannedRecurringCharge(authenticatedFetch, contractId, chargeId, input),
    onSuccess: () => {
      void queryClient.invalidateQueries({ queryKey: recurringChargeKeys.forContract(contractId) });
      void queryClient.invalidateQueries({ queryKey: monthlyObligationKeys.forContract(contractId) });
    },
  });
}
