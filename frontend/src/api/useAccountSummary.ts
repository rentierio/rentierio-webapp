import { useQuery } from "@tanstack/react-query";

import { accountSummaryKeys, fetchAccountSummary } from "@/api/accountSummary";
import { useAuth } from "@/auth/useAuth";

/** `asOf` can be a transient `""` while a native `<input type="date">` is
 * mid-edit (cleared, or a partial year/month/day typed by hand) — disabled
 * rather than fired with an empty value, which the server would reject as
 * a plain-text 400 (not this app's JSON error envelope), leaving the
 * section stuck showing a generic failure with no way to recover short of
 * picking a new date. */
export function useAccountSummary(contractId: string, asOf: string) {
  const { authenticatedFetch } = useAuth();
  return useQuery({
    queryKey: accountSummaryKeys.detail(contractId, asOf),
    queryFn: ({ signal }) => fetchAccountSummary(authenticatedFetch, contractId, asOf, signal),
    enabled: asOf !== "",
  });
}
