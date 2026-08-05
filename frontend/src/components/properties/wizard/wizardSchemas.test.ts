import { describe, expect, it } from "vitest";

import { unitDraftSchema } from "@/components/properties/wizard/wizardSchemas";

const BASE_UNIT = {
  name: "Byt 1",
  unitNumber: "",
  unitType: "apartment" as const,
  floorNumber: "",
  floorLabel: "",
  disposition: "",
  areaM2: "",
  note: "",
};

describe("unitDraftSchema", () => {
  it("accepts floor numbers within the backend's -20..300 range", () => {
    expect(unitDraftSchema.safeParse({ ...BASE_UNIT, floorNumber: "-20" }).success).toBe(true);
    expect(unitDraftSchema.safeParse({ ...BASE_UNIT, floorNumber: "300" }).success).toBe(true);
    expect(unitDraftSchema.safeParse({ ...BASE_UNIT, floorNumber: "0" }).success).toBe(true);
  });

  it("rejects floor numbers outside the backend's -20..300 range, matching crates/domain/src/unit.rs", () => {
    expect(unitDraftSchema.safeParse({ ...BASE_UNIT, floorNumber: "-21" }).success).toBe(false);
    expect(unitDraftSchema.safeParse({ ...BASE_UNIT, floorNumber: "301" }).success).toBe(false);
  });

  it("accepts a positive area up to the backend's 100000 m² cap, with a comma or dot decimal", () => {
    expect(unitDraftSchema.safeParse({ ...BASE_UNIT, areaM2: "48,5" }).success).toBe(true);
    expect(unitDraftSchema.safeParse({ ...BASE_UNIT, areaM2: "48.5" }).success).toBe(true);
    expect(unitDraftSchema.safeParse({ ...BASE_UNIT, areaM2: "100000" }).success).toBe(true);
  });

  it("rejects a non-positive or over-cap area, matching crates/domain/src/unit.rs", () => {
    expect(unitDraftSchema.safeParse({ ...BASE_UNIT, areaM2: "0" }).success).toBe(false);
    expect(unitDraftSchema.safeParse({ ...BASE_UNIT, areaM2: "100000,1" }).success).toBe(false);
  });
});
