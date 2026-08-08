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

// No frontend UI currently generates or lists monthly obligations (the
// manual "Vygenerovat" flow was removed — see git history for
// `ObligationTimelineSection.tsx` — pending a real automatic replacement).
// `monthlyObligationKeys` stays because contract/charge mutations that the
// backend already invalidates obligations for (cancel, terminate, update,
// and recurring-charge create/supersede/end) still need to invalidate this
// query key so a future obligations UI never reads stale cached rows.
export const monthlyObligationKeys = {
  all: ["monthlyObligations"] as const,
  forContract: (contractId: string) =>
    [...monthlyObligationKeys.all, "contract", contractId] as const,
};
