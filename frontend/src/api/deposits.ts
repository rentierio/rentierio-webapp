import type { AuthenticatedFetch } from "@/api/http";
import { requestJson } from "@/api/http";

export type DepositTransactionKind =
  | "receipt" | "increase" | "partial_return" | "final_return"
  | "deduction" | "reversal" | "correction";

export interface DepositTransaction {
  id: string;
  contractId: string;
  kind: DepositTransactionKind;
  amountMinor: number;
  balanceEffectMinor: number;
  currencyCode: string;
  occurredOn: string;
  reason: string | null;
  reversesTransactionId: string | null;
  closingId: string | null;
  createdAt: string;
}

export interface DepositLedger {
  requiredAmountMinor: number;
  heldAmountMinor: number;
  currencyCode: string;
  transactions: DepositTransaction[];
}

export interface DepositTransactionInput {
  kind: DepositTransactionKind;
  amountMinor: number | null;
  occurredOn: string;
  reason: string | null;
  reversesTransactionId: string | null;
}

export interface DepositClosingDeductionInput {
  amountMinor: number;
  reason: string;
}

export interface DepositClosingInput {
  occurredOn: string;
  deductions: DepositClosingDeductionInput[];
}

export interface DepositClosing {
  id: string;
  contractId: string;
  occurredOn: string;
  heldAmountBeforeMinor: number;
  deductedAmountMinor: number;
  returnedAmountMinor: number;
  transactions: DepositTransaction[];
  createdAt: string;
}

export const depositKeys = {
  ledger: (contractId: string) => ["depositLedger", contractId] as const,
};

export function fetchDepositLedger(fetcher: AuthenticatedFetch, contractId: string, signal?: AbortSignal) {
  return requestJson<DepositLedger>(fetcher, `/rental-contracts/${contractId}/deposit-transactions`, { signal });
}

export function createDepositTransaction(fetcher: AuthenticatedFetch, contractId: string, input: DepositTransactionInput) {
  return requestJson<DepositTransaction>(fetcher, `/rental-contracts/${contractId}/deposit-transactions`, {
    method: "POST", body: JSON.stringify(input),
  });
}

export function closeDeposit(fetcher: AuthenticatedFetch, contractId: string, input: DepositClosingInput) {
  return requestJson<DepositClosing>(fetcher, `/rental-contracts/${contractId}/deposit-close`, {
    method: "POST", body: JSON.stringify(input),
  });
}
