import { useMutation, useQueryClient } from "@tanstack/react-query";

import type { CreateRecurringChargeInput } from "@/api/recurringCharges";
import { createRecurringCharge, recurringChargeKeys } from "@/api/recurringCharges";
import { monthlyObligationKeys } from "@/api/monthlyObligations";
import { useAuth } from "@/auth/useAuth";

export function useCreateRecurringCharge(contractId: string) {
  const { authenticatedFetch } = useAuth();
  const queryClient = useQueryClient();

  return useMutation({
    mutationFn: (input: CreateRecurringChargeInput) =>
      createRecurringCharge(authenticatedFetch, contractId, input),
    onSuccess: () => {
      void queryClient.invalidateQueries({ queryKey: recurringChargeKeys.forContract(contractId) });
      // A new charge invalidates already-generated obligations from its
      // own validFrom month onward (see CLAUDE.md's "Monthly obligations"
      // rules) — refetch so the obligation timeline never keeps showing
      // rows the server has already deleted.
      void queryClient.invalidateQueries({ queryKey: monthlyObligationKeys.forContract(contractId) });
    },
  });
}
