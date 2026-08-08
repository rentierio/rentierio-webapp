import { describe, expect, it } from "vitest";

import { formatMinorAsMoney, formatMoney, formatMoneyWithoutCurrency, parseMoneyToMinor } from "@/lib/money";

describe("parseMoneyToMinor", () => {
  it("parses a whole number of major units", () => {
    expect(parseMoneyToMinor("14500")).toBe(1_450_000);
  });

  it("accepts both a comma and a dot as the decimal separator", () => {
    expect(parseMoneyToMinor("14500,50")).toBe(1_450_050);
    expect(parseMoneyToMinor("14500.50")).toBe(1_450_050);
  });

  it("pads a single fractional digit", () => {
    expect(parseMoneyToMinor("10,5")).toBe(1_050);
  });

  it("accepts zero", () => {
    expect(parseMoneyToMinor("0")).toBe(0);
  });

  it("trims surrounding whitespace", () => {
    expect(parseMoneyToMinor("  100  ")).toBe(10_000);
  });

  it("ignores spaces used as a thousands separator, matching the financial step's own hint text", () => {
    expect(parseMoneyToMinor("14 500,00")).toBe(1_450_000);
    expect(parseMoneyToMinor("1 450 000")).toBe(145_000_000);
  });

  it("rejects a negative amount", () => {
    expect(parseMoneyToMinor("-100")).toBeNull();
  });

  it("rejects more than two fractional digits", () => {
    expect(parseMoneyToMinor("100,123")).toBeNull();
  });

  it("rejects non-numeric input", () => {
    expect(parseMoneyToMinor("abc")).toBeNull();
    expect(parseMoneyToMinor("")).toBeNull();
    expect(parseMoneyToMinor("1,2,3")).toBeNull();
  });

  it("round-trips a large amount without floating-point drift", () => {
    // 99,999,999.99 in minor units — close to MAX_AMOUNT_MINOR but still a
    // value a naive `parseFloat(...) * 100` could round incorrectly.
    expect(parseMoneyToMinor("99999999,99")).toBe(9_999_999_999);
  });
});

describe("formatMinorAsMoney", () => {
  it("formats a whole number of minor units", () => {
    expect(formatMinorAsMoney(1_450_000)).toBe("14500,00");
  });

  it("pads a single-digit fractional part", () => {
    expect(formatMinorAsMoney(1_050)).toBe("10,50");
  });

  it("formats zero", () => {
    expect(formatMinorAsMoney(0)).toBe("0,00");
  });

  it("round-trips through parseMoneyToMinor", () => {
    const minor = parseMoneyToMinor("1234,56");
    expect(minor).not.toBeNull();
    expect(formatMinorAsMoney(minor as number)).toBe("1234,56");
  });

  // A computed amount (e.g. a deposit transaction's own signed
  // `balanceEffectMinor`) can legitimately be negative, unlike every amount
  // `parseMoneyToMinor` itself produces.
  it("preserves the sign for a negative amount under one major unit", () => {
    expect(formatMinorAsMoney(-50)).toBe("-0,50");
  });

  it("preserves the sign for a negative amount of one or more major units", () => {
    expect(formatMinorAsMoney(-150)).toBe("-1,50");
  });

  it("formats negative zero the same as zero", () => {
    expect(formatMinorAsMoney(-0)).toBe("0,00");
  });
});

describe("formatMoney", () => {
  it("adds thousands separators and the Kč suffix for CZK", () => {
    expect(formatMoney(145_000_000, "CZK")).toBe("1 450 000,00 Kč");
  });

  it("uses the currency code itself as a suffix for a non-CZK currency", () => {
    expect(formatMoney(1_450_000, "EUR")).toBe("14 500,00 EUR");
  });

  it("formats an amount under 1000 with no thousands separator", () => {
    expect(formatMoney(50_000, "CZK")).toBe("500,00 Kč");
  });

  it("preserves the sign for a negative total under one major unit", () => {
    expect(formatMoney(-50, "CZK")).toBe("-0,50 Kč");
  });

  it("preserves the sign and thousands separators for a large negative total", () => {
    expect(formatMoney(-145_000_000, "CZK")).toBe("-1 450 000,00 Kč");
  });
});

describe("formatMoneyWithoutCurrency", () => {
  it("adds thousands separators but no currency suffix", () => {
    expect(formatMoneyWithoutCurrency(145_000_000)).toBe("1 450 000,00");
  });

  it("preserves the sign for a negative amount", () => {
    expect(formatMoneyWithoutCurrency(-50)).toBe("-0,50");
  });
});
