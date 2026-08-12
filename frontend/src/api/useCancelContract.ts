import { useMutation, useQueryClient } from "@tanstack/react-query";

import { accountSummaryKeys } from "@/api/accountSummary";
import { cancelContract, contractKeys } from "@/api/rentalContracts";
import { personKeys } from "@/api/people";
import { monthlyObligationKeys } from "@/api/monthlyObligations";
import { adjustmentKeys } from "@/api/adjustments";
import { useAuth } from "@/auth/useAuth";

export function useCancelContract(contractId: string) {
  const { authenticatedFetch } = useAuth();
  const queryClient = useQueryClient();

  return useMutation({
    mutationFn: () => cancelContract(authenticatedFetch, contractId),
    onSuccess: (cancelled) => {
      queryClient.setQueryData(contractKeys.detail(contractId), cancelled);
      void queryClient.invalidateQueries({ queryKey: contractKeys.lists() });
      void queryClient.invalidateQueries({ queryKey: contractKeys.forUnit(cancelled.unitId) });
      // Cancelling frees the unit's period, which may change what the
      // people list shows as each party's current unit.
      void queryClient.invalidateQueries({ queryKey: personKeys.lists() });
      // Cancelling deletes every obligation and adjustment already
      // recorded against the contract (a cancelled tenancy never started
      // and can't owe either) — refetch both so their sections never keep
      // showing rows the server has already deleted.
      void queryClient.invalidateQueries({ queryKey: monthlyObligationKeys.forContract(contractId) });
      void queryClient.invalidateQueries({ queryKey: adjustmentKeys.forContract(contractId) });
      // Same reasoning as useTerminateContract: ContractDetailHeader sits
      // above the tab Outlet, so "Stav účtu" can already be mounted when
      // this fires and must not keep showing pre-cancellation figures.
      void queryClient.invalidateQueries({ queryKey: accountSummaryKeys.forContract(contractId) });
    },
  });
}
