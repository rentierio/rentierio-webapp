import { z } from "zod";

import { personDraftSchema } from "@/components/people/personSchemas";
import { parseMoneyToMinor } from "@/lib/money";

// Frontend validation improves usability (immediate feedback, no round
// trip) but never replaces the backend's authoritative validation in
// crates/domain/src/rental_contract.rs — lengths/ranges here are a
// best-effort mirror, not the source of truth.

const CONTRACT_NUMBER_MAX_LEN = 50;
const NOTE_MAX_LEN = 2000;
const MIN_PAYMENT_DUE_DAY = 1;
const MAX_PAYMENT_DUE_DAY = 31;
const MAX_AMOUNT_MINOR = 10_000_000_000;

export const periodStepSchema = z
  .object({
    contractNumber: z
      .string()
      .max(CONTRACT_NUMBER_MAX_LEN, `Číslo smlouvy může mít nejvýše ${CONTRACT_NUMBER_MAX_LEN} znaků.`),
    startsOn: z.string().min(1, "Zadejte datum zahájení nájmu."),
    isIndefinite: z.boolean(),
    endsOn: z.string(),
  })
  .superRefine((values, ctx) => {
    if (values.isIndefinite) {
      return;
    }
    if (values.endsOn.trim() === "") {
      ctx.addIssue({ code: "custom", path: ["endsOn"], message: "Zadejte datum ukončení nájmu." });
      return;
    }
    if (values.startsOn.trim() !== "" && values.endsOn < values.startsOn) {
      ctx.addIssue({
        code: "custom",
        path: ["endsOn"],
        message: "Datum ukončení nesmí předcházet datu zahájení.",
      });
    }
  });

const positiveMoneyString = (message: string) =>
  z.string().refine((value) => {
    const minor = parseMoneyToMinor(value);
    return minor !== null && minor > 0 && minor <= MAX_AMOUNT_MINOR;
  }, message);

const nonNegativeMoneyString = (message: string) =>
  z.string().refine((value) => {
    const minor = parseMoneyToMinor(value);
    return minor !== null && minor >= 0 && minor <= MAX_AMOUNT_MINOR;
  }, message);

export const financialStepSchema = z.object({
  monthlyRentAmount: positiveMoneyString("Zadejte kladnou částku měsíčního nájemného."),
  requiredDepositAmount: nonNegativeMoneyString("Zadejte nezápornou částku kauce."),
  paymentDueDay: z
    .string()
    .refine((value) => {
      const parsed = Number.parseInt(value, 10);
      return (
        /^\d+$/.test(value.trim()) &&
        parsed >= MIN_PAYMENT_DUE_DAY &&
        parsed <= MAX_PAYMENT_DUE_DAY
      );
    }, `Den splatnosti musí být mezi ${MIN_PAYMENT_DUE_DAY} a ${MAX_PAYMENT_DUE_DAY}.`),
  note: z.string().max(NOTE_MAX_LEN, `Poznámka může mít nejvýše ${NOTE_MAX_LEN} znaků.`),
});

// A flat shape (not a discriminated union) matching `TenantFormRow` — see
// that type's doc comment in `contractWizardModel.ts` for why the wizard's
// tenant step form itself never uses a `z.discriminatedUnion` here. `person`
// is intentionally NOT `personDraftSchema` at this level — that would run
// full person validation (requiring a first/last name) even on an
// "existing" row, whose `person` field is just an unused placeholder.
// `personDraftSchema` is instead applied conditionally, only for `"new"`
// rows, inside the `superRefine` below.
const tenantFormRowSchema = z.object({
  type: z.enum(["existing", "new"]),
  personId: z.string(),
  person: z.any(),
  isPrimaryContact: z.boolean(),
});

export const tenantsStepSchema = z
  .object({
    tenants: z.array(tenantFormRowSchema).min(1, "Přidejte alespoň jednoho nájemníka."),
  })
  .superRefine((values, ctx) => {
    const primaryCount = values.tenants.filter((t) => t.isPrimaryContact).length;
    if (values.tenants.length > 0 && primaryCount === 0) {
      ctx.addIssue({
        code: "custom",
        path: ["tenants"],
        message: "Označte hlavní kontaktní osobu.",
      });
    } else if (primaryCount > 1) {
      ctx.addIssue({
        code: "custom",
        path: ["tenants"],
        message: "Hlavní kontaktní osobu lze označit jen u jedné osoby.",
      });
    }

    const seenPersonIds = new Set<string>();
    values.tenants.forEach((tenant, index) => {
      if (tenant.type === "existing") {
        if (tenant.personId.trim() === "") {
          ctx.addIssue({
            code: "custom",
            path: ["tenants", index, "personId"],
            message: "Vyberte osobu.",
          });
        } else if (seenPersonIds.has(tenant.personId)) {
          ctx.addIssue({
            code: "custom",
            path: ["tenants", index, "personId"],
            message: "Tato osoba je již mezi nájemníky vybrána.",
          });
        }
        seenPersonIds.add(tenant.personId);
        return;
      }

      const personResult = personDraftSchema.safeParse(tenant.person);
      if (!personResult.success) {
        for (const issue of personResult.error.issues) {
          ctx.addIssue({ ...issue, path: ["tenants", index, "person", ...issue.path] });
        }
      }
    });
  });
