import { describe, expect, it } from "vitest";
import { initialState, reduce } from "./store";
import { parseCall } from "./history";

describe("continuing a call", () => {
  it("a continued call gets a fresh review", () => {
    let s = reduce(initialState, { type: "status", state: "live", message: null }, 1000);
    s = reduce(s, { type: "status", state: "idle", message: null }, 2000);
    s = reduce(s, { type: "notesStart" });
    s = reduce(s, { type: "notesDone", savedTo: null });
    expect(s.notes.status).toBe("done");
    s = reduce(s, { type: "status", state: "connecting", message: null }, 3000);
    expect(s.notes.status).toBe("idle");
  });
});

describe("saved calls", () => {
  it("splits a saved call into review and transcript", () => {
    const file = "# Call — Friday\n\n## Notes\n\n**Summary**\nGood.\n\n## Transcript\n\nThem: Hi?  \nYou: Hello.  \n";
    const { review, transcript } = parseCall(file);
    expect(review).toBe("**Summary**\nGood.");
    expect(transcript).toEqual(["Them: Hi?", "You: Hello."]);
  });

  it("handles a call without a review", () => {
    const { review, transcript } = parseCall("# Call — Friday\n\n## Transcript\n\nThem: Hi?  \n");
    expect(review).toBe("");
    expect(transcript).toEqual(["Them: Hi?"]);
  });
});
