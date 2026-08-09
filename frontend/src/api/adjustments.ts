import type { AuthenticatedFetch } from "@/api/http";
import { requestJson, requestNoContent } from "@/api/http";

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

/** Only a not-yet-effective adjustment is editable this way — every field
 * may change (unlike a recurring charge's narrower planned-edit), since an
 * adjustment has no supersession chain or identity another row keys off of
 * (see `PATCH .../adjustments/:adjustmentId`'s doc comment in
 * `crates/api/src/adjustments/routes.rs`). There is still no currency
 * field to pick, for the same reason `CreateAdjustmentInput` has none. */
export interface EditPlannedAdjustmentInput {
  kind: AdjustmentKind;
  amountMinor: number;
  currencyCode: string;
  effectiveOn: string;
  reason: string;
}

export function editPlannedAdjustment(
  fetcher: AuthenticatedFetch,
  contractId: string,
  adjustmentId: string,
  input: EditPlannedAdjustmentInput,
): Promise<Adjustment> {
  return requestJson(fetcher, `/rental-contracts/${contractId}/adjustments/${adjustmentId}`, {
    method: "PATCH",
    body: JSON.stringify(input),
  });
}

/** A genuine hard delete — only valid for a not-yet-effective adjustment
 * (see `db::adjustments::delete_planned`'s doc comment) — so there is no
 * resource left to return; the backend responds `204 No Content`. */
export function deletePlannedAdjustment(
  fetcher: AuthenticatedFetch,
  contractId: string,
  adjustmentId: string,
): Promise<void> {
  return requestNoContent(fetcher, `/rental-contracts/${contractId}/adjustments/${adjustmentId}`, {
    method: "DELETE",
  });
}
