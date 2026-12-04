import type { AnswerKind, PendingQuestion, SessionState, Turn, UiEvent } from "./types";

export interface Answer {
  id: number;
  kind: AnswerKind;
  question: string;
  text: string;
  status: "streaming" | "done" | "error" | "cancelled";
  error?: string;
  firstWordMs?: number | null;
  totalMs?: number;
  cached?: boolean;
}

export interface Notice {
  id: number;
  level: "warn" | "info";
  message: string;
}

export interface NotesState {
  status: "idle" | "streaming" | "done" | "error";
  text: string;
  savedTo: string | null;
  error: string | null;
}

export interface AppState {
  session: SessionState;
  sessionMessage: string | null;
  startedAt: number | null;
  endedAt: number | null;
  turns: Turn[];
  /** Newest first. */
  answers: Answer[];
  notices: Notice[];
  notes: NotesState;
  /** Listening is paused (nothing is being captured). */
  paused: boolean;
  /** Detected questions not answered yet, oldest first. */
  pending: PendingQuestion[];
}

export const initialState: AppState = {
  session: "idle",
  sessionMessage: null,
  startedAt: null,
  endedAt: null,
  turns: [],
  answers: [],
  notices: [],
  notes: { status: "idle", text: "", savedTo: null, error: null },
  paused: false,
  pending: [],
};

const MAX_TURNS = 600;
const MAX_ANSWERS = 30;
let noticeSeq = 0;

function updateAnswer(state: AppState, id: number, f: (a: Answer) => Answer): AppState {
  let hit = false;
  const answers = state.answers.map((a) => {
    if (a.id !== id) return a;
    hit = true;
    return f(a);
  });
  return hit ? { ...state, answers } : state;
}

export type Action = UiEvent | { type: "dismissNotice"; id: number } | { type: "localNotice"; level: "warn" | "info"; message: string };

export function reduce(state: AppState, ev: Action, now: number = Date.now()): AppState {
  switch (ev.type) {
    case "status": {
      const wasActive = state.session !== "idle" && state.session !== "error";
      const isActive = ev.state !== "idle" && ev.state !== "error";
      return {
        ...state,
        session: ev.state,
        sessionMessage: ev.message,
        startedAt: !wasActive && isActive ? now : state.startedAt,
        endedAt: wasActive && !isActive ? now : isActive ? null : state.endedAt,
        // A (continued) call needs a fresh review; an ended call isn't paused.
        notes: !wasActive && isActive ? initialState.notes : state.notes,
        paused: isActive ? state.paused : false,
        pending: isActive ? state.pending : [],
      };
    }
    case "paused":
      return { ...state, paused: ev.on };
    case "pending":
      return { ...state, pending: ev.questions };
    case "contextCleared":
      return { ...state, turns: [], answers: [], pending: [] };
    case "transcriptCleared": {
      return {
        ...state,
        turns: [],
        answers: [],
        pending: [],
        notes: initialState.notes,
        startedAt: null,
        endedAt: null,
      };
    }
    case "turn": {
      const idx = state.turns.findIndex((t) => t.id === ev.turn.id);
      let turns: Turn[];
      if (idx >= 0) {
        turns = state.turns.slice();
        turns[idx] = ev.turn;
      } else {
        turns = [...state.turns, ev.turn];
        if (turns.length > MAX_TURNS) turns = turns.slice(-MAX_TURNS);
      }
      return { ...state, turns };
    }
    case "answerStart": {
      // A longer version of the same question replaces the earlier answer.
      const replaced = ev.replaces == null ? undefined : state.answers.find((a) => a.id === ev.replaces);
      const kept = replaced ? state.answers.filter((a) => a.id !== replaced.id) : state.answers;
      const answers = [
        { id: ev.id, kind: ev.kind, question: ev.question, text: "", status: "streaming" as const },
        ...kept,
      ].slice(0, MAX_ANSWERS);
      return { ...state, answers };
    }
    case "answerDelta":
      return updateAnswer(state, ev.id, (a) => ({ ...a, text: a.text + ev.text }));
    case "answerDone":
      return updateAnswer(state, ev.id, (a) => ({
        ...a,
        status: "done",
        firstWordMs: ev.firstWordMs,
        totalMs: ev.totalMs,
        cached: ev.cached,
      }));
    case "answerError":
      return updateAnswer(state, ev.id, (a) => ({ ...a, status: "error", error: ev.message }));
    case "answerCancelled":
      return updateAnswer(state, ev.id, (a) => (a.status === "streaming" ? { ...a, status: "cancelled" } : a));
    case "notice":
    case "localNotice": {
      // Don't stack identical messages.
      if (state.notices.some((n) => n.message === ev.message)) return state;
      const notices = [...state.notices, { id: ++noticeSeq, level: ev.level, message: ev.message }].slice(-3);
      return { ...state, notices };
    }
    case "dismissNotice":
      return { ...state, notices: state.notices.filter((n) => n.id !== ev.id) };
    case "notesStart":
      return { ...state, notes: { status: "streaming", text: "", savedTo: null, error: null } };
    case "notesDelta":
      return { ...state, notes: { ...state.notes, text: state.notes.text + ev.text } };
    case "notesDone":
      return { ...state, notes: { ...state.notes, status: "done", savedTo: ev.savedTo } };
    case "notesError":
      return { ...state, notes: { ...state.notes, status: "error", error: ev.message } };
    case "levels":
    case "autoAnswer":
      return state; // handled outside the reducer
  }
}
