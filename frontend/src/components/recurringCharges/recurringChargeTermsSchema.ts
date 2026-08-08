import { z } from "zod";

import { isPeriodStart } from "@/lib/billingPeriods";
import { addDaysToIsoDate } from "@/lib/date";
import { parseMoneyToMinor } from "@/lib/money";

// Frontend validation improves usability but never replaces the backend's
// authoritative validation in crates/domain/src/recurring_charge.rs — see
// contractTermsSchema.ts's identical constants and comment, which this
// intentionally duplicates rather than shares.

const MAX_AMOUNT_MINOR = 10_000_000_000;
const MIN_DUE_DAY = 1;
const MAX_DUE_DAY = 31;
const CUSTOM_LABEL_MAX_LEN = 100;

/** Fields shared by a charge's first version and every version that
 * supersedes it — mirrors `domain::recurring_charge::RawTerms`. `category`
 * and `customLabel` (a charge definition's fixed identity) are not part of
 * this shape; `newRecurringChargeSchema` below adds them for the create
 * form only. */
const chargeTermsShape = {
  amount: z.string().refine((value) => {
    const minor = parseMoneyToMinor(value);
    return minor !== null && minor > 0 && minor <= MAX_AMOUNT_MINOR;
  }, "Zadejte kladnou částku poplatku."),
  noEndDate: z.boolean(),
  validFrom: z.string().min(1, "Zadejte datum, od kterého poplatek platí."),
  validTo: z.string(),
  dueDay: z
    .string()
    .refine((value) => {
      const parsed = Number.parseInt(value, 10);
      return /^\d+$/.test(value.trim()) && parsed >= MIN_DUE_DAY && parsed <= MAX_DUE_DAY;
    }, `Den splatnosti musí být mezi ${MIN_DUE_DAY} a ${MAX_DUE_DAY}.`),
  participatesInSettlement: z.boolean(),
};

/** `validFrom`/`validTo` are now always picked from a `<select>` of
 * pre-computed billing-period boundaries (see `billingPeriods.ts`), so these
 * checks should never actually fire in practice — kept as UX-only
 * defense-in-depth, mirroring the authoritative check in
 * `domain::recurring_charge::validate_valid_from_is_period_start`/
 * `validate_valid_to_is_period_end`, with the same field/code pairing
 * `RecurringChargesSection.tsx`'s `FIELD_ERROR_MESSAGES` already uses for
 * the backend's own version of these errors. */
function refineDates(
  contractStartsOn: string,
  values: { noEndDate: boolean; validFrom: string; validTo: string },
  ctx: z.RefinementCtx,
): void {
  if (!isPeriodStart(contractStartsOn, values.validFrom)) {
    ctx.addIssue({
      code: "custom",
      path: ["validFrom"],
      message: "Změna může začít jen od začátku zúčtovacího období.",
    });
  }
  if (values.noEndDate) {
    return;
  }
  if (values.validTo.trim() === "") {
    ctx.addIssue({ code: "custom", path: ["validTo"], message: "Zadejte datum ukončení platnosti." });
    return;
  }
  if (values.validTo < values.validFrom) {
    ctx.addIssue({
      code: "custom",
      path: ["validTo"],
      message: "Datum ukončení nesmí předcházet datu začátku platnosti.",
    });
    return;
  }
  if (!isPeriodStart(contractStartsOn, addDaysToIsoDate(values.validTo, 1))) {
    ctx.addIssue({
      code: "custom",
      path: ["validTo"],
      message: "Datum ukončení musí být koncem zúčtovacího období.",
    });
  }
}

export function buildChargeTermsSchema(contractStartsOn: string) {
  return z.object(chargeTermsShape).superRefine((values, ctx) => refineDates(contractStartsOn, values, ctx));
}

export function buildNewRecurringChargeSchema(contractStartsOn: string) {
  return z
    .object({
      category: z.string().min(1, "Zvolte kategorii poplatku."),
      customLabel: z
        .string()
        .max(CUSTOM_LABEL_MAX_LEN, `Název může mít nejvýše ${CUSTOM_LABEL_MAX_LEN} znaků.`),
      ...chargeTermsShape,
    })
    .superRefine((values, ctx) => {
      refineDates(contractStartsOn, values, ctx);
      if (values.category === "custom" && values.customLabel.trim() === "") {
        ctx.addIssue({
          code: "custom",
          path: ["customLabel"],
          message: "Zadejte název vlastního poplatku.",
        });
      }
    });
}
