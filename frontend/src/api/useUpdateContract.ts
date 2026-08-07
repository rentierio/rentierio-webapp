import { useMutation, useQueryClient } from "@tanstack/react-query";

import type { ContractInput } from "@/api/rentalContracts";
import { contractKeys, updateContract } from "@/api/rentalContracts";
import { personKeys } from "@/api/people";
import { monthlyObligationKeys } from "@/api/monthlyObligations";
import { useAuth } from "@/auth/useAuth";

export function useUpdateContract(contractId: string) {
  const { authenticatedFetch } = useAuth();
  const queryClient = useQueryClient();

  return useMutation({
    mutationFn: (contract: ContractInput) => updateContract(authenticatedFetch, contractId, contract),
    onSuccess: (updated) => {
      queryClient.setQueryData(contractKeys.detail(contractId), updated);
      void queryClient.invalidateQueries({ queryKey: contractKeys.lists() });
      void queryClient.invalidateQueries({ queryKey: contractKeys.forUnit(updated.unitId) });
      // A date change (e.g. extending endsOn, or shortening it) can change
      // what the people list shows as a party's current unit, and each
      // party's own detail page renders this same contract from its
      // personKeys.detail cache — invalidate the whole "people" family,
      // not just the list.
      void queryClient.invalidateQueries({ queryKey: personKeys.all });
      // An edit deletes every obligation whenever it changes a field the
      // calculation reads (startsOn/endsOn/rent/currency/paymentDueDay) —
      // never on a metadata-only edit. The frontend can't tell which case
      // just happened, so it always refetches; a metadata-only edit just
      // costs one harmless extra request instead of risking a stale,
      // already-deleted row staying on screen after a terms change.
      void queryClient.invalidateQueries({ queryKey: monthlyObligationKeys.forContract(contractId) });
    },
  });
}
