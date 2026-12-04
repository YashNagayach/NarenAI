// Mirrors the Rust types in src-tauri (serde camelCase).

export type Provider = "anthropic" | "deepgram" | "openai";
export type AiProvider = "openai" | "anthropic";
export type SessionState = "idle" | "connecting" | "live" | "reconnecting" | "error";
export type AnswerKind = "auto" | "manual" | "ask" | "action" | "intro";
export type QuickAction = "recap" | "followUps" | "factCheck";
export type TextSize = "small" | "medium" | "large";

export interface Settings {
  resume: string;
  rememberResume: boolean;
  intro: string;
  introSource: number;
  autoAnswer: boolean;
  model: string;
  turbo: boolean;
  alwaysOnTop: boolean;
  overlayOpacity: number;
  textSize: TextSize;
  onboarded: boolean;
  /** Language spoken on calls (a code from `Bootstrap.languages`). */
  callLanguage: string;
  /** Language for answers; "" means the language of the call. */
  answerLanguage: string;
  /** Save each call's transcript and review on this computer. */
  saveHistory: boolean;
  /** Delete saved calls after this many days; 0 keeps them until deleted. */
  keepDays: number;
  /** Ask Deepgram not to use call audio to train its models. */
  optOutOfTraining: boolean;
  /** Stop listening after 10 minutes with nobody speaking. */
  autoStop: boolean;
}

export interface LanguageOption {
  code: string;
  label: string;
}

export interface PastCall {
  id: string;
  title: string;
  preview: string;
  lines: number;
  hasReview: boolean;
}

export interface PendingQuestion {
  id: number;
  text: string;
}

export interface ModelOption {
  id: string;
  label: string;
  provider: AiProvider;
}

export interface Shortcuts {
  answer: string;
  toggle: string;
  /** Switch automatic / manual answering. */
  mode: string;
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
  languages: LanguageOption[];
  keepDaysChoices: number[];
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
  | { type: "autoAnswer"; on: boolean }
  | { type: "paused"; on: boolean }
  | { type: "pending"; questions: PendingQuestion[] }
  | { type: "contextCleared" }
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
