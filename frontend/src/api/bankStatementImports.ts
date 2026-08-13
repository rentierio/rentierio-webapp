import type { AuthenticatedFetch } from "@/api/http";
import { requestJson } from "@/api/http";

export type BankStatementFormat = "abo" | "fio_csv";

export interface BankStatementImport {
  id: string;
  format: BankStatementFormat;
  fileName: string;
  parsedLineCount: number;
  stagedCount: number;
  duplicateCount: number;
  skippedCount: number;
  createdAt: string;
}

export interface BankStatementImportListResponse {
  imports: BankStatementImport[];
}

export interface StagedPaymentCandidate {
  id: string;
  importId: string;
  amountMinor: number;
  currencyCode: string;
  receivedOn: string;
  counterpartyAccount: string | null;
  counterpartyBankCode: string | null;
  variableSymbol: string | null;
  constantSymbol: string | null;
  specificSymbol: string | null;
  description: string | null;
  sourceIdentifier: string;
  createdAt: string;
}

export interface StagedPaymentCandidateListResponse {
  candidates: StagedPaymentCandidate[];
}

/** `content` is already UTF-8 text — the caller decodes an ABO file's
 * Windows-1250 bytes (or a Fio CSV file's UTF-8 bytes) with a
 * `TextDecoder` before calling this, matching what
 * `domain::bank_statement_import::parse_abo`'s doc comment expects. */
export interface CreateBankStatementImportInput {
  format: BankStatementFormat;
  fileName: string;
  content: string;
}

export const bankStatementImportKeys = {
  list: ["bankStatementImports"] as const,
  candidates: (importId: string) => ["bankStatementImports", importId, "candidates"] as const,
};

export function fetchBankStatementImports(fetcher: AuthenticatedFetch, signal?: AbortSignal) {
  return requestJson<BankStatementImportListResponse>(fetcher, "/bank-statement-imports", {
    signal,
  });
}

export function createBankStatementImport(
  fetcher: AuthenticatedFetch,
  input: CreateBankStatementImportInput,
) {
  return requestJson<BankStatementImport>(fetcher, "/bank-statement-imports", {
    method: "POST",
    body: JSON.stringify(input),
  });
}

export function fetchStagedPaymentCandidates(
  fetcher: AuthenticatedFetch,
  importId: string,
  signal?: AbortSignal,
) {
  return requestJson<StagedPaymentCandidateListResponse>(
    fetcher,
    `/bank-statement-imports/${importId}/candidates`,
    { signal },
  );
}
