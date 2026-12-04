import { describe, expect, it } from "vitest";
import { revealStep } from "./useSmoothText";

describe("revealStep", () => {
  it("never reveals more than is waiting", () => {
    expect(revealStep(0)).toBe(0);
    expect(revealStep(1)).toBe(1);
  });
  it("keeps a minimum pace and catches up fast on big bursts", () => {
    expect(revealStep(6)).toBe(2);
    expect(revealStep(600)).toBe(100);
  });
  it("finishes a 600-character answer in well under a second at 60 fps", () => {
    let behind = 600;
    let frames = 0;
    while (behind > 0) {
      behind -= revealStep(behind);
      frames++;
    }
    expect(frames).toBeLessThan(45);
  });
});
