import { describe, expect, it } from "vitest";

import type { RecurringChargeSummary } from "@/api/recurringCharges";
import {
  findScheduledChange,
  formatChargeCategory,
  groupChargesByDefinition,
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

describe("findScheduledChange", () => {
  it("returns the pending change when the open version starts in the future", () => {
    const change = findScheduledChange(
      {
        versions: [
          charge({ id: "1", amountMinor: 200_000, validFrom: "2027-01-01", validTo: "2027-09-30" }),
          charge({ id: "2", amountMinor: 230_000, validFrom: "2027-10-01", validTo: null }),
        ],
      },
      "2027-06-15",
    );
    expect(change).toEqual({ oldAmountMinor: 200_000, newAmountMinor: 230_000, changeDate: "2027-10-01" });
  });

  it("returns null when the open version is already effective today", () => {
    const change = findScheduledChange(
      { versions: [charge({ id: "1", validFrom: "2027-01-01", validTo: null })] },
      "2027-06-15",
    );
    expect(change).toBeNull();
  });

  it("returns null when there is no open version at all (charge has ended)", () => {
    const change = findScheduledChange(
      { versions: [charge({ id: "1", validFrom: "2027-01-01", validTo: "2027-06-30" })] },
      "2027-08-01",
    );
    expect(change).toBeNull();
  });

  it("returns null when the open version starts in the future but nothing is effective today yet", () => {
    const change = findScheduledChange(
      { versions: [charge({ id: "1", validFrom: "2027-10-01", validTo: null })] },
      "2027-06-15",
    );
    expect(change).toBeNull();
  });
});
