import type { AuthenticatedFetch } from "@/api/http";
import { requestJson } from "@/api/http";
import type { Payment } from "@/api/payments";

export type ScheduleStatus = "paid" | "overdue" | "upcoming";

export interface PaymentScheduleEntry {
  contractId: string;
  propertyName: string;
  unitName: string;
  tenantName: string;
  periodStart: string;
  dueOn: string;
  expectedAmountMinor: number;
  paidAmountMinor: number;
  currencyCode: string;
  status: ScheduleStatus;
}

export interface PaymentScheduleListResponse {
  entries: PaymentScheduleEntry[];
}

export interface ConfirmScheduledPaymentInput {
  receivedOn: string;
}

export const paymentScheduleKeys = {
  list: ["paymentSchedule"] as const,
};

export function fetchPaymentSchedule(fetcher: AuthenticatedFetch, signal?: AbortSignal) {
  return requestJson<PaymentScheduleListResponse>(fetcher, "/payment-schedule", { signal });
}

export function confirmScheduledPayment(
  fetcher: AuthenticatedFetch,
  contractId: string,
  periodStart: string,
  input: ConfirmScheduledPaymentInput,
) {
  return requestJson<Payment>(
    fetcher,
    `/rental-contracts/${contractId}/payment-schedule/${periodStart}/confirm`,
    { method: "POST", body: JSON.stringify(input) },
  );
}
