import type { AuthenticatedFetch } from "@/api/http";
import { requestJson } from "@/api/http";

// Stable English identifiers on the wire (see
// crates/domain/src/adjustment.rs); only the label shown to the user is
// Czech.
export type AdjustmentKind = "debit" | "credit";

export interface Adjustment {
  id: string;
  contractId: string;
  kind: AdjustmentKind;
  amountMinor: number;
  currencyCode: string;
  effectiveOn: string;
  reason: string;
  createdAt: string;
}

/** Matches `POST .../adjustments`'s body. There is no currency field to
 * pick — the frontend always sends the contract's own currency, the only
 * value the backend accepts (see
 * `domain::adjustment::validate_adjustment_currency_matches_contract`). */
export interface CreateAdjustmentInput {
  kind: AdjustmentKind;
  amountMinor: number;
  currencyCode: string;
  effectiveOn: string;
  reason: string;
}

export const adjustmentKeys = {
  all: ["adjustments"] as const,
  forContract: (contractId: string) => [...adjustmentKeys.all, "contract", contractId] as const,
};

export function fetchAdjustments(
  fetcher: AuthenticatedFetch,
  contractId: string,
  signal?: AbortSignal,
): Promise<{ adjustments: Adjustment[] }> {
  return requestJson(fetcher, `/rental-contracts/${contractId}/adjustments`, { signal });
}

export function createAdjustment(
  fetcher: AuthenticatedFetch,
  contractId: string,
  input: CreateAdjustmentInput,
): Promise<Adjustment> {
  return requestJson(fetcher, `/rental-contracts/${contractId}/adjustments`, {
    method: "POST",
    body: JSON.stringify(input),
  });
}
