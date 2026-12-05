import { describe, expect, it } from "vitest";
import { mayShowContent, readerText, type Affinity } from "./presentation";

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

describe("private answer reader", () => {
  it("keeps unfinished, cancelled and failed answers out of native frames", () => {
    for (const status of ["streaming", "cancelled", "error"] as const) {
      expect(readerText({ status, question: "private question", text: "private text" })).toBe(readerText());
    }
  });

  it("formats and bounds completed answers", () => {
    expect(readerText({ status: "done", question: "Question", text: "**Answer**" })).toContain("Answer");
    expect(readerText({ status: "done", question: "", text: "x".repeat(20000) }).length).toBeLessThanOrEqual(12000);
  });
});
