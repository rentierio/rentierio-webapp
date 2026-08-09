import type { AuthenticatedFetch } from "@/api/http";
import { requestJson } from "@/api/http";
import type { PersonInput, PersonStatus } from "@/api/people";

/** A confirmed contract's single pending `endsOn` proposal — not yet real,
 * see CLAUDE.md's "People and rental contracts" section. `endsOn: null`
 * *within* this object means the proposal itself is to make the contract
 * indefinite; the whole field being `null` on `ContractSummary` means no
 * change is currently proposed. */
export interface PendingEndsOnChange {
  endsOn: string | null;
  proposedAt: string;
}

/** A confirmed contract's single pending `paymentDueDay` proposal — see
 * `PendingEndsOnChange`'s doc comment. */
export interface PendingPaymentDueDayChange {
  paymentDueDay: number;
  proposedAt: string;
}

/** A confirmed contract's single pending `monthlyRentAmountMinor`
 * proposal — see `PendingEndsOnChange`'s doc comment. Deliberately
 * independent of the `rent`-category recurring charge, which remains the
 * sole mechanism actually pricing what's billed. */
export interface PendingMonthlyRentAmountChange {
  monthlyRentAmountMinor: number;
  proposedAt: string;
}

export type ContractStatus = "confirmed" | "cancelled" | "terminated";
export type ContractTemporalState = "upcoming" | "active" | "ended" | "terminated" | "cancelled";
export type ContractListFilter = "all" | "current" | "upcoming" | "historical" | "cancelled";

export interface PartySummary {
  personId: string;
  firstName: string;
  lastName: string;
  role: "tenant";
  isPrimaryContact: boolean;
  personStatus: PersonStatus;
}

export interface ContractSummary {
  id: string;
  propertyId: string;
  propertyName: string;
  unitId: string;
  unitName: string;
  contractNumber: string | null;
  status: ContractStatus;
  temporalState: ContractTemporalState;
  startsOn: string;
  endsOn: string | null;
  terminatedOn: string | null;
  monthlyRentAmountMinor: number;
  currencyCode: string;
  paymentDueDay: number;
  requiredDepositAmountMinor: number;
  note: string | null;
  pendingEndsOnChange: PendingEndsOnChange | null;
  pendingPaymentDueDayChange: PendingPaymentDueDayChange | null;
  pendingMonthlyRentAmountChange: PendingMonthlyRentAmountChange | null;
  parties: PartySummary[];
  createdAt: string;
  updatedAt: string;
}

export interface ContractInput {
  unitId: string;
  contractNumber: string | null;
  startsOn: string;
  endsOn: string | null;
  monthlyRentAmountMinor: number;
  currencyCode: string;
  paymentDueDay: number;
  requiredDepositAmountMinor: number;
  note: string | null;
}

export type PartyInput =
  | { type: "existing"; personId: string; isPrimaryContact: boolean }
  | { type: "new"; person: PersonInput; isPrimaryContact: boolean };

export interface CreateContractRequest extends ContractInput {
  parties: PartyInput[];
}

export const contractKeys = {
  all: ["rentalContracts"] as const,
  lists: () => [...contractKeys.all, "list"] as const,
  list: (filter: ContractListFilter) => [...contractKeys.lists(), filter] as const,
  detail: (contractId: string) => [...contractKeys.all, "detail", contractId] as const,
  forUnit: (unitId: string) => [...contractKeys.all, "unit", unitId] as const,
};

export function fetchContracts(
  fetcher: AuthenticatedFetch,
  filter: ContractListFilter,
  signal?: AbortSignal,
): Promise<{ contracts: ContractSummary[] }> {
  return requestJson(fetcher, `/rental-contracts?filter=${filter}`, { signal });
}

export function fetchContractsForUnit(
  fetcher: AuthenticatedFetch,
  unitId: string,
  signal?: AbortSignal,
): Promise<{ contracts: ContractSummary[] }> {
  return requestJson(fetcher, `/units/${unitId}/rental-contracts`, { signal });
}

export function fetchContractDetail(
  fetcher: AuthenticatedFetch,
  contractId: string,
  signal?: AbortSignal,
): Promise<ContractSummary> {
  return requestJson(fetcher, `/rental-contracts/${contractId}`, { signal });
}

export function createContract(
  fetcher: AuthenticatedFetch,
  request: CreateContractRequest,
): Promise<ContractSummary> {
  return requestJson(fetcher, "/rental-contracts", {
    method: "POST",
    body: JSON.stringify(request),
  });
}

export function cancelContract(
  fetcher: AuthenticatedFetch,
  contractId: string,
): Promise<ContractSummary> {
  return requestJson(fetcher, `/rental-contracts/${contractId}/cancel`, { method: "POST" });
}

export function terminateContract(
  fetcher: AuthenticatedFetch,
  contractId: string,
  terminatedOn: string,
): Promise<ContractSummary> {
  return requestJson(fetcher, `/rental-contracts/${contractId}/terminate`, {
    method: "POST",
    body: JSON.stringify({ terminatedOn }),
  });
}

/** `endsOn: null` proposes making the contract indefinite — the same
 * convention `ContractInput.endsOn` already uses. */
export interface ProposeEndsOnChangeInput {
  endsOn: string | null;
}

export function proposeEndsOnChange(
  fetcher: AuthenticatedFetch,
  contractId: string,
  input: ProposeEndsOnChangeInput,
): Promise<ContractSummary> {
  return requestJson(fetcher, `/rental-contracts/${contractId}/pending-ends-on-change`, {
    method: "POST",
    body: JSON.stringify(input),
  });
}

export function cancelPendingEndsOnChange(
  fetcher: AuthenticatedFetch,
  contractId: string,
): Promise<ContractSummary> {
  return requestJson(fetcher, `/rental-contracts/${contractId}/pending-ends-on-change`, {
    method: "DELETE",
  });
}

export interface ProposePaymentDueDayChangeInput {
  paymentDueDay: number;
}

export function proposePaymentDueDayChange(
  fetcher: AuthenticatedFetch,
  contractId: string,
  input: ProposePaymentDueDayChangeInput,
): Promise<ContractSummary> {
  return requestJson(fetcher, `/rental-contracts/${contractId}/pending-payment-due-day-change`, {
    method: "POST",
    body: JSON.stringify(input),
  });
}

export function cancelPendingPaymentDueDayChange(
  fetcher: AuthenticatedFetch,
  contractId: string,
): Promise<ContractSummary> {
  return requestJson(fetcher, `/rental-contracts/${contractId}/pending-payment-due-day-change`, {
    method: "DELETE",
  });
}

export interface ProposeMonthlyRentAmountChangeInput {
  monthlyRentAmountMinor: number;
}

export function proposeMonthlyRentAmountChange(
  fetcher: AuthenticatedFetch,
  contractId: string,
  input: ProposeMonthlyRentAmountChangeInput,
): Promise<ContractSummary> {
  return requestJson(
    fetcher,
    `/rental-contracts/${contractId}/pending-monthly-rent-amount-change`,
    {
      method: "POST",
      body: JSON.stringify(input),
    },
  );
}

export function cancelPendingMonthlyRentAmountChange(
  fetcher: AuthenticatedFetch,
  contractId: string,
): Promise<ContractSummary> {
  return requestJson(
    fetcher,
    `/rental-contracts/${contractId}/pending-monthly-rent-amount-change`,
    { method: "DELETE" },
  );
}
