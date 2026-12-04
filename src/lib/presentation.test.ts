import { describe, expect, it } from "vitest";
import { mayShowContent, type Affinity } from "./presentation";

describe("presentation display policy", () => {
  it("requires both OS readback and receiver confirmation", () => {
    for (const affinity of ["off", "redactionOnly", "excludedByOs"] as Affinity[]) {
      for (const checked of [false, true]) {
        const status = { enabled: true, affinity, warning: null };
        expect(mayShowContent(status, checked)).toBe(affinity === "excludedByOs" && checked);
      }
    }
  });

  it("keeps content redacted on failure even with a previous confirmation", () => {
    expect(mayShowContent({ enabled: true, affinity: "excludedByOs", warning: "failed" }, true)).toBe(false);
  });

  it("displays normal views when privacy is explicitly off", () => {
    expect(mayShowContent({ enabled: false, affinity: "off", warning: null }, false)).toBe(true);
  });
});
