import type { ContractInput, ContractSummary } from "@/api/rentalContracts";
import { formatMinorAsMoney, parseMoneyToMinor } from "@/lib/money";

/** A confirmed contract's editable *metadata* — `contractNumber`,
 * `startsOn`, `requiredDepositAmount`, and `note`. Everything else
 * `PATCH /rental-contracts/:id` still requires on the wire
 * (`monthlyRentAmountMinor`/`endsOn`/`paymentDueDay`/`unitId`/
 * `currencyCode`) is locked once a contract is signed — see CLAUDE.md's
 * "People and rental contracts" section — so this form no longer exposes
 * them; `toContractInput` threads them through unchanged from the loaded
 * contract instead. Rent changes go through the contract's own `rent`
 * recurring charge; `endsOn`/`paymentDueDay` changes go through the
 * pending-change proposal flow (`ContractTermsCard`). */
export interface ContractTermsDraft {
  contractNumber: string;
  startsOn: string;
  requiredDepositAmount: string;
  note: string;
}

export function toContractTermsDraft(contract: ContractSummary): ContractTermsDraft {
  return {
    contractNumber: contract.contractNumber ?? "",
    startsOn: contract.startsOn,
    requiredDepositAmount: formatMinorAsMoney(contract.requiredDepositAmountMinor),
    note: contract.note ?? "",
  };
}

function blankToNull(value: string): string | null {
  const trimmed = value.trim();
  return trimmed === "" ? null : trimmed;
}

export function toContractInput(contract: ContractSummary, draft: ContractTermsDraft): ContractInput {
  return {
    unitId: contract.unitId,
    contractNumber: blankToNull(draft.contractNumber),
    startsOn: draft.startsOn,
    // Locked once signed — always resent unchanged, never sourced from the
    // form. See this file's doc comment.
    endsOn: contract.endsOn,
    monthlyRentAmountMinor: contract.monthlyRentAmountMinor,
    currencyCode: contract.currencyCode,
    paymentDueDay: contract.paymentDueDay,
    requiredDepositAmountMinor: parseMoneyToMinor(draft.requiredDepositAmount) ?? 0,
    note: blankToNull(draft.note),
  };
}
