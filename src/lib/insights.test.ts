import { describe, expect, it } from "vitest";
import { initialState, reduce } from "./store";
import { parseCall } from "./history";

const turn = { id: 1, speaker: "them" as const, text: "What is a coroutine?", interim: "", open: false, start: 0 };

describe("live insights state", () => {
  it("tracks pause, pending questions and clear without ending the call", () => {
    let s = reduce(initialState, { type: "status", state: "live", message: null }, 1000);
    s = reduce(s, { type: "turn", turn });
    s = reduce(s, { type: "paused", on: true });
    s = reduce(s, { type: "pending", questions: [{ id: 1, text: turn.text }] });
    expect(s.paused).toBe(true);
    expect(s.pending).toHaveLength(1);
    s = reduce(s, { type: "contextCleared" });
    expect(s.turns).toHaveLength(0);
    expect(s.pending).toHaveLength(0);
    expect(s.startedAt).toBe(1000);
    expect(s.session).toBe("live");
  });

  it("an ended call is not paused and a continued call gets a fresh review", () => {
    let s = reduce(initialState, { type: "status", state: "live", message: null }, 1000);
    s = reduce(s, { type: "paused", on: true });
    s = reduce(s, { type: "status", state: "idle", message: null }, 2000);
    expect(s.paused).toBe(false);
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
