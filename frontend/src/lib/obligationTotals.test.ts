import { describe, expect, it } from "vitest";

import type { Adjustment } from "@/api/adjustments";
import type { MonthlyObligationSummary } from "@/api/monthlyObligations";
import { computeMonthlyTotals, computeTotalAsOfDate, monthStartOf } from "@/lib/obligationTotals";

function obligation(overrides: Partial<MonthlyObligationSummary>): MonthlyObligationSummary {
  return {
    id: "obligation-1",
    contractId: "contract-1",
    recurringChargeId: null,
    category: "rent",
    customLabel: null,
    periodStart: "2027-03-01",
    amountMinor: 1_450_000,
    currencyCode: "CZK",
    dueOn: "2027-03-15",
    participatesInSettlement: false,
    isProrated: false,
    createdAt: "2027-01-01T00:00:00Z",
    updatedAt: "2027-01-01T00:00:00Z",
    ...overrides,
  };
}

function adjustment(overrides: Partial<Adjustment>): Adjustment {
  return {
    id: "adjustment-1",
    contractId: "contract-1",
    kind: "debit",
    amountMinor: 5_000,
    currencyCode: "CZK",
    effectiveOn: "2027-03-15",
    reason: "Late payment fee",
    createdAt: "2027-03-15T00:00:00Z",
    ...overrides,
  };
}

describe("monthStartOf", () => {
  it("returns the first day of the month containing the date", () => {
    expect(monthStartOf("2027-03-15")).toBe("2027-03-01");
    expect(monthStartOf("2027-12-31")).toBe("2027-12-01");
  });
});

describe("computeMonthlyTotals", () => {
  it("sums obligations for a month with no adjustments", () => {
    const totals = computeMonthlyTotals(
      [obligation({ periodStart: "2027-03-01", amountMinor: 1_450_000 })],
      [],
    );
    expect(totals).toEqual([
      {
        periodStart: "2027-03-01",
        obligationsTotalMinor: 1_450_000,
        adjustmentsTotalMinor: 0,
        totalMinor: 1_450_000,
      },
    ]);
  });

  it("adds a debit and subtracts a credit into the month it is effective in", () => {
    const totals = computeMonthlyTotals(
      [obligation({ periodStart: "2027-03-01", amountMinor: 1_450_000 })],
      [
        adjustment({ kind: "debit", amountMinor: 5_000, effectiveOn: "2027-03-10" }),
        adjustment({ kind: "credit", amountMinor: 2_000, effectiveOn: "2027-03-20" }),
      ],
    );
    expect(totals).toEqual([
      {
        periodStart: "2027-03-01",
        obligationsTotalMinor: 1_450_000,
        adjustmentsTotalMinor: 3_000,
        totalMinor: 1_453_000,
      },
    ]);
  });

  it("creates a month-only row for an adjustment with no generated obligations", () => {
    const totals = computeMonthlyTotals(
      [],
      [adjustment({ kind: "credit", amountMinor: 2_000, effectiveOn: "2027-05-01" })],
    );
    expect(totals).toEqual([
      {
        periodStart: "2027-05-01",
        obligationsTotalMinor: 0,
        adjustmentsTotalMinor: -2_000,
        totalMinor: -2_000,
      },
    ]);
  });

  it("sorts rows chronologically regardless of input order", () => {
    const totals = computeMonthlyTotals(
      [
        obligation({ periodStart: "2027-06-01" }),
        obligation({ periodStart: "2027-03-01" }),
        obligation({ periodStart: "2027-04-01" }),
      ],
      [],
    );
    expect(totals.map((row) => row.periodStart)).toEqual([
      "2027-03-01",
      "2027-04-01",
      "2027-06-01",
    ]);
  });

  it("merges multiple obligations and adjustments in the same month", () => {
    const totals = computeMonthlyTotals(
      [
        obligation({ id: "a", periodStart: "2027-03-01", amountMinor: 1_450_000 }),
        obligation({ id: "b", periodStart: "2027-03-01", amountMinor: 25_000 }),
      ],
      [
        adjustment({ id: "c", kind: "debit", amountMinor: 1_000, effectiveOn: "2027-03-05" }),
        adjustment({ id: "d", kind: "debit", amountMinor: 2_000, effectiveOn: "2027-03-28" }),
      ],
    );
    expect(totals).toEqual([
      {
        periodStart: "2027-03-01",
        obligationsTotalMinor: 1_475_000,
        adjustmentsTotalMinor: 3_000,
        totalMinor: 1_478_000,
      },
    ]);
  });
});

describe("computeTotalAsOfDate", () => {
  it("only counts obligations due on or before the date", () => {
    const total = computeTotalAsOfDate(
      [
        obligation({ id: "a", dueOn: "2027-03-15", amountMinor: 1_450_000 }),
        obligation({ id: "b", dueOn: "2027-04-15", amountMinor: 1_450_000 }),
      ],
      [],
      "2027-03-31",
    );
    expect(total).toBe(1_450_000);
  });

  it("only counts adjustments effective on or before the date", () => {
    const total = computeTotalAsOfDate(
      [],
      [
        adjustment({ id: "a", kind: "debit", amountMinor: 5_000, effectiveOn: "2027-03-10" }),
        adjustment({ id: "b", kind: "debit", amountMinor: 9_000, effectiveOn: "2027-04-01" }),
      ],
      "2027-03-31",
    );
    expect(total).toBe(5_000);
  });

  it("includes a due-on/effective-on date exactly matching the as-of date", () => {
    const total = computeTotalAsOfDate(
      [obligation({ dueOn: "2027-03-31", amountMinor: 1_000 })],
      [adjustment({ kind: "debit", amountMinor: 500, effectiveOn: "2027-03-31" })],
      "2027-03-31",
    );
    expect(total).toBe(1_500);
  });

  it("subtracts credits from the running total", () => {
    const total = computeTotalAsOfDate(
      [obligation({ dueOn: "2027-03-15", amountMinor: 1_450_000 })],
      [adjustment({ kind: "credit", amountMinor: 450_000, effectiveOn: "2027-03-20" })],
      "2027-03-31",
    );
    expect(total).toBe(1_000_000);
  });

  it("returns zero when nothing is due or effective yet", () => {
    const total = computeTotalAsOfDate(
      [obligation({ dueOn: "2027-04-15" })],
      [adjustment({ effectiveOn: "2027-04-01" })],
      "2027-03-31",
    );
    expect(total).toBe(0);
  });
});
