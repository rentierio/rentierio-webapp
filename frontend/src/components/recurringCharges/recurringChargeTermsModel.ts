import type {
  CreateRecurringChargeInput,
  RecurringChargeSummary,
  SupersedeRecurringChargeInput,
} from "@/api/recurringCharges";
import { DEFAULT_CHARGE_CATEGORY } from "@/components/recurringCharges/chargeCategoryOptions";
import { formatMinorAsMoney, parseMoneyToMinor } from "@/lib/money";

/** The terms shared by the create and supersede forms — everything except
 * a charge definition's fixed identity (category/customLabel). Mirrors
 * `chargeTermsShape` in recurringChargeTermsSchema.ts. */
export interface ChargeTermsDraft {
  amount: string;
  noEndDate: boolean;
  validFrom: string;
  validTo: string;
  dueDay: string;
  participatesInSettlement: boolean;
}

export interface NewChargeDraft extends ChargeTermsDraft {
  category: string;
  customLabel: string;
}

export function toChargeTermsDraft(charge: RecurringChargeSummary): ChargeTermsDraft {
  return {
    amount: formatMinorAsMoney(charge.amountMinor),
    noEndDate: charge.validTo === null,
    validFrom: charge.validFrom,
    validTo: charge.validTo ?? "",
    dueDay: String(charge.dueDay),
    participatesInSettlement: charge.participatesInSettlement,
  };
}

export function toSupersedeInput(
  currencyCode: string,
  draft: ChargeTermsDraft,
): SupersedeRecurringChargeInput {
  return {
    amountMinor: parseMoneyToMinor(draft.amount) ?? 0,
    currencyCode,
    validFrom: draft.validFrom,
    validTo: draft.noEndDate ? null : draft.validTo,
    dueDay: Number.parseInt(draft.dueDay, 10) || 0,
    participatesInSettlement: draft.participatesInSettlement,
  };
}

export function toCreateChargeInput(
  currencyCode: string,
  draft: NewChargeDraft,
): CreateRecurringChargeInput {
  return {
    category: draft.category,
    customLabel: draft.category === "custom" ? draft.customLabel.trim() : null,
    ...toSupersedeInput(currencyCode, draft),
  };
}

export function defaultNewChargeDraft(defaultDueDay: number, validFrom: string): NewChargeDraft {
  return {
    category: DEFAULT_CHARGE_CATEGORY,
    customLabel: "",
    amount: "",
    noEndDate: true,
    validFrom,
    validTo: "",
    dueDay: String(defaultDueDay),
    participatesInSettlement: false,
  };
}
