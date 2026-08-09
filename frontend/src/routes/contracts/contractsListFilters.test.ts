import { describe, expect, it } from "vitest";

import type { ContractSummary } from "@/api/rentalContracts";
import {
  contractStateFilterFor,
  contractsEndingSoon,
  filterContracts,
  paginate,
  propertyFilterOptions,
  stateFilterOptions,
} from "@/routes/contracts/contractsListFilters";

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

describe("contractStateFilterFor", () => {
  it("maps every temporalState to exactly one bucket", () => {
    expect(contractStateFilterFor(contractSummary({ temporalState: "active" }), "2027-06-15")).toBe("current");
    expect(contractStateFilterFor(contractSummary({ temporalState: "upcoming" }), "2027-06-15")).toBe("upcoming");
    expect(contractStateFilterFor(contractSummary({ temporalState: "ended" }), "2027-06-15")).toBe("historical");
    expect(
      contractStateFilterFor(contractSummary({ temporalState: "cancelled", status: "cancelled" }), "2027-06-15"),
    ).toBe("cancelled");
  });

  it("splits a terminated contract by whether terminatedOn has passed", () => {
    const stillOccupying = contractSummary({
      status: "terminated",
      temporalState: "terminated",
      terminatedOn: "2027-12-31",
    });
    expect(contractStateFilterFor(stillOccupying, "2027-06-15")).toBe("current");

    const alreadyOver = contractSummary({
      status: "terminated",
      temporalState: "terminated",
      terminatedOn: "2027-01-01",
    });
    expect(contractStateFilterFor(alreadyOver, "2027-06-15")).toBe("historical");
  });
});

describe("filterContracts", () => {
  const contracts = [
    contractSummary({ id: "a", propertyName: "Klatovská 108", temporalState: "active" }),
    contractSummary({ id: "b", propertyName: "Klatovská 108", temporalState: "upcoming" }),
    contractSummary({ id: "c", propertyName: "Vinohradská 12", temporalState: "active" }),
    contractSummary({
      id: "d",
      propertyName: "Vinohradská 12",
      temporalState: "cancelled",
      status: "cancelled",
    }),
  ];

  it("returns everything when no filter is active", () => {
    expect(filterContracts(contracts, { properties: [], states: [] }, "2027-06-15")).toHaveLength(4);
  });

  it("narrows by multiple selected properties", () => {
    const result = filterContracts(contracts, { properties: ["Klatovská 108"], states: [] }, "2027-06-15");
    expect(result.map((c) => c.id)).toEqual(["a", "b"]);
  });

  it("narrows by multiple selected states", () => {
    const result = filterContracts(contracts, { properties: [], states: ["current", "cancelled"] }, "2027-06-15");
    expect(result.map((c) => c.id).sort()).toEqual(["a", "c", "d"]);
  });

  it("combines property and state filters", () => {
    const result = filterContracts(
      contracts,
      { properties: ["Vinohradská 12"], states: ["current"] },
      "2027-06-15",
    );
    expect(result.map((c) => c.id)).toEqual(["c"]);
  });

  it("returns nothing when the combination matches no contract", () => {
    const result = filterContracts(
      contracts,
      { properties: ["Klatovská 108"], states: ["cancelled"] },
      "2027-06-15",
    );
    expect(result).toHaveLength(0);
  });
});

describe("propertyFilterOptions / stateFilterOptions", () => {
  const contracts = [
    contractSummary({ id: "a", propertyName: "Vinohradská 12", temporalState: "active" }),
    contractSummary({ id: "b", propertyName: "Klatovská 108", temporalState: "upcoming" }),
    contractSummary({ id: "c", propertyName: "Klatovská 108", temporalState: "active" }),
  ];

  it("sorts property options alphabetically with per-property counts", () => {
    expect(propertyFilterOptions(contracts)).toEqual([
      { value: "Klatovská 108", label: "Klatovská 108", count: 2 },
      { value: "Vinohradská 12", label: "Vinohradská 12", count: 1 },
    ]);
  });

  it("counts contracts per state bucket", () => {
    const options = stateFilterOptions(contracts, "2027-06-15");
    expect(options.find((o) => o.value === "current")?.count).toBe(2);
    expect(options.find((o) => o.value === "upcoming")?.count).toBe(1);
    expect(options.find((o) => o.value === "historical")?.count).toBe(0);
  });
});

describe("paginate", () => {
  const items = Array.from({ length: 25 }, (_, i) => i);

  it("defaults to the first page's worth of items", () => {
    const result = paginate(items, 1, 10);
    expect(result.items).toEqual(items.slice(0, 10));
    expect(result.totalPages).toBe(3);
    expect(result.page).toBe(1);
  });

  it("returns the requested page", () => {
    const result = paginate(items, 2, 10);
    expect(result.items).toEqual(items.slice(10, 20));
  });

  it("clamps a page past the last one back to the last page", () => {
    const result = paginate(items, 99, 10);
    expect(result.page).toBe(3);
    expect(result.items).toEqual(items.slice(20, 25));
  });

  it("always reports at least one page, even with zero items", () => {
    const result = paginate([], 1, 10);
    expect(result.totalPages).toBe(1);
    expect(result.items).toEqual([]);
  });

  it("a smaller page size naturally increases the total page count", () => {
    const result = paginate(items, 1, 25);
    expect(result.totalPages).toBe(1);
    const smaller = paginate(items, 1, 10);
    expect(smaller.totalPages).toBe(3);
  });
});

describe("contractsEndingSoon", () => {
  it("includes only currently-occupying contracts whose endsOn is within 30 days", () => {
    const soon = contractSummary({ id: "soon", temporalState: "active", endsOn: "2027-07-07" });
    const far = contractSummary({ id: "far", temporalState: "active", endsOn: "2027-12-31" });
    const indefinite = contractSummary({ id: "indefinite", temporalState: "active", endsOn: null });
    const alreadyEnded = contractSummary({ id: "ended", temporalState: "ended", endsOn: "2026-01-01" });

    const result = contractsEndingSoon([soon, far, indefinite, alreadyEnded], "2027-06-15");
    expect(result.map((c) => c.id)).toEqual(["soon"]);
  });

  it("sorts multiple ending-soon contracts by soonest first", () => {
    const later = contractSummary({ id: "later", temporalState: "active", endsOn: "2027-07-10" });
    const sooner = contractSummary({ id: "sooner", temporalState: "active", endsOn: "2027-06-20" });

    const result = contractsEndingSoon([later, sooner], "2027-06-15");
    expect(result.map((c) => c.id)).toEqual(["sooner", "later"]);
  });

  it("does not flag a terminated contract's own terminatedOn — only a natural endsOn", () => {
    const contract = contractSummary({
      status: "terminated",
      temporalState: "terminated",
      terminatedOn: "2027-06-20",
      endsOn: null,
    });
    expect(contractsEndingSoon([contract], "2027-06-15")).toHaveLength(0);
  });
});
