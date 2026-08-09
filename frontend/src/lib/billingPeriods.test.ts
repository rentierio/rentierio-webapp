import { describe, expect, it } from "vitest";

import {
  isPeriodStart,
  nextPeriodStart,
  periodEndFor,
  periodStartContaining,
  periodStartsFrom,
  previousPeriodStart,
} from "@/lib/billingPeriods";

describe("isPeriodStart", () => {
  it("treats the anchor day of every month as a period start for a mid-month anchor", () => {
    const startsOn = "2026-08-07";
    expect(isPeriodStart(startsOn, "2026-08-07")).toBe(true);
    expect(isPeriodStart(startsOn, "2026-10-07")).toBe(true);
    expect(isPeriodStart(startsOn, "2026-10-08")).toBe(false);
    expect(isPeriodStart(startsOn, "2026-10-06")).toBe(false);
  });

  it("clamps a day-31 anchor to a shorter month's last day", () => {
    const startsOn = "2027-01-31";
    expect(isPeriodStart(startsOn, "2027-02-28")).toBe(true);
    expect(isPeriodStart(startsOn, "2027-02-27")).toBe(false);
    expect(isPeriodStart(startsOn, "2027-03-31")).toBe(true);
    // A leap February.
    expect(isPeriodStart(startsOn, "2028-02-29")).toBe(true);
  });
});

describe("periodEndFor / nextPeriodStart round trip", () => {
  it("the end of one period is always the day before the next period's start", () => {
    const startsOn = "2026-08-07";
    const periodStart = "2026-10-07";
    const end = periodEndFor(startsOn, periodStart);
    expect(end).toBe("2026-11-06");
    expect(isPeriodStart(startsOn, nextPeriodStart(startsOn, periodStart))).toBe(true);
    expect(nextPeriodStart(startsOn, periodStart)).toBe("2026-11-07");
  });

  it("holds across a day-31 anchor's clamped short month", () => {
    const startsOn = "2027-01-31";
    expect(nextPeriodStart(startsOn, "2027-01-31")).toBe("2027-02-28");
    expect(periodEndFor(startsOn, "2027-01-31")).toBe("2027-02-27");
  });
});

describe("previousPeriodStart", () => {
  it("is the inverse of nextPeriodStart", () => {
    const startsOn = "2026-08-07";
    const periodStart = "2026-10-07";
    expect(previousPeriodStart(startsOn, nextPeriodStart(startsOn, periodStart))).toBe(periodStart);
    expect(previousPeriodStart(startsOn, periodStart)).toBe("2026-09-07");
  });

  it("crosses a year boundary correctly", () => {
    expect(previousPeriodStart("2026-08-07", "2027-01-07")).toBe("2026-12-07");
  });

  it("holds across a day-31 anchor's clamped short month", () => {
    expect(previousPeriodStart("2027-01-31", "2027-02-28")).toBe("2027-01-31");
  });
});

describe("periodStartContaining", () => {
  it("returns the date itself when it already is a period start", () => {
    expect(periodStartContaining("2026-08-07", "2026-10-07")).toBe("2026-10-07");
  });

  it("returns the previous period's start for a date in the middle of a period", () => {
    expect(periodStartContaining("2026-08-07", "2026-10-20")).toBe("2026-10-07");
  });

  it("falls back to the previous month when the date precedes this month's anchor day", () => {
    expect(periodStartContaining("2026-08-07", "2026-10-03")).toBe("2026-09-07");
  });

  it("crosses a year boundary correctly", () => {
    expect(periodStartContaining("2026-08-07", "2027-01-03")).toBe("2026-12-07");
  });
});

describe("periodStartsFrom", () => {
  it("returns count consecutive period starts, inclusive of the given start", () => {
    const starts = periodStartsFrom("2026-08-07", "2026-08-07", 4);
    expect(starts).toEqual(["2026-08-07", "2026-09-07", "2026-10-07", "2026-11-07"]);
  });

  it("produces a full year of period starts for a day-31 anchor, clamping every short month", () => {
    const starts = periodStartsFrom("2027-01-31", "2027-01-31", 12);
    expect(starts).toEqual([
      "2027-01-31",
      "2027-02-28",
      "2027-03-31",
      "2027-04-30",
      "2027-05-31",
      "2027-06-30",
      "2027-07-31",
      "2027-08-31",
      "2027-09-30",
      "2027-10-31",
      "2027-11-30",
      "2027-12-31",
    ]);
  });
});
