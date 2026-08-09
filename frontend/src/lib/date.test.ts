import { describe, expect, it } from "vitest";

import { daysUntilIsoDate } from "@/lib/date";

describe("daysUntilIsoDate", () => {
  it("returns 0 for today itself", () => {
    expect(daysUntilIsoDate("2027-06-15", "2027-06-15")).toBe(0);
  });

  it("returns a positive count for a future date", () => {
    expect(daysUntilIsoDate("2027-07-07", "2027-06-15")).toBe(22);
  });

  it("returns a negative count for a past date", () => {
    expect(daysUntilIsoDate("2027-06-01", "2027-06-15")).toBe(-14);
  });

  it("counts correctly across a month boundary", () => {
    expect(daysUntilIsoDate("2027-07-01", "2027-06-28")).toBe(3);
  });

  it("counts correctly across a year boundary", () => {
    expect(daysUntilIsoDate("2028-01-02", "2027-12-30")).toBe(3);
  });
});
