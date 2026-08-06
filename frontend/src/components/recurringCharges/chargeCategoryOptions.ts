import type { ChargeCategory, RecurringChargeSummary } from "@/api/recurringCharges";

// Stable English identifiers on the wire (see
// crates/domain/src/recurring_charge.rs); only the label shown to the user
// is Czech.
export const CHARGE_CATEGORY_OPTIONS: { value: ChargeCategory; label: string }[] = [
  { value: "rent", label: "Nájemné" },
  { value: "water", label: "Vodné a stočné" },
  { value: "electricity", label: "Elektřina" },
  { value: "gas", label: "Plyn" },
  { value: "heating", label: "Teplo" },
  { value: "waste", label: "Odpad" },
  { value: "cleaning", label: "Úklid" },
  { value: "common_area_electricity", label: "Elektřina společné prostory" },
  { value: "internet", label: "Internet" },
  { value: "custom", label: "Vlastní poplatek" },
];

export const CHARGE_CATEGORY_LABELS: Record<ChargeCategory, string> = Object.fromEntries(
  CHARGE_CATEGORY_OPTIONS.map((option) => [option.value, option.label]),
) as Record<ChargeCategory, string>;

export const DEFAULT_CHARGE_CATEGORY: ChargeCategory = "rent";

/** A custom charge's own free-text label is the more specific, useful name
 * ("Parking") — showing "Vlastní poplatek" next to it would be redundant.
 * Every other category already has a stable name of its own. */
export function formatChargeCategory(category: string, customLabel: string | null): string {
  if (category === "custom" && customLabel) {
    return customLabel;
  }
  return CHARGE_CATEGORY_LABELS[category as ChargeCategory] ?? category;
}

/** Groups a contract's flat charge list into one entry per charge
 * definition (same category + custom label) — the identity that stays
 * fixed for the life of a definition across `supersede` calls (see
 * `domain::recurring_charge`'s module doc comment). Custom labels are
 * matched case-insensitively, mirroring the backend's
 * `recurring_charges_no_overlapping_effective_period` exclusion
 * constraint, which normalizes both NULL and case via
 * `COALESCE(lower(custom_label), '')`. */
export function groupChargesByDefinition(
  charges: RecurringChargeSummary[],
): { category: ChargeCategory; customLabel: string | null; versions: RecurringChargeSummary[] }[] {
  const groups = new Map<
    string,
    { category: ChargeCategory; customLabel: string | null; versions: RecurringChargeSummary[] }
  >();

  for (const charge of charges) {
    const key = `${charge.category}:${charge.customLabel?.toLowerCase() ?? ""}`;
    const existing = groups.get(key);
    if (existing) {
      existing.versions.push(charge);
    } else {
      groups.set(key, {
        category: charge.category,
        customLabel: charge.customLabel,
        versions: [charge],
      });
    }
  }

  return Array.from(groups.values());
}
