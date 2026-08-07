import { z } from "zod";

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

function refineDates(
  values: { noEndDate: boolean; validFrom: string; validTo: string },
  ctx: z.RefinementCtx,
): void {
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
  }
}

export const chargeTermsSchema = z.object(chargeTermsShape).superRefine(refineDates);

export const newRecurringChargeSchema = z
  .object({
    category: z.string().min(1, "Zvolte kategorii poplatku."),
    customLabel: z
      .string()
      .max(CUSTOM_LABEL_MAX_LEN, `Název může mít nejvýše ${CUSTOM_LABEL_MAX_LEN} znaků.`),
    ...chargeTermsShape,
  })
  .superRefine((values, ctx) => {
    refineDates(values, ctx);
    if (values.category === "custom" && values.customLabel.trim() === "") {
      ctx.addIssue({
        code: "custom",
        path: ["customLabel"],
        message: "Zadejte název vlastního poplatku.",
      });
    }
  });
