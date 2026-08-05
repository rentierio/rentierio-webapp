import { describe, expect, it } from "vitest";

import type { ContractSummary } from "@/api/rentalContracts";
import { isCurrentlyOccupying } from "@/components/contracts/contractOptions";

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
