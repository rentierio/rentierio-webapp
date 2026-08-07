import type { ChargeCategory, RecurringChargeSummary } from "@/api/recurringCharges";
import { isEffectiveOnDate } from "@/lib/date";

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

// The backend orders a contract's flat charge list by its raw English
// category identifier (`ORDER BY category, custom_label, valid_from, id`
// in db::recurring_charges::list_for_contract), which happens to bury
// "Nájemné" (rent) 8th alphabetically among the Czech labels. Charge
// cards are sorted by this rank instead — the same order the create
// dialog's dropdown already uses — so rent leads the list rather than
// following raw English alphabetization the Czech UI never shows.
const CATEGORY_ORDER: Record<ChargeCategory, number> = Object.fromEntries(
  CHARGE_CATEGORY_OPTIONS.map((option, index) => [option.value, index]),
) as Record<ChargeCategory, number>;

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

  // A stable sort preserves the backend's existing custom_label
  // ordering among multiple `custom` groups (already alphabetical from
  // its own ORDER BY) — only the category-level position changes.
  return Array.from(groups.values()).sort(
    (a, b) => CATEGORY_ORDER[a.category] - CATEGORY_ORDER[b.category],
  );
}

export interface ScheduledChargeChange {
  oldAmountMinor: number;
  newAmountMinor: number;
  changeDate: string;
}

/** A charge definition already has a future-dated change queued up when its
 * currently open version (`validTo === null`) has a `validFrom` that hasn't
 * arrived yet — the version effective today (if any) is a different,
 * earlier row. This is purely derived from already-fetched charge data (no
 * document/snapshot backend involved) and powers the compressed Poplatky
 * table's amber "změna od <date>" row treatment. Returns `null` when there
 * is no such gap (the open version is already effective, or there is no
 * open version at all). */
export function findScheduledChange(
  group: { versions: RecurringChargeSummary[] },
  today: string,
): ScheduledChargeChange | null {
  const openVersion = group.versions.find((version) => version.validTo === null);
  if (!openVersion || openVersion.validFrom <= today) {
    return null;
  }
  const effectiveVersion = group.versions.find((version) =>
    isEffectiveOnDate(version.validFrom, version.validTo, today),
  );
  if (!effectiveVersion) {
    return null;
  }
  return {
    oldAmountMinor: effectiveVersion.amountMinor,
    newAmountMinor: openVersion.amountMinor,
    changeDate: openVersion.validFrom,
  };
}
