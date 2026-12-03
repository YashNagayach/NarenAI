// Mirrors the Rust types in src-tauri (serde camelCase).

export type Provider = "anthropic" | "deepgram" | "openai";
export type AiProvider = "openai" | "anthropic";
export type SessionState = "idle" | "connecting" | "live" | "reconnecting" | "error";
export type AnswerKind = "auto" | "manual" | "ask" | "screen" | "intro";
export type TextSize = "small" | "medium" | "large";
export type Theme = "dark" | "light" | "system";

export interface Settings {
  resume: string;
  rememberResume: boolean;
  /** Optional extra notes: role, company, anything to keep in mind. */
  context: string;
  answerStyle: string;
  intro: string;
  introSource: number;
  keyTerms: string;
  autoAnswer: boolean;
  language: string;
  model: string;
  turbo: boolean;
  alwaysOnTop: boolean;
  overlayOpacity: number;
  textSize: TextSize;
  theme: Theme;
  onboarded: boolean;
}

export interface ModelOption {
  id: string;
  label: string;
  provider: AiProvider;
}

export interface Shortcuts {
  answer: string;
  screen: string;
  toggle: string;
}

export interface Bootstrap {
  settings: Settings;
  hasAnthropicKey: boolean;
  hasOpenaiKey: boolean;
  hasDeepgramKey: boolean;
  live: boolean;
  platform: string;
  version: string;
  models: ModelOption[];
  shortcuts: Shortcuts;
  introFresh: boolean;
  defaultAnswerStyle: string;
}

export interface Turn {
  id: number;
  speaker: "them" | "you";
  text: string;
  interim: string;
  open: boolean;
  start: number;
}

export type UiEvent =
  | { type: "status"; state: SessionState; message: string | null }
  | { type: "notice"; level: "warn" | "info"; message: string }
  | { type: "levels"; them: number; you: number }
  | { type: "turn"; turn: Turn }
  | { type: "transcriptCleared" }
  | { type: "answerStart"; id: number; kind: AnswerKind; question: string; replaces: number | null }
  | { type: "answerDelta"; id: number; text: string }
  | { type: "answerDone"; id: number; firstWordMs: number | null; totalMs: number; cached: boolean }
  | { type: "answerError"; id: number; message: string }
  | { type: "answerCancelled"; id: number }
  | { type: "notesStart" }
  | { type: "notesDelta"; text: string }
  | { type: "notesDone"; savedTo: string | null }
  | { type: "notesError"; message: string };
