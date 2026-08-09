import { describe, expect, it } from "vitest";

import type { ContractSummary } from "@/api/rentalContracts";
import {
  contractDotTone,
  contractDurationSummary,
  isCurrentlyOccupying,
} from "@/components/contracts/contractOptions";

function contractSummary(overrides: Partial<ContractSummary> = {}): ContractSummary {
  return {
    id: "aaaaaaaa-0000-4000-8000-000000000000",
    propertyId: "bbbbbbbb-0000-4000-8000-000000000000",
    propertyName: "Dům",
    unitId: "cccccccc-0000-4000-8000-000000000000",
    unitName: "Byt 1",
    contractNumber: null,
    status: "confirmed",
    temporalState: "active",
    startsOn: "2027-01-01",
    endsOn: null,
    terminatedOn: null,
    monthlyRentAmountMinor: 1_000_000,
    currencyCode: "CZK",
    paymentDueDay: 15,
    requiredDepositAmountMinor: 0,
    note: null,
    pendingEndsOnChange: null,
    pendingPaymentDueDayChange: null,
    pendingMonthlyRentAmountChange: null,
    parties: [],
    createdAt: "2027-01-01T00:00:00Z",
    updatedAt: "2027-01-01T00:00:00Z",
    ...overrides,
  };
}

describe("isCurrentlyOccupying", () => {
  it("treats an active contract as currently occupying", () => {
    const contract = contractSummary({ temporalState: "active" });
    expect(isCurrentlyOccupying(contract, "2027-06-15")).toBe(true);
  });

  it("treats an upcoming contract as not currently occupying", () => {
    const contract = contractSummary({ temporalState: "upcoming", startsOn: "2027-06-01" });
    expect(isCurrentlyOccupying(contract, "2027-01-01")).toBe(false);
  });

  it("treats an ended contract as not currently occupying", () => {
    const contract = contractSummary({
      temporalState: "ended",
      startsOn: "2026-01-01",
      endsOn: "2026-12-31",
    });
    expect(isCurrentlyOccupying(contract, "2027-01-01")).toBe(false);
  });

  it("treats a cancelled contract as not currently occupying", () => {
    const contract = contractSummary({ temporalState: "cancelled", status: "cancelled" });
    expect(isCurrentlyOccupying(contract, "2027-01-01")).toBe(false);
  });

  // The core regression case: derive_temporal_state always reports
  // "terminated" once a contract's status is terminated, regardless of
  // whether terminatedOn has actually passed — occupancy must still
  // reflect reality until that date.
  it("treats a terminated contract with a future terminatedOn as still occupying", () => {
    const contract = contractSummary({
      status: "terminated",
      temporalState: "terminated",
      startsOn: "2027-01-01",
      terminatedOn: "2027-12-31",
    });
    expect(isCurrentlyOccupying(contract, "2027-06-15")).toBe(true);
  });

  it("treats a terminated contract whose terminatedOn is today as still occupying", () => {
    const contract = contractSummary({
      status: "terminated",
      temporalState: "terminated",
      startsOn: "2027-01-01",
      terminatedOn: "2027-06-15",
    });
    expect(isCurrentlyOccupying(contract, "2027-06-15")).toBe(true);
  });

  it("treats a terminated contract whose terminatedOn has already passed as not occupying", () => {
    const contract = contractSummary({
      status: "terminated",
      temporalState: "terminated",
      startsOn: "2027-01-01",
      terminatedOn: "2027-06-14",
    });
    expect(isCurrentlyOccupying(contract, "2027-06-15")).toBe(false);
  });

  it("treats a terminated contract that never started as not occupying yet", () => {
    // Terminated before it ever began (called off early) — mirrors the
    // backend's own list_current_units_for_persons guard.
    const contract = contractSummary({
      status: "terminated",
      temporalState: "terminated",
      startsOn: "2027-06-01",
      terminatedOn: "2027-12-31",
    });
    expect(isCurrentlyOccupying(contract, "2027-01-01")).toBe(false);
  });
});

