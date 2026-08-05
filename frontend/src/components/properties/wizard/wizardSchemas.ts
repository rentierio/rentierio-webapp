import { z } from "zod";

import { MAX_WIZARD_UNIT_COUNT } from "@/components/properties/wizard/wizardModel";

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
export type BasicInfoFormValues = z.infer<typeof basicInfoSchema>;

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
export type AddressFormValues = z.infer<typeof addressSchema>;

export const unitCountSchema = z.object({
  mode: z.enum(["count", "later"]),
  count: z
    .number()
    .int("Zadejte celé číslo.")
    .min(0, "Počet jednotek nemůže být záporný.")
    .max(MAX_WIZARD_UNIT_COUNT, `Zadejte nejvýše ${MAX_WIZARD_UNIT_COUNT} jednotek.`),
});
export type UnitCountFormValues = z.infer<typeof unitCountSchema>;

const optionalNumberString = (message: string) =>
  z
    .string()
    .refine((value) => value.trim() === "" || /^-?\d+([.,]\d+)?$/.test(value.trim()), message);

export const unitDraftSchema = z.object({
  name: z.string().trim().min(1, "Zadejte název jednotky.").max(150, "Název může mít nejvýše 150 znaků."),
  unitNumber: z.string().max(20, "Označení může mít nejvýše 20 znaků."),
  unitType: z.enum(["apartment", "house", "room", "garage", "commercial", "other"]),
  floorNumber: optionalNumberString("Zadejte celé číslo."),
  floorLabel: z.string().max(100, "Popis patra může mít nejvýše 100 znaků."),
  disposition: z.string().max(50, "Dispozice může mít nejvýše 50 znaků."),
  areaM2: optionalNumberString("Zadejte kladné číslo."),
  note: z.string().max(2000, "Poznámka může mít nejvýše 2000 znaků."),
});

export const unitsStepSchema = z.object({
  units: z.array(unitDraftSchema),
});
export type UnitsStepFormValues = z.infer<typeof unitsStepSchema>;
