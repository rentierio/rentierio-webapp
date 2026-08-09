import { describe, expect, it } from "vitest";

import type { RecurringChargeSummary } from "@/api/recurringCharges";
import type { ContractSummary } from "@/api/rentalContracts";
import { computeCurrentChargeTotals } from "@/lib/chargeTotals";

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

function charge(overrides: Partial<RecurringChargeSummary> = {}): RecurringChargeSummary {
  return {
    id: "dddddddd-0000-4000-8000-000000000000",
    contractId: "aaaaaaaa-0000-4000-8000-000000000000",
    category: "electricity",
    customLabel: null,
    amountMinor: 200_000,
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

describe("computeCurrentChargeTotals", () => {
  it("returns all zeros for a contract not currently occupying", () => {
    const contract = contractSummary({ temporalState: "upcoming", startsOn: "2027-06-01" });
    const totals = computeCurrentChargeTotals(contract, [charge()], "2027-01-01");
    expect(totals).toEqual({
      isContractCurrentlyActive: false,
      rentEffectiveToday: false,
      fixedTotalMinor: 0,
      settleableTotalMinor: 0,
      totalMinor: 0,
      earliestFutureDate: null,
    });
  });

  it("falls back to the contract's own monthly rent when no rent charge is effective", () => {
    const contract = contractSummary({ monthlyRentAmountMinor: 1_500_000 });
    const totals = computeCurrentChargeTotals(
      contract,
      [charge({ category: "electricity", amountMinor: 200_000, participatesInSettlement: true })],
      "2027-06-15",
    );
    expect(totals.rentEffectiveToday).toBe(false);
    expect(totals.fixedTotalMinor).toBe(1_500_000);
    expect(totals.settleableTotalMinor).toBe(200_000);
    expect(totals.totalMinor).toBe(1_700_000);
  });

  it("uses the effective rent charge instead of the contractual fallback once one exists", () => {
    const contract = contractSummary({ monthlyRentAmountMinor: 1_500_000 });
    const totals = computeCurrentChargeTotals(
      contract,
      [charge({ category: "rent", amountMinor: 1_600_000, participatesInSettlement: false })],
      "2027-06-15",
    );
    expect(totals.rentEffectiveToday).toBe(true);
    expect(totals.fixedTotalMinor).toBe(1_600_000);
    expect(totals.settleableTotalMinor).toBe(0);
    expect(totals.totalMinor).toBe(1_600_000);
  });

  it("splits fixed and settleable totals across multiple charges", () => {
    const contract = contractSummary({ monthlyRentAmountMinor: 1_500_000 });
    const totals = computeCurrentChargeTotals(
      contract,
      [
        charge({ id: "rent", category: "rent", amountMinor: 1_500_000, participatesInSettlement: false }),
        charge({ id: "cleaning", category: "cleaning", amountMinor: 20_000, participatesInSettlement: false }),
        charge({ id: "electricity", category: "electricity", amountMinor: 250_000, participatesInSettlement: true }),
        charge({ id: "water", category: "water", amountMinor: 50_000, participatesInSettlement: true }),
      ],
      "2027-06-15",
    );
    expect(totals.fixedTotalMinor).toBe(1_520_000);
    expect(totals.settleableTotalMinor).toBe(300_000);
    expect(totals.totalMinor).toBe(1_820_000);
  });

  it("excludes a charge that has fully ended with no successor", () => {
    const contract = contractSummary({ monthlyRentAmountMinor: 1_500_000 });
    const totals = computeCurrentChargeTotals(
      contract,
      [charge({ id: "past", category: "internet", validFrom: "2026-01-01", validTo: "2026-12-31", amountMinor: 999_999 })],
      "2027-06-15",
    );
    // The ended charge no longer costs anything — only the rent fallback
    // remains, even though its row still renders for history.
    expect(totals.fixedTotalMinor).toBe(1_500_000);
    expect(totals.settleableTotalMinor).toBe(0);
    expect(totals.earliestFutureDate).toBeNull();
  });

  it("includes a charge that hasn't started yet, flagging its start date", () => {
    const contract = contractSummary({ monthlyRentAmountMinor: 1_500_000 });
    const totals = computeCurrentChargeTotals(
      contract,
      [charge({ id: "future", category: "electricity", validFrom: "2027-12-01", amountMinor: 999_999 })],
      "2027-06-15",
    );
    // A brand-new charge (no predecessor) already shows its amount in its
    // own row — the total must include it too, or the two would disagree.
    expect(totals.settleableTotalMinor).toBe(999_999);
    expect(totals.earliestFutureDate).toBe("2027-12-01");
  });

  it("includes both the contractual-rent fallback and a future rent version covering a coverage gap", () => {
    const contract = contractSummary({ monthlyRentAmountMinor: 1_500_000 });
    const totals = computeCurrentChargeTotals(
      contract,
      // The old rent charge ended and the new one hasn't started yet —
      // today falls in the gap between them, so the contractual fallback
      // applies for today *and* the upcoming version's own row still
      // shows its future amount; both must count.
      [charge({ id: "rent", category: "rent", validFrom: "2027-09-01", amountMinor: 1_600_000, participatesInSettlement: false })],
      "2027-06-15",
    );
    expect(totals.rentEffectiveToday).toBe(false);
    expect(totals.fixedTotalMinor).toBe(1_500_000 + 1_600_000);
    expect(totals.earliestFutureDate).toBe("2027-09-01");
  });

  it("reports the earliest of several future-dated charges", () => {
    const contract = contractSummary({ monthlyRentAmountMinor: 1_500_000 });
    const totals = computeCurrentChargeTotals(
      contract,
      [
        charge({ id: "a", category: "electricity", validFrom: "2027-12-01" }),
        charge({ id: "b", category: "water", validFrom: "2027-09-01" }),
      ],
      "2027-06-15",
    );
    expect(totals.earliestFutureDate).toBe("2027-09-01");
  });

  it("returns just the contractual rent when there are no charges at all", () => {
    const contract = contractSummary({ monthlyRentAmountMinor: 1_200_000 });
    const totals = computeCurrentChargeTotals(contract, [], "2027-06-15");
    expect(totals).toEqual({
      isContractCurrentlyActive: true,
      rentEffectiveToday: false,
      fixedTotalMinor: 1_200_000,
      settleableTotalMinor: 0,
      totalMinor: 1_200_000,
      earliestFutureDate: null,
    });
  });
});
