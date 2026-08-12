import type { AuthenticatedFetch } from "@/api/http";
import { requestJson } from "@/api/http";

export type PaymentMethod = "bank_transfer" | "cash" | "card" | "other";
export type PaymentKind = "receipt" | "reversal";

export interface PaymentAllocation {
  periodStart: string;
  amountMinor: number;
}

export interface Payment {
  id: string;
  contractId: string;
  kind: PaymentKind;
  amountMinor: number;
  currencyCode: string;
  receivedOn: string;
  method: PaymentMethod | null;
  reference: string | null;
  source: string;
  note: string | null;
  reversesPaymentId: string | null;
  /** Which calendar-month period(s) this payment's amount covers (Phase 3, PR 3.3) — empty if not yet allocated to anything. */
  allocations: PaymentAllocation[];
  createdAt: string;
}

export interface PaymentListResponse {
  payments: Payment[];
}

export interface CreatePaymentInput {
  amountMinor: number;
  currencyCode: string;
  receivedOn: string;
  method: PaymentMethod;
  reference: string | null;
  note: string | null;
}

export interface ReversePaymentInput {
  reason: string;
}

/** One period's before/after amount in a reallocation's own snapshot —
 * the same shape as `PaymentAllocation`, minus its own `id`, since these
 * entries are read-only history, never something a caller looks up by id. */
export interface ReallocationEntry {
  periodStart: string;
  amountMinor: number;
}

export interface PaymentReallocation {
  id: string;
  reason: string;
  before: ReallocationEntry[];
  after: ReallocationEntry[];
  createdAt: string;
}

export interface PaymentReallocationListResponse {
  reallocations: PaymentReallocation[];
}

export interface ReallocatePaymentInput {
  reason: string;
  allocations: ReallocationEntry[];
}

export const paymentKeys = {
  list: (contractId: string) => ["payments", contractId] as const,
  reallocations: (contractId: string, paymentId: string) =>
    ["payments", contractId, paymentId, "reallocations"] as const,
};

export function fetchPayments(fetcher: AuthenticatedFetch, contractId: string, signal?: AbortSignal) {
  return requestJson<PaymentListResponse>(fetcher, `/rental-contracts/${contractId}/payments`, { signal });
}

export function createPayment(fetcher: AuthenticatedFetch, contractId: string, input: CreatePaymentInput) {
  return requestJson<Payment>(fetcher, `/rental-contracts/${contractId}/payments`, {
    method: "POST",
    body: JSON.stringify(input),
  });
}

export function reversePayment(
  fetcher: AuthenticatedFetch,
  contractId: string,
  paymentId: string,
  input: ReversePaymentInput,
) {
  return requestJson<Payment>(fetcher, `/rental-contracts/${contractId}/payments/${paymentId}/reverse`, {
    method: "POST",
    body: JSON.stringify(input),
  });
}

export function reallocatePayment(
  fetcher: AuthenticatedFetch,
  contractId: string,
  paymentId: string,
  input: ReallocatePaymentInput,
) {
  return requestJson<Payment>(fetcher, `/rental-contracts/${contractId}/payments/${paymentId}/reallocate`, {
    method: "POST",
    body: JSON.stringify(input),
  });
}

export function fetchPaymentReallocations(
  fetcher: AuthenticatedFetch,
  contractId: string,
  paymentId: string,
  signal?: AbortSignal,
) {
  return requestJson<PaymentReallocationListResponse>(
    fetcher,
    `/rental-contracts/${contractId}/payments/${paymentId}/reallocations`,
    { signal },
  );
}
