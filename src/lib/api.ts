import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { openUrl } from "@tauri-apps/plugin-opener";
import { createMockBackend } from "./mock";
import type { Bootstrap, PastCall, Provider, QuickAction, Settings, UiEvent } from "./types";

export interface Backend {
  bootstrap(): Promise<Bootstrap>;
  saveSettings(settings: Settings): Promise<Settings>;
  /** Validates and stores the key. Resolves to an optional warning. */
  saveKey(provider: Provider, key: string): Promise<string | null>;
  /** `continueCall` keeps the transcript of the call that just ended. */
  startSession(continueCall?: boolean): Promise<void>;
  stopSession(): Promise<void>;
  answerNow(): Promise<void>;
  /** A typed question; `thinkHarder` trades speed for more reasoning. */
  ask(text: string, thinkHarder?: boolean): Promise<void>;
  quickAction(action: QuickAction): Promise<void>;
  /** Answer one detected question (a chip). */
  answerTurn(turnId: number): Promise<void>;
  /** Pause listening to both sides: no audio leaves the computer. */
  setPaused(paused: boolean): Promise<void>;
  /** Forget the transcript and answers so far; the call goes on. */
  clearContext(): Promise<void>;
  listCalls(): Promise<PastCall[]>;
  readCall(id: string): Promise<string>;
  deleteCall(id: string): Promise<void>;
  deleteAllCalls(): Promise<number>;
  cancelAnswer(): Promise<void>;
  /** Automatic (true) or manual (false) answering. */
  setAutoAnswer(on: boolean): Promise<Settings>;
  setMuted(muted: boolean): Promise<void>;
  generateNotes(): Promise<void>;
  setAlwaysOnTop(on: boolean): Promise<void>;
  /** Extract text from a resume file (PDF, .docx, .txt). */
  importResume(fileName: string, bytes: Uint8Array): Promise<string>;
  /** Write the intro from the saved resume; resolves to the intro text. */
  generateIntro(): Promise<string>;
  /** Save the review as a .docx in Downloads and show it; resolves to the path. */
  exportReport(markdown: string): Promise<string>;
  minimize(): Promise<void>;
  close(): Promise<void>;
  startResize(): Promise<void>;
  onEvent(cb: (ev: UiEvent) => void): Promise<() => void>;
}

function tauriBackend(): Backend {
  return {
    bootstrap: () => invoke<Bootstrap>("bootstrap"),
    saveSettings: (settings) => invoke<Settings>("save_settings", { settings }),
    saveKey: (provider, key) => invoke<string | null>("save_key", { provider, key }),
    startSession: (continueCall = false) => invoke("start_session", { continueCall }),
    stopSession: () => invoke("stop_session"),
    answerNow: () => invoke("answer_now"),
    ask: (text, thinkHarder = false) => invoke("ask", { text, thinkHarder }),
    quickAction: (action) => invoke("quick_action", { action }),
    answerTurn: (turnId) => invoke("answer_turn", { turnId }),
    setPaused: (paused) => invoke("set_paused", { paused }),
    clearContext: () => invoke("clear_context"),
    listCalls: () => invoke<PastCall[]>("list_calls"),
    readCall: (id) => invoke<string>("read_call", { id }),
    deleteCall: (id) => invoke("delete_call", { id }),
    deleteAllCalls: () => invoke<number>("delete_all_calls"),
    cancelAnswer: () => invoke("cancel_answer"),
    setAutoAnswer: (on) => invoke<Settings>("set_auto_answer", { on }),
    setMuted: (muted) => invoke("set_muted", { muted }),
    generateNotes: () => invoke("generate_notes"),
    setAlwaysOnTop: (on) => getCurrentWindow().setAlwaysOnTop(on),
    importResume: (fileName, bytes) => invoke<string>("import_resume", { fileName, bytes: Array.from(bytes) }),
    generateIntro: () => invoke<string>("generate_intro"),
    exportReport: (markdown) => invoke<string>("export_report", { markdown }),
    minimize: () => getCurrentWindow().minimize(),
    close: () => getCurrentWindow().close(),
    startResize: () => getCurrentWindow().startResizeDragging("SouthEast"),
    onEvent: (cb) => listen<UiEvent>("narenai", (e) => cb(e.payload)),
  };
}

export const isTauri = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

/** In a plain browser (design work, screenshots) a scripted demo backend stands in. */
export const backend: Backend = isTauri ? tauriBackend() : createMockBackend();

// Audio levels arrive ~8×/s; keep them out of React state so the app doesn't re-render.
type LevelListener = (them: number, you: number) => void;
const levelListeners = new Set<LevelListener>();
export function onLevels(cb: LevelListener): () => void {
  levelListeners.add(cb);
  return () => levelListeners.delete(cb);
}
export function publishLevels(them: number, you: number) {
  levelListeners.forEach((l) => l(them, you));
}

/** Opens a provider console in the default browser (allow-listed in capabilities). */
export async function openExternal(url: string) {
  if (isTauri) await openUrl(url);
  else window.open(url, "_blank", "noopener");
}

export function errorText(e: unknown): string {
  if (typeof e === "string") return e;
  if (e instanceof Error) return e.message;
  return "Something went wrong.";
}
