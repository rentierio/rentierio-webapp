import type { AuthenticatedFetch } from "@/api/http";
import { requestJson } from "@/api/http";
import type { ChargeCategory } from "@/api/recurringCharges";

export interface MonthlyObligationSummary {
  id: string;
  contractId: string;
  /** `null` for a contractual-rent-fallback row (see
   * `domain::monthly_obligation`'s module doc comment). */
  recurringChargeId: string | null;
  category: ChargeCategory;
  customLabel: string | null;
  periodStart: string;
  amountMinor: number;
  currencyCode: string;
  dueOn: string;
  participatesInSettlement: boolean;
  isProrated: boolean;
  createdAt: string;
  updatedAt: string;
}

export const monthlyObligationKeys = {
  all: ["monthlyObligations"] as const,
  forContract: (contractId: string) =>
    [...monthlyObligationKeys.all, "contract", contractId] as const,
};

export function fetchMonthlyObligations(
  fetcher: AuthenticatedFetch,
  contractId: string,
  signal?: AbortSignal,
): Promise<{ obligations: MonthlyObligationSummary[] }> {
  return requestJson(fetcher, `/rental-contracts/${contractId}/obligations`, { signal });
}

/** `period` is the first day of a calendar month, e.g. `"2027-03-01"`. */
export function generateMonthlyObligations(
  fetcher: AuthenticatedFetch,
  contractId: string,
  period: string,
): Promise<{ obligations: MonthlyObligationSummary[] }> {
  return requestJson(fetcher, `/rental-contracts/${contractId}/obligations/generate`, {
    method: "POST",
    body: JSON.stringify({ period }),
  });
}
