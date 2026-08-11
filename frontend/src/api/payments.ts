import type { AuthenticatedFetch } from "@/api/http";
import { requestJson } from "@/api/http";

export type PaymentMethod = "bank_transfer" | "cash" | "card" | "other";
export type PaymentKind = "receipt" | "reversal";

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
  coversPeriodStart: string | null;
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

export const paymentKeys = {
  list: (contractId: string) => ["payments", contractId] as const,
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
