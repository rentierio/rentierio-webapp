import type { PropertyInput, UnitInput, UnitSummary, UnitType } from "@/api/properties";
import { DEFAULT_UNIT_TYPE } from "@/components/properties/unitOptions";

export interface BasicInfoValues {
  name: string;
  note: string;
}

export interface AddressValues {
  street: string;
  houseNumber: string;
  addressLine2: string;
  city: string;
  postalCode: string;
  countryCode: string;
}

export type UnitCountMode = "count" | "later";

export interface UnitCountValues {
  mode: UnitCountMode;
  count: number;
}

/** A unit being configured in the wizard. All fields are strings (even the
 * numeric ones) because they're bound directly to form inputs — converted
 * to the typed `UnitInput` shape only at submission time via
 * `toUnitInput`. */
export interface UnitDraft {
  name: string;
  unitNumber: string;
  unitType: UnitType;
  floorNumber: string;
  floorLabel: string;
  disposition: string;
  areaM2: string;
  note: string;
}

export const DEFAULT_BASIC_INFO: BasicInfoValues = { name: "", note: "" };

export const DEFAULT_ADDRESS: AddressValues = {
  street: "",
  houseNumber: "",
  addressLine2: "",
  city: "",
  // Defaults to Czechia for this Czech-language application — not a
  // database-level default, just a sensible starting point the user can
  // change.
  postalCode: "",
  countryCode: "CZ",
};

export const DEFAULT_UNIT_COUNT: UnitCountValues = { mode: "later", count: 0 };

export const MAX_WIZARD_UNIT_COUNT = 100;

export function createDefaultUnit(index: number): UnitDraft {
  return {
    name: `Byt ${index + 1}`,
    unitNumber: "",
    unitType: DEFAULT_UNIT_TYPE,
    floorNumber: "",
    floorLabel: "",
    disposition: "",
    areaM2: "",
    note: "",
  };
}

/**
 * The lowest-numbered "Byt N" not already used (trimmed, case-insensitive)
 * among `existingNames`. Plain `createDefaultUnit(fields.length)` assumes
 * positional index and name stay in lockstep, which breaks the moment a
 * unit is removed and a new one appended afterwards (e.g. "Byt 1"/"Byt
 * 2"/"Byt 3" minus "Byt 1", then "+ Přidat jednotku" would reproduce "Byt
 * 3") — a duplicate that would otherwise surface only as a confusing error
 * at final submit instead of never happening.
 */
export function nextDefaultUnitName(existingNames: string[]): string {
  const used = new Set(existingNames.map((name) => name.trim().toLowerCase()));
  let n = 1;
  while (used.has(`byt ${n}`)) {
    n += 1;
  }
  return `Byt ${n}`;
}

/** Whether a unit draft is still exactly what `createDefaultUnit` would
 * generate for this index — i.e. the user hasn't touched it. Used to
 * decide whether decreasing the unit count would silently discard
 * meaningful data (and therefore needs a confirmation first). */
export function isPristineUnit(unit: UnitDraft, index: number): boolean {
  const pristine = createDefaultUnit(index);
  return (
    unit.name === pristine.name &&
    unit.unitNumber === "" &&
    unit.unitType === pristine.unitType &&
    unit.floorNumber === "" &&
    unit.floorLabel === "" &&
    unit.disposition === "" &&
    unit.areaM2 === "" &&
    unit.note === ""
  );
}

function blankToNull(value: string): string | null {
  const trimmed = value.trim();
  return trimmed === "" ? null : trimmed;
}

function parseOptionalInteger(value: string): number | null {
  const trimmed = value.trim();
  if (trimmed === "") {
    return null;
  }
  const parsed = Number.parseInt(trimmed, 10);
  return Number.isFinite(parsed) ? parsed : null;
}

function parseOptionalDecimal(value: string): number | null {
  const trimmed = value.trim().replace(",", ".");
  if (trimmed === "") {
    return null;
  }
  const parsed = Number.parseFloat(trimmed);
  return Number.isFinite(parsed) ? parsed : null;
}

export function toPropertyInput(basicInfo: BasicInfoValues, address: AddressValues): PropertyInput {
  return {
    name: basicInfo.name.trim(),
    street: address.street.trim(),
    houseNumber: address.houseNumber.trim(),
    addressLine2: blankToNull(address.addressLine2),
    city: address.city.trim(),
    postalCode: address.postalCode.trim(),
    countryCode: address.countryCode.trim().toUpperCase(),
    note: blankToNull(basicInfo.note),
  };
}

