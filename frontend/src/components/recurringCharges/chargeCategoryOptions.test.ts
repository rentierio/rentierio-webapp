import { describe, expect, it } from "vitest";

import type { RecurringChargeSummary } from "@/api/recurringCharges";
import {
  formatChargeCategory,
  groupChargesByDefinition,
  resolveChargeGroupDisplay,
} from "@/components/recurringCharges/chargeCategoryOptions";

function charge(overrides: Partial<RecurringChargeSummary> = {}): RecurringChargeSummary {
  return {
    id: "aaaaaaaa-0000-4000-8000-000000000000",
    contractId: "bbbbbbbb-0000-4000-8000-000000000000",
    category: "water",
    customLabel: null,
    amountMinor: 65_000,
    currencyCode: "CZK",
    validFrom: "2027-01-01",
    validTo: null,
    dueDay: 15,
    participatesInSettlement: true,
    createdAt: "2027-01-01T00:00:00Z",
    updatedAt: "2027-01-01T00:00:00Z",
    ...overrides,
  };
}

describe("formatChargeCategory", () => {
  it("returns a standard category's Czech label", () => {
    expect(formatChargeCategory("water", null)).toBe("Vodné a stočné");
  });

  it("prefers a custom charge's own label over the generic 'custom' label", () => {
    expect(formatChargeCategory("custom", "Parkovací stání")).toBe("Parkovací stání");
  });

  it("falls back to the generic label if a custom charge somehow has no label", () => {
    expect(formatChargeCategory("custom", null)).toBe("Vlastní poplatek");
  });

  it("falls back to the raw value for an unrecognized category", () => {
    expect(formatChargeCategory("unknown_future_category", null)).toBe("unknown_future_category");
  });
});

describe("groupChargesByDefinition", () => {
  it("groups multiple versions of the same standard category into one definition", () => {
    const groups = groupChargesByDefinition([
      charge({ id: "1", validFrom: "2027-01-01", validTo: "2027-06-30" }),
      charge({ id: "2", validFrom: "2027-07-01", validTo: null }),
    ]);

    expect(groups).toHaveLength(1);
    expect(groups[0]?.versions.map((v) => v.id)).toEqual(["1", "2"]);
  });

  it("keeps different categories as independent definitions", () => {
    const groups = groupChargesByDefinition([
      charge({ id: "1", category: "water" }),
      charge({ id: "2", category: "electricity" }),
    ]);

    expect(groups).toHaveLength(2);
  });

  it("keeps two custom charges with different labels as independent definitions", () => {
    const groups = groupChargesByDefinition([
      charge({ id: "1", category: "custom", customLabel: "Parking" }),
      charge({ id: "2", category: "custom", customLabel: "Storage" }),
    ]);

    expect(groups).toHaveLength(2);
  });

  it("matches a custom charge's label case-insensitively, mirroring the database constraint", () => {
    const groups = groupChargesByDefinition([
      charge({ id: "1", category: "custom", customLabel: "Parking" }),
      charge({ id: "2", category: "custom", customLabel: "parking" }),
    ]);

    expect(groups).toHaveLength(1);
    expect(groups[0]?.versions.map((v) => v.id)).toEqual(["1", "2"]);
  });
});

describe("resolveChargeGroupDisplay", () => {
  it("shows the version effective today when one exists", () => {
    const version = charge({ id: "1", validFrom: "2027-01-01", validTo: null });
    const display = resolveChargeGroupDisplay({ versions: [version] }, "2027-06-15");
    expect(display).toEqual({
      version,
      isFutureDated: false,
      replacedVersion: undefined,
      isEffectiveToday: true,
    });
  });

  it("treats a scheduled replacement as future-dated with the old version to strike through", () => {
    const previous = charge({ id: "1", amountMinor: 200_000, validFrom: "2027-01-01", validTo: "2027-09-30" });
    const upcoming = charge({ id: "2", amountMinor: 230_000, validFrom: "2027-10-01", validTo: null });
    const display = resolveChargeGroupDisplay({ versions: [previous, upcoming] }, "2027-06-15");
    expect(display).toEqual({
      version: upcoming,
      isFutureDated: true,
      replacedVersion: previous,
      isEffectiveToday: false,
    });
  });

  it("treats a brand-new charge (no predecessor) as future-dated with nothing to replace", () => {
    const upcoming = charge({ id: "1", validFrom: "2027-10-01", validTo: null });
    const display = resolveChargeGroupDisplay({ versions: [upcoming] }, "2027-06-15");
    expect(display).toEqual({
      version: upcoming,
      isFutureDated: true,
      replacedVersion: undefined,
      isEffectiveToday: false,
    });
  });

  it("falls back to the most recent version, not future-dated, when the charge has fully ended", () => {
    const ended = charge({ id: "1", validFrom: "2027-01-01", validTo: "2027-06-30" });
    const display = resolveChargeGroupDisplay({ versions: [ended] }, "2027-08-01");
    expect(display).toEqual({
      version: ended,
      isFutureDated: false,
      replacedVersion: undefined,
      isEffectiveToday: false,
    });
  });

  it("resolves the most recent version by validFrom, not array order, across a case-merged custom label", () => {
    // groupChargesByDefinition merges "Parking"/"parking" into one group;
    // the backend's own ORDER BY doesn't guarantee validFrom order survives
    // that merge, so the later-dated version must still win regardless of
    // which one appears first in `versions`.
    const laterVersion = charge({ id: "1", customLabel: "parking", validFrom: "2020-01-01", validTo: "2020-06-30" });
    const earlierVersion = charge({ id: "2", customLabel: "Parking", validFrom: "2019-01-01", validTo: "2019-06-30" });
    const display = resolveChargeGroupDisplay({ versions: [laterVersion, earlierVersion] }, "2027-01-01");
    expect(display.version.id).toBe("1");
  });
});
