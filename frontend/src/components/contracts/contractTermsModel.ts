import type { ContractInput, ContractSummary } from "@/api/rentalContracts";
import { formatMinorAsMoney, parseMoneyToMinor } from "@/lib/money";

/** A confirmed contract's editable terms — everything `PATCH
 * /rental-contracts/:id` accepts. Unit and parties are not editable here
 * (see `ContractInput`'s doc comment in the API crate) — `unitId` and
 * `currencyCode` are carried through unchanged rather than shown as form
 * fields. */
export interface ContractTermsDraft {
  contractNumber: string;
  startsOn: string;
  isIndefinite: boolean;
  endsOn: string;
  monthlyRentAmount: string;
  requiredDepositAmount: string;
  paymentDueDay: string;
  note: string;
}

export function toContractTermsDraft(contract: ContractSummary): ContractTermsDraft {
  return {
    contractNumber: contract.contractNumber ?? "",
    startsOn: contract.startsOn,
    isIndefinite: contract.endsOn === null,
    endsOn: contract.endsOn ?? "",
    monthlyRentAmount: formatMinorAsMoney(contract.monthlyRentAmountMinor),
    requiredDepositAmount: formatMinorAsMoney(contract.requiredDepositAmountMinor),
    paymentDueDay: String(contract.paymentDueDay),
    note: contract.note ?? "",
  };
}

function blankToNull(value: string): string | null {
  const trimmed = value.trim();
  return trimmed === "" ? null : trimmed;
}

export function toContractInput(
  unitId: string,
  currencyCode: string,
  draft: ContractTermsDraft,
): ContractInput {
  return {
    unitId,
    contractNumber: blankToNull(draft.contractNumber),
    startsOn: draft.startsOn,
    endsOn: draft.isIndefinite ? null : draft.endsOn,
    monthlyRentAmountMinor: parseMoneyToMinor(draft.monthlyRentAmount) ?? 0,
    currencyCode,
    paymentDueDay: Number.parseInt(draft.paymentDueDay, 10) || 0,
    requiredDepositAmountMinor: parseMoneyToMinor(draft.requiredDepositAmount) ?? 0,
    note: blankToNull(draft.note),
  };
}
