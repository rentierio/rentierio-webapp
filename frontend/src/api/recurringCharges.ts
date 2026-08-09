import type { AuthenticatedFetch } from "@/api/http";
import { requestJson, requestNoContent } from "@/api/http";

// Stable English identifiers on the wire (see
// crates/domain/src/recurring_charge.rs); only the label shown to the user
// is Czech.
export type ChargeCategory =
  | "rent"
  | "water"
  | "electricity"
  | "gas"
  | "heating"
  | "waste"
  | "cleaning"
  | "common_area_electricity"
  | "internet"
  | "custom";

export interface RecurringChargeSummary {
  id: string;
  contractId: string;
  category: ChargeCategory;
  customLabel: string | null;
  amountMinor: number;
  currencyCode: string;
  validFrom: string;
  validTo: string | null;
  dueDay: number;
  participatesInSettlement: boolean;
  createdAt: string;
  updatedAt: string;
}

/** Everything a new charge's first version needs, matching `POST
 * .../recurring-charges`'s body. */
export interface CreateRecurringChargeInput {
  category: string;
  customLabel: string | null;
  amountMinor: number;
  currencyCode: string;
  validFrom: string;
  validTo: string | null;
  dueDay: number;
  participatesInSettlement: boolean;
}

/** The terms a supersession can change — no `category`/`customLabel`,
 * which stay fixed for the life of a charge definition (see
 * `domain::recurring_charge::NewRecurringChargeVersion`). */
export interface SupersedeRecurringChargeInput {
  amountMinor: number;
  currencyCode: string;
  validFrom: string;
  validTo: string | null;
  dueDay: number;
  participatesInSettlement: boolean;
}

export interface SupersedeRecurringChargeResponse {
  previous: RecurringChargeSummary;
  current: RecurringChargeSummary;
}

export const recurringChargeKeys = {
  all: ["recurringCharges"] as const,
  forContract: (contractId: string) => [...recurringChargeKeys.all, "contract", contractId] as const,
};

export function fetchRecurringCharges(
  fetcher: AuthenticatedFetch,
  contractId: string,
  signal?: AbortSignal,
): Promise<{ charges: RecurringChargeSummary[] }> {
  return requestJson(fetcher, `/rental-contracts/${contractId}/recurring-charges`, { signal });
}

export function createRecurringCharge(
  fetcher: AuthenticatedFetch,
  contractId: string,
  input: CreateRecurringChargeInput,
): Promise<RecurringChargeSummary> {
  return requestJson(fetcher, `/rental-contracts/${contractId}/recurring-charges`, {
    method: "POST",
    body: JSON.stringify(input),
  });
}

export function supersedeRecurringCharge(
  fetcher: AuthenticatedFetch,
  contractId: string,
  chargeId: string,
  input: SupersedeRecurringChargeInput,
): Promise<SupersedeRecurringChargeResponse> {
  return requestJson(
    fetcher,
    `/rental-contracts/${contractId}/recurring-charges/${chargeId}/supersede`,
    { method: "POST", body: JSON.stringify(input) },
  );
}

export function endRecurringCharge(
  fetcher: AuthenticatedFetch,
  contractId: string,
  chargeId: string,
  validTo: string,
): Promise<RecurringChargeSummary> {
  return requestJson(fetcher, `/rental-contracts/${contractId}/recurring-charges/${chargeId}/end`, {
    method: "POST",
    body: JSON.stringify({ validTo }),
  });
}

/** Only a not-yet-effective version's `amountMinor`/`validFrom` are
 * editable this way — every other field stays whatever the version
 * already has (see `PATCH .../recurring-charges/:chargeId`'s doc comment
 * in `crates/api/src/recurring_charges/routes.rs`). */
export interface EditPlannedRecurringChargeInput {
  amountMinor: number;
  validFrom: string;
}

export function editPlannedRecurringCharge(
  fetcher: AuthenticatedFetch,
  contractId: string,
  chargeId: string,
  input: EditPlannedRecurringChargeInput,
): Promise<RecurringChargeSummary> {
  return requestJson(fetcher, `/rental-contracts/${contractId}/recurring-charges/${chargeId}`, {
    method: "PATCH",
    body: JSON.stringify(input),
  });
}

/** A genuine hard delete — only valid for a not-yet-effective version (see
 * `db::recurring_charges::delete_planned`'s doc comment) — so there is no
 * resource left to return; the backend responds `204 No Content`. */
export function deletePlannedRecurringCharge(
  fetcher: AuthenticatedFetch,
  contractId: string,
  chargeId: string,
): Promise<void> {
  return requestNoContent(fetcher, `/rental-contracts/${contractId}/recurring-charges/${chargeId}`, {
    method: "DELETE",
  });
}
