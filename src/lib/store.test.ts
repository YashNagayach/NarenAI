import { describe, expect, it } from "vitest";
import { initialState, reduce } from "./store";

describe("store", () => {
  it("tracks session start and end times", () => {
    let s = reduce(initialState, { type: "status", state: "connecting", message: null }, 1000);
    expect(s.startedAt).toBe(1000);
    s = reduce(s, { type: "status", state: "live", message: null }, 2000);
    expect(s.startedAt).toBe(1000);
    s = reduce(s, { type: "status", state: "idle", message: null }, 9000);
    expect(s.endedAt).toBe(9000);
  });

  it("upserts turns by id", () => {
    const turn = { id: 1, speaker: "them" as const, text: "", interim: "how", open: true, start: 0 };
    let s = reduce(initialState, { type: "turn", turn });
    s = reduce(s, { type: "turn", turn: { ...turn, text: "How are you?", interim: "", open: false } });
    expect(s.turns).toHaveLength(1);
    expect(s.turns[0]!.text).toBe("How are you?");
  });

  it("streams answers newest-first", () => {
    let s = reduce(initialState, { type: "answerStart", id: 1, kind: "auto", question: "q1", replaces: null });
    s = reduce(s, { type: "answerDelta", id: 1, text: "Hel" });
    s = reduce(s, { type: "answerDelta", id: 1, text: "lo" });
    s = reduce(s, { type: "answerDone", id: 1, firstWordMs: 640, totalMs: 1500, cached: true });
    s = reduce(s, { type: "answerStart", id: 2, kind: "manual", question: "q2", replaces: null });
    expect(s.answers.map((a) => a.id)).toEqual([2, 1]);
    expect(s.answers[1]).toMatchObject({ text: "Hello", status: "done", firstWordMs: 640 });
  });

  it("replaces the answer to a question that grew", () => {
    let s = reduce(initialState, { type: "answerStart", id: 1, kind: "auto", question: "Explain X?", replaces: null });
    s = reduce(s, { type: "answerStart", id: 2, kind: "auto", question: "Explain X? Especially Y", replaces: 1 });
    expect(s.answers.map((a) => a.id)).toEqual([2]);
  });

  it("never shows an earlier answer in place of the new one", () => {
    let s = reduce(initialState, { type: "answerStart", id: 1, kind: "auto", question: "Explain X?", replaces: null });
    s = reduce(s, { type: "answerDelta", id: 1, text: "Old answer" });
    s = reduce(s, { type: "answerStart", id: 2, kind: "auto", question: "Explain X? And Y", replaces: 1 });
    expect(s.answers).toHaveLength(1);
    expect(s.answers[0]).toMatchObject({ id: 2, text: "" });
  });

  it("marks only streaming answers as cancelled", () => {
    let s = reduce(initialState, { type: "answerStart", id: 1, kind: "auto", question: "q", replaces: null });
    s = reduce(s, { type: "answerCancelled", id: 1 });
    expect(s.answers[0]!.status).toBe("cancelled");
  });

  it("dedupes and dismisses notices", () => {
    let s = reduce(initialState, { type: "notice", level: "warn", message: "No mic" });
    s = reduce(s, { type: "notice", level: "warn", message: "No mic" });
    expect(s.notices).toHaveLength(1);
    s = reduce(s, { type: "dismissNotice", id: s.notices[0]!.id });
    expect(s.notices).toHaveLength(0);
  });

  it("clears the previous call when a new one starts", () => {
    let s = reduce(initialState, { type: "answerStart", id: 1, kind: "auto", question: "q", replaces: null });
    s = reduce(s, { type: "transcriptCleared" });
    expect(s.answers).toHaveLength(0);
  });
});
