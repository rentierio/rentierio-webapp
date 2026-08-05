import { z } from "zod";

// Frontend validation improves usability (immediate feedback, no round
// trip) but never replaces the backend's authoritative validation in
// crates/domain/src/property.rs and unit.rs — lengths/ranges here are a
// best-effort mirror, not the source of truth.

export const basicInfoSchema = z.object({
  name: z
    .string()
    .trim()
    .min(1, "Zadejte název nemovitosti.")
    .max(200, "Název může mít nejvýše 200 znaků."),
  note: z.string().max(2000, "Poznámka může mít nejvýše 2000 znaků."),
});

export const addressSchema = z.object({
  street: z.string().trim().min(1, "Zadejte ulici.").max(200, "Ulice může mít nejvýše 200 znaků."),
  houseNumber: z
    .string()
    .trim()
    .min(1, "Zadejte číslo popisné.")
    .max(20, "Číslo popisné může mít nejvýše 20 znaků."),
  addressLine2: z.string().max(200, "Doplňující adresa může mít nejvýše 200 znaků."),
  city: z.string().trim().min(1, "Zadejte město.").max(100, "Město může mít nejvýše 100 znaků."),
  postalCode: z.string().trim().min(1, "Zadejte PSČ.").max(20, "PSČ může mít nejvýše 20 znaků."),
  countryCode: z
    .string()
    .trim()
    .length(2, "Kód země musí mít přesně dvě písmena.")
    .regex(/^[A-Za-z]{2}$/, "Kód země musí obsahovat pouze písmena."),
});

// Mirrors crates/domain/src/unit.rs's FLOOR_NUMBER_MIN/MAX and
// AREA_M2_MIN/MAX — kept in sync manually since this schema is UX-only,
// never authoritative (see the file-level comment above). Values outside
// these bounds already come back from the API as a field-level
// `validation_failed` error; catching them here just avoids a pointless
// round trip.
const FLOOR_NUMBER_MIN = -20;
const FLOOR_NUMBER_MAX = 300;
const AREA_M2_MAX = 100_000;

// Integer only — a decimal like "2,5" must be rejected here rather than
// silently truncated by parseInt() later (see wizardModel.ts's
// toUnitInput), which would otherwise save a different floor than typed.
const optionalIntegerString = (message: string) =>
  z
    .string()
    .refine((value) => value.trim() === "" || /^-?\d+$/.test(value.trim()), message)
    .refine((value) => {
      const trimmed = value.trim();
      if (trimmed === "" || !/^-?\d+$/.test(trimmed)) {
        return true; // already reported by the format refinement above
      }
      const parsed = Number(trimmed);
      return parsed >= FLOOR_NUMBER_MIN && parsed <= FLOOR_NUMBER_MAX;
    }, `Zadejte číslo patra od ${FLOOR_NUMBER_MIN} do ${FLOOR_NUMBER_MAX}.`);

// Positive decimal only — no leading minus sign, unlike floor number.
const optionalPositiveDecimalString = (message: string) =>
  z
    .string()
    .refine((value) => value.trim() === "" || /^\d+([.,]\d+)?$/.test(value.trim()), message)
    .refine((value) => {
      const trimmed = value.trim();
      if (trimmed === "" || !/^\d+([.,]\d+)?$/.test(trimmed)) {
        return true; // already reported by the format refinement above
      }
      const parsed = Number(trimmed.replace(",", "."));
      return parsed > 0 && parsed <= AREA_M2_MAX;
    }, `Zadejte kladné číslo nejvýše ${AREA_M2_MAX} m².`);

export const unitDraftSchema = z.object({
  name: z.string().trim().min(1, "Zadejte název jednotky.").max(150, "Název může mít nejvýše 150 znaků."),
  unitNumber: z.string().max(20, "Označení může mít nejvýše 20 znaků."),
  unitType: z.enum(["apartment", "house", "room", "garage", "commercial", "other"]),
  floorNumber: optionalIntegerString("Zadejte celé číslo."),
  floorLabel: z.string().max(100, "Popis patra může mít nejvýše 100 znaků."),
  disposition: z.string().max(50, "Dispozice může mít nejvýše 50 znaků."),
  areaM2: optionalPositiveDecimalString("Zadejte kladné číslo."),
  note: z.string().max(2000, "Poznámka může mít nejvýše 2000 znaků."),
});

export const unitsStepSchema = z.object({
  units: z.array(unitDraftSchema),
});
