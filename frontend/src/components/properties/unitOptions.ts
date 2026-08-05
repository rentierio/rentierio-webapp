import type { UnitType } from "@/api/properties";

// Stable English identifiers on the wire (see crates/domain/src/unit.rs);
// only the label shown to the user is Czech.
export const UNIT_TYPE_OPTIONS: { value: UnitType; label: string }[] = [
  { value: "apartment", label: "Byt" },
  { value: "house", label: "Dům" },
  { value: "room", label: "Pokoj" },
  { value: "garage", label: "Garáž" },
  { value: "commercial", label: "Komerční prostor" },
  { value: "other", label: "Jiné" },
];

export const UNIT_TYPE_LABELS: Record<UnitType, string> = Object.fromEntries(
  UNIT_TYPE_OPTIONS.map((option) => [option.value, option.label]),
) as Record<UnitType, string>;

export const DEFAULT_UNIT_TYPE: UnitType = "apartment";

/** Quick-fill shortcuts for the most common floors — the user can always
 * override both fields afterwards with a custom label ("Vlastní
 * označení"), which is just the normal free-text field, not a special
 * mode. */
export const FLOOR_SHORTCUTS: { label: string; floorNumber: number; floorLabel: string }[] = [
  { label: "Suterén", floorNumber: -1, floorLabel: "Suterén" },
  { label: "Přízemí", floorNumber: 0, floorLabel: "Přízemí" },
  { label: "1. patro", floorNumber: 1, floorLabel: "1. patro" },
  { label: "2. patro", floorNumber: 2, floorLabel: "2. patro" },
  { label: "3. patro", floorNumber: 3, floorLabel: "3. patro" },
  { label: "Podkroví", floorNumber: 4, floorLabel: "Podkroví" },
];

export function formatUnitType(unitType: string): string {
  return UNIT_TYPE_LABELS[unitType as UnitType] ?? unitType;
}

export function formatFloor(floorNumber: number | null, floorLabel: string | null): string | null {
  if (floorLabel) {
    return floorLabel;
  }
  if (floorNumber !== null) {
    // No custom label was given — show the raw number with enough
    // context ("Patro 0") that it doesn't read as an unrelated stray
    // digit next to the unit type.
    return `Patro ${floorNumber}`;
  }
  return null;
}

export function formatArea(areaM2: number | null): string | null {
  return areaM2 !== null ? `${areaM2} m²` : null;
}

/** "N aktivní jednotka/jednotky/jednotek", as a standalone noun phrase
 * (nominative case) — for a label like the properties list's unit count. */
export function activeUnitCountPhrase(count: number): string {
  if (count === 1) {
    return "aktivní jednotka";
  }
  if (count >= 2 && count <= 4) {
    return "aktivní jednotky";
  }
  return "aktivních jednotek";
}

/** Same as `activeUnitCountPhrase`, but in the accusative case needed as
 * the object of a verb — e.g. "nemovitost má {phrase}." The singular form
 * differs from the nominative ("jednotku", not "jednotka"); 2-4 and 5+
 * happen to share the same word either way. */
export function activeUnitCountPhraseAccusative(count: number): string {
  if (count === 1) {
    return "aktivní jednotku";
  }
  return activeUnitCountPhrase(count);
}
