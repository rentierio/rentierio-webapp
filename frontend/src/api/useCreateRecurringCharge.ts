import { useMutation, useQueryClient } from "@tanstack/react-query";

import type { CreateRecurringChargeInput } from "@/api/recurringCharges";
import { createRecurringCharge, recurringChargeKeys } from "@/api/recurringCharges";
import { useAuth } from "@/auth/useAuth";

export function useCreateRecurringCharge(contractId: string) {
  const { authenticatedFetch } = useAuth();
  const queryClient = useQueryClient();

  return useMutation({
    mutationFn: (input: CreateRecurringChargeInput) =>
      createRecurringCharge(authenticatedFetch, contractId, input),
    onSuccess: () => {
      void queryClient.invalidateQueries({ queryKey: recurringChargeKeys.forContract(contractId) });
    },
  });
}
