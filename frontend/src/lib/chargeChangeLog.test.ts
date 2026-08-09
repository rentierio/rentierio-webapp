import { describe, expect, it } from "vitest";

import type { RecurringChargeSummary } from "@/api/recurringCharges";
import type { ContractSummary } from "@/api/rentalContracts";
import { buildChargeChangeLog, computeChargeTotalMinorOnDate } from "@/lib/chargeChangeLog";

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
    startsOn: "2026-08-07",
    endsOn: null,
    terminatedOn: null,
    monthlyRentAmountMinor: 1_500_000,
    currencyCode: "CZK",
    paymentDueDay: 7,
    requiredDepositAmountMinor: 0,
    note: null,
    pendingEndsOnChange: null,
    pendingPaymentDueDayChange: null,
    pendingMonthlyRentAmountChange: null,
    parties: [],
    createdAt: "2026-08-07T00:00:00Z",
    updatedAt: "2026-08-07T00:00:00Z",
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
    validFrom: "2026-08-07",
    validTo: null,
    dueDay: 7,
    participatesInSettlement: true,
    createdAt: "2026-08-07T00:00:00Z",
    updatedAt: "2026-08-07T00:00:00Z",
    ...overrides,
  };
}

describe("buildChargeChangeLog", () => {
  it("inception only: a contract with charges only from signing has one entry", () => {
    const contract = contractSummary();
    const log = buildChargeChangeLog(contract, [
      charge({ id: "electricity", category: "electricity", amountMinor: 200_000 }),
      charge({ id: "water", category: "water", amountMinor: 65_000 }),
    ]);
    expect(log).toHaveLength(1);
    const [inception] = log;
    expect(inception).toMatchObject({
      effectiveFrom: "2026-08-07",
      isInception: true,
      chargeCountAtInception: 2,
      changes: [],
    });
    expect(inception?.totalMinor).toBe(1_500_000 + 200_000 + 65_000);
  });

  it("one change: a superseded charge produces an inception entry and a changed entry", () => {
    const contract = contractSummary();
    const log = buildChargeChangeLog(contract, [
      charge({
        id: "electricity-old",
        category: "electricity",
        amountMinor: 200_000,
        validFrom: "2026-08-07",
        validTo: "2026-10-06",
      }),
      charge({
        id: "electricity-new",
        category: "electricity",
        amountMinor: 230_000,
        validFrom: "2026-10-07",
      }),
    ]);
    expect(log).toHaveLength(2);
    // Newest first.
    const [changed, inception] = log;
    expect(changed?.effectiveFrom).toBe("2026-10-07");
    expect(changed?.isInception).toBe(false);
    expect(changed?.changes).toEqual([
      {
        logKind: "charge",
        category: "electricity",
        customLabel: null,
        kind: "changed",
        oldAmountMinor: 200_000,
        newAmountMinor: 230_000,
        participatesInSettlement: true,
        versionId: "electricity-new",
      },
    ]);
    expect(changed?.totalMinor).toBe(1_500_000 + 230_000);
    expect(inception).toMatchObject({ effectiveFrom: "2026-08-07", isInception: true, chargeCountAtInception: 1 });
  });

  it("two changes in the same period: two definitions changing on the same date share one entry", () => {
    const contract = contractSummary();
    const log = buildChargeChangeLog(contract, [
      charge({
        id: "electricity-old",
        category: "electricity",
        amountMinor: 200_000,
        validFrom: "2026-08-07",
        validTo: "2026-10-06",
      }),
      charge({
        id: "electricity-new",
        category: "electricity",
        amountMinor: 230_000,
        validFrom: "2026-10-07",
      }),
      charge({
        id: "water-old",
        category: "water",
        amountMinor: 60_000,
        validFrom: "2026-08-07",
        validTo: "2026-10-06",
        participatesInSettlement: true,
      }),
      charge({
        id: "water-new",
        category: "water",
        amountMinor: 65_000,
        validFrom: "2026-10-07",
        participatesInSettlement: true,
      }),
    ]);
    expect(log).toHaveLength(2);
    const [changed] = log;
    expect(changed?.effectiveFrom).toBe("2026-10-07");
    expect(changed?.changes).toHaveLength(2);
    expect(
      changed?.changes
        .filter((c) => c.logKind === "charge")
        .map((c) => c.category)
        .sort(),
    ).toEqual(["electricity", "water"]);
    expect(changed?.totalMinor).toBe(1_500_000 + 230_000 + 65_000);
  });

  it("an ended charge with no replacement produces its own entry", () => {
    const contract = contractSummary();
    const log = buildChargeChangeLog(contract, [
      charge({
        id: "internet",
        category: "internet",
        amountMinor: 50_000,
        validFrom: "2026-08-07",
        validTo: "2026-12-06",
        participatesInSettlement: false,
      }),
    ]);
    expect(log).toHaveLength(2);
    const [ended] = log;
    expect(ended).toMatchObject({ effectiveFrom: "2026-12-07", isInception: false });
    expect(ended?.changes).toEqual([
      {
        logKind: "charge",
        category: "internet",
        customLabel: null,
        kind: "ended",
        oldAmountMinor: 50_000,
        newAmountMinor: null,
        participatesInSettlement: false,
        versionId: null,
      },
    ]);
    // The rent fallback remains; the ended internet charge no longer counts.
    expect(ended?.totalMinor).toBe(1_500_000);
  });

  it("a future-dated change still appears, with its own future total", () => {
    const contract = contractSummary();
    const log = buildChargeChangeLog(contract, [
      charge({
        id: "electricity-old",
        category: "electricity",
        amountMinor: 200_000,
        validFrom: "2026-08-07",
        validTo: "2027-02-06",
      }),
      charge({
        id: "electricity-new",
        category: "electricity",
        amountMinor: 230_000,
        validFrom: "2027-02-07",
      }),
    ]);
    expect(log).toHaveLength(2);
    const [changed] = log;
    expect(changed?.effectiveFrom).toBe("2027-02-07");
    expect(changed?.changes[0]).toMatchObject({ kind: "changed", oldAmountMinor: 200_000, newAmountMinor: 230_000 });
    expect(changed?.totalMinor).toBe(1_500_000 + 230_000);
  });

  it("a 'new' change line carries the new version's own id, so it can be edited before it takes effect", () => {
    const contract = contractSummary();
    const log = buildChargeChangeLog(contract, [
      charge({
        id: "custom-parking",
        category: "custom",
        customLabel: "Parking",
        amountMinor: 5_000,
        validFrom: "2026-10-07",
      }),
    ]);
    const [added] = log;
    expect(added?.changes[0]).toMatchObject({ kind: "new", versionId: "custom-parking" });
  });
});

describe("computeChargeTotalMinorOnDate", () => {
  it("evaluates strictly on the given date, ignoring a later open version", () => {
    const contract = contractSummary();
    const charges = [
      charge({
        id: "electricity-old",
        category: "electricity",
        amountMinor: 200_000,
        validFrom: "2026-08-07",
        validTo: "2026-10-06",
      }),
      charge({
        id: "electricity-new",
        category: "electricity",
        amountMinor: 230_000,
        validFrom: "2026-10-07",
      }),
    ];
    // On a date before the new version starts, the old amount still applies
    // — unlike `computeCurrentChargeTotals`, which would already show the
    // open (future) version's amount regardless of the probe date.
    expect(computeChargeTotalMinorOnDate(contract, charges, "2026-09-01")).toBe(1_500_000 + 200_000);
    expect(computeChargeTotalMinorOnDate(contract, charges, "2026-10-07")).toBe(1_500_000 + 230_000);
  });
});
