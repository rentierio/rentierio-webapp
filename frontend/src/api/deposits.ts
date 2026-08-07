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