/** The inverse of `toUnitInput`: turns a persisted unit back into editable
 * string-based form values, for the unit edit page. */
export function toUnitDraft(unit: UnitSummary): UnitDraft {
  return {
    name: unit.name,
    unitNumber: unit.unitNumber ?? "",
    unitType: unit.unitType,
    floorNumber: unit.floorNumber === null ? "" : String(unit.floorNumber),
    floorLabel: unit.floorLabel ?? "",
    disposition: unit.disposition ?? "",
    areaM2: unit.areaM2 === null ? "" : String(unit.areaM2),
    note: unit.note ?? "",
  };
}

export function toUnitInput(draft: UnitDraft): UnitInput {
  return {
    name: draft.name.trim(),
    unitNumber: blankToNull(draft.unitNumber),
    unitType: draft.unitType,
    floorNumber: parseOptionalInteger(draft.floorNumber),
    floorLabel: blankToNull(draft.floorLabel),
    disposition: blankToNull(draft.disposition),
    areaM2: parseOptionalDecimal(draft.areaM2),
    note: blankToNull(draft.note),
  };
}

/** Presentation-only preview of the formatted address, shown on the
 * review step before the property (and its real formattedAddress) exist
 * server-side. Mirrors, but does not need to byte-for-byte match, the
 * backend's `domain::property::format_address_parts`. */
export function formatAddressPreview(address: AddressValues): string {
  const parts = [`${address.street} ${address.houseNumber}`.trim()];
  if (address.addressLine2.trim()) {
    parts.push(address.addressLine2.trim());
  }
  parts.push(`${address.postalCode} ${address.city}`.trim());
  const countryCode = address.countryCode.trim().toUpperCase();
  if (countryCode && countryCode !== "CZ") {
    parts.push(countryCode);
  }
  return parts.filter(Boolean).join(", ");
}

/** Sorts a batch of unit drafts the same way the property detail page
 * displays saved units: by floor, then by name. Units without a floor
 * number sort last. */
export function sortUnitsForDisplay(units: UnitDraft[]): UnitDraft[] {
  return [...units].sort((a, b) => {
    const aFloor = a.floorNumber.trim() === "" ? Number.POSITIVE_INFINITY : Number.parseInt(a.floorNumber, 10);
    const bFloor = b.floorNumber.trim() === "" ? Number.POSITIVE_INFINITY : Number.parseInt(b.floorNumber, 10);
    if (aFloor !== bFloor) {
      return aFloor - bFloor;
    }
    return a.name.localeCompare(b.name, "cs");
  });
}

export const WIZARD_STEP_LABELS = [
  "Základní informace",
  "Adresa",
  "Počet jednotek",
  "Jednotky",
  "Kontrola a uložení",
] as const;

export type WizardStepIndex = 0 | 1 | 2 | 3 | 4;

/** Maps a backend validation field name (e.g. "countryCode",
 * "units[2].name") back to the wizard step that collects it, so a
 * validation_failed response from the final submit can send the user to
 * the right step. Property-level fields default to step 0 if unrecognized
 * rather than silently landing nowhere. */
export function stepForField(field: string): WizardStepIndex {
  if (field.startsWith("units[")) {
    return 3;
  }
  if (field === "street" || field === "houseNumber" || field === "addressLine2" || field === "city" || field === "postalCode" || field === "countryCode") {
    return 1;
  }
  return 0;
}

/** A human-readable Czech label for a backend field name, used only to
 * present a server-side validation error the frontend's own zod checks
 * didn't already catch (defense in depth, expected to be rare). */
export function fieldLabel(field: string): string {
  const unitMatch = /^units\[(\d+)\]\.(.+)$/.exec(field);
  if (unitMatch) {
    const [, index, inner] = unitMatch;
    return `Jednotka ${Number(index) + 1} – ${FIELD_LABELS[inner ?? ""] ?? inner}`;
  }
  return FIELD_LABELS[field] ?? field;
}

const FIELD_LABELS: Record<string, string> = {
  name: "Název",
  street: "Ulice",
  houseNumber: "Číslo popisné",
  addressLine2: "Doplňující adresa",
  city: "Město",
  postalCode: "PSČ",
  countryCode: "Země",
  note: "Poznámka",
  unitNumber: "Označení jednotky",
  unitType: "Typ jednotky",
  floorNumber: "Číslo patra",
  floorLabel: "Popis patra",
  disposition: "Dispozice",
  areaM2: "Plocha",
};
