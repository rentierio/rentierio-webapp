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

export interface ChargeGroupDisplay {
  /** The version to show as this definition's "current" row: the open
   * (`validTo === null`) version whenever one exists — even if it hasn't
   * started yet, since an open version is this definition's own future,
   * not just one possible outcome — else whichever version is effective
   * today, else the most recent version on record (the fallback chain a
   * fully-ended definition needs to still show *something*). */
  version: RecurringChargeSummary;
  /** Whether `version` hasn't started yet (`validFrom` is after `today`) —
   * either a brand-new charge with no predecessor, or a scheduled
   * replacement (see `replacedVersion`). */
  isFutureDated: boolean;
  /** The version `version` will replace, when `version` is future-dated
   * *and* something is effective today — i.e. an actual scheduled change,
   * not just a charge that hasn't started yet. `undefined` for a brand-new
   * charge (nothing to strike through) and whenever `version` isn't
   * future-dated at all. */
  replacedVersion: RecurringChargeSummary | undefined;
  /** Whether `version` is genuinely in effect today — `false` for both a
   * future-dated version and a fully-ended one with no successor. */
  isEffectiveToday: boolean;
}

/** The single per-group resolution every rendering and totalling surface
 * shares (Přehled's summary card, the Poplatky tab's own table, and
 * `computeCurrentChargeTotals`) — previously each reimplemented its own
 * version of "which version do I show/count", which is exactly how the
 * amount, settlement type, and total for the same charge ended up
 * disagreeing with each other. Purely derived from already-fetched charge
 * data (no document/snapshot backend involved). */
export function resolveChargeGroupDisplay(
  group: { versions: RecurringChargeSummary[] },
  today: string,
): ChargeGroupDisplay {
  const effectiveVersion = group.versions.find((version) =>
    isEffectiveOnDate(version.validFrom, version.validTo, today),
  );
  const openVersion = group.versions.find((version) => version.validTo === null);
  // The backend orders a contract's flat charge list by
  // category/custom_label/valid_from (see `groupChargesByDefinition`'s own
  // comment), so `[length - 1]` is normally the most recent version — but
  // that ordering is only guaranteed *within* one raw category/custom_label
  // key, and `groupChargesByDefinition` merges custom labels
  // case-insensitively (`"Parking"`/`"parking"`), which the backend's own
  // ORDER BY does not. Sorting by `validFrom` here removes that assumption
  // rather than relying on backend order surviving the merge.
  const mostRecentVersion = [...group.versions].sort((a, b) =>
    a.validFrom < b.validFrom ? -1 : a.validFrom > b.validFrom ? 1 : 0,
  )[group.versions.length - 1] as RecurringChargeSummary;
  const version = openVersion ?? effectiveVersion ?? mostRecentVersion;
  const isFutureDated = version.validFrom > today;
  return {
    version,
    isFutureDated,
    // Only meaningful when `version` is future-dated: `effectiveVersion`
    // is then necessarily a *different* version than `version` (an open
    // version that's already effective today would make `isFutureDated`
    // false), so this is genuinely "what's being replaced", not `version`
    // itself.
    replacedVersion: isFutureDated ? effectiveVersion : undefined,
    isEffectiveToday: version.id === effectiveVersion?.id,
  };
}