describe("contractDotTone", () => {
  it("is emerald for an active contract on an indefinite term", () => {
    const contract = contractSummary({ temporalState: "active", endsOn: null });
    expect(contractDotTone(contract, "2027-06-15")).toBe("emerald");
  });

  it("is emerald for an active contract whose endsOn is well beyond 30 days", () => {
    const contract = contractSummary({ temporalState: "active", endsOn: "2027-12-31" });
    expect(contractDotTone(contract, "2027-06-15")).toBe("emerald");
  });

  it("is amber for an active contract whose endsOn is within 30 days", () => {
    const contract = contractSummary({ temporalState: "active", endsOn: "2027-07-07" });
    expect(contractDotTone(contract, "2027-06-15")).toBe("amber");
  });

  it("is amber for a terminated contract with a future terminatedOn, regardless of how far off", () => {
    const contract = contractSummary({
      status: "terminated",
      temporalState: "terminated",
      terminatedOn: "2028-01-01",
    });
    expect(contractDotTone(contract, "2027-06-15")).toBe("amber");
  });

  it("is red for a terminated contract whose terminatedOn has already passed", () => {
    const contract = contractSummary({
      status: "terminated",
      temporalState: "terminated",
      terminatedOn: "2027-01-01",
    });
    expect(contractDotTone(contract, "2027-06-15")).toBe("red");
  });

  it("is red for a naturally ended contract", () => {
    const contract = contractSummary({ temporalState: "ended", endsOn: "2026-12-31" });
    expect(contractDotTone(contract, "2027-06-15")).toBe("red");
  });

  it("is slate for an upcoming contract", () => {
    const contract = contractSummary({ temporalState: "upcoming", startsOn: "2027-09-01" });
    expect(contractDotTone(contract, "2027-06-15")).toBe("slate");
  });

  it("is slate for a cancelled contract", () => {
    const contract = contractSummary({ temporalState: "cancelled", status: "cancelled" });
    expect(contractDotTone(contract, "2027-06-15")).toBe("slate");
  });
});

describe("contractDurationSummary", () => {
  it("reads 'na dobu neurčitou' for an active, indefinite contract", () => {
    const contract = contractSummary({ temporalState: "active", endsOn: null });
    expect(contractDurationSummary(contract, "2027-06-15")).toEqual({
      text: "na dobu neurčitou",
      isEndingSoon: false,
    });
  });

  it("reads months remaining for an active contract ending well beyond 30 days", () => {
    const contract = contractSummary({ temporalState: "active", endsOn: "2028-06-15" });
    const result = contractDurationSummary(contract, "2027-06-15");
    expect(result.isEndingSoon).toBe(false);
    expect(result.text).toMatch(/^zbývá \d+ měsíc/);
  });

  it("switches to days and flags isEndingSoon within 30 days", () => {
    const contract = contractSummary({ temporalState: "active", endsOn: "2027-07-07" });
    expect(contractDurationSummary(contract, "2027-06-15")).toEqual({
      text: "zbývá 22 dnů",
      isEndingSoon: true,
    });
  });

  it("reads 'začíná za' for an upcoming contract", () => {
    const contract = contractSummary({ temporalState: "upcoming", startsOn: "2027-07-09" });
    expect(contractDurationSummary(contract, "2027-06-15")).toEqual({
      text: "začíná za 24 dnů",
      isEndingSoon: false,
    });
  });

  it("reads 'ukončeno' with the actual end date for a naturally ended contract", () => {
    const contract = contractSummary({ temporalState: "ended", endsOn: "2026-04-30" });
    expect(contractDurationSummary(contract, "2027-06-15")).toEqual({
      text: "ukončeno 30. 4. 2026",
      isEndingSoon: false,
    });
  });

  it("reads 'zrušeno' for a cancelled contract", () => {
    const contract = contractSummary({ temporalState: "cancelled", status: "cancelled" });
    expect(contractDurationSummary(contract, "2027-06-15")).toEqual({
      text: "zrušeno",
      isEndingSoon: false,
    });
  });
});
