import { z } from "zod";

import { parseMoneyToMinor } from "@/lib/money";

// Frontend validation improves usability but never replaces the backend's
// authoritative validation in crates/domain/src/rental_contract.rs — see
// `wizard/contractWizardSchemas.ts`'s identical constants and comment,
// which this intentionally duplicates rather than shares (the wizard's
// per-step schemas and this single combined edit-form schema are shaped
// too differently to compose cleanly through zod's effects wrapping).

const CONTRACT_NUMBER_MAX_LEN = 50;
const NOTE_MAX_LEN = 2000;
const MAX_AMOUNT_MINOR = 10_000_000_000;

export const contractTermsSchema = z.object({
  contractNumber: z
    .string()
    .max(CONTRACT_NUMBER_MAX_LEN, `Číslo smlouvy může mít nejvýše ${CONTRACT_NUMBER_MAX_LEN} znaků.`),
  startsOn: z.string().min(1, "Zadejte datum zahájení nájmu."),
  requiredDepositAmount: z.string().refine((value) => {
    const minor = parseMoneyToMinor(value);
    return minor !== null && minor >= 0 && minor <= MAX_AMOUNT_MINOR;
  }, "Zadejte nezápornou částku kauce."),
  note: z.string().max(NOTE_MAX_LEN, `Poznámka může mít nejvýše ${NOTE_MAX_LEN} znaků.`),
});
