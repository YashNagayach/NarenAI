// Scripted stand-in for the Rust backend, used when the UI runs in a normal
// browser (design work, screenshots, UI tests). Never used inside the app.
// URL params: ?demo=onboarding | idle | live | ended

import type { Backend } from "./api";
import type { Bootstrap, Settings, Turn, UiEvent } from "./types";

const SCRIPT: Array<{ at: number; speaker: "them" | "you"; text: string }> = [
  { at: 600, speaker: "them", text: "Thanks for making time today. I looked through the proposal last night." },
  { at: 3200, speaker: "you", text: "Great, happy to walk through anything that needs more detail." },
  { at: 5600, speaker: "them", text: "How does your pricing work if we roll this out to three more teams next quarter?" },
];

const ANSWER =
  "Pricing scales per active seat, so adding three teams just adds their seats, with **no new platform fee**.\n\n" +
  "- Volume discount starts at [seat threshold] seats\n" +
  "- You can add teams mid-term and we prorate\n" +
  "- I can send a side-by-side quote for the three-team rollout today";

const NOTES =
  "**Summary**\nReviewed the proposal and discussed expanding to three more teams next quarter. Pricing questions focused on per-seat scaling.\n\n" +
  "**Key points**\n- Pricing is per active seat with no new platform fee\n- Mid-term additions are prorated\n\n" +
  "**Action items**\n- You: send a side-by-side quote for the three-team rollout\n\n" +
  "**Open questions**\n- Exact seat threshold for the volume discount";

export function createMockBackend(): Backend {
  const params = new URLSearchParams(window.location.search);
  const demo = params.get("demo") ?? "idle";
  const listeners = new Set<(ev: UiEvent) => void>();
  const emit = (ev: UiEvent) => listeners.forEach((l) => l(ev));
  const timers: number[] = [];
  let turnId = 0;
  let answerId = 0;

  let settings: Settings = {
    context:
      demo === "onboarding"
        ? ""
        : "I'm Sam, account executive at Northwind. Selling our analytics platform to Contoso. Current deal: 40 seats.",
    keyTerms: "Northwind, Contoso",
    mode: "sales",
    answerLength: "short",
    autoAnswer: true,
    language: "en",
    model: "gpt-6.1-terra",
    turbo: false,
    alwaysOnTop: true,
    onboarded: demo !== "onboarding",
  };
  const keys = { deepgram: demo !== "onboarding", openai: demo !== "onboarding", anthropic: false };

  const later = (ms: number, f: () => void) => timers.push(window.setTimeout(f, ms));

  function streamText(text: string, onDelta: (t: string) => void, done: () => void, startDelay = 450) {
    const words = text.split(/(?<=\s)/);
    let i = 0;
    const step = () => {
      if (i >= words.length) return done();
      onDelta(words[i++]!);
      later(28, step);
    };
    later(startDelay, step);
  }

  function answer(kind: "auto" | "manual" | "ask" | "screen", question: string) {
    const id = ++answerId;
    const t0 = performance.now();
    let first: number | null = null;
    emit({ type: "answerStart", id, kind, question });
    streamText(
      ANSWER,
      (t) => {
        if (first === null) first = Math.round(performance.now() - t0);
        emit({ type: "answerDelta", id, text: t });
      },
      () => emit({ type: "answerDone", id, firstWordMs: first, totalMs: Math.round(performance.now() - t0), cached: true }),
    );
  }

  function playScript(fast = false) {
    for (const line of SCRIPT) {
      const id = ++turnId;
      const at = fast ? 0 : line.at;
      const words = line.text.split(" ");
      const half = words.slice(0, Math.ceil(words.length / 2)).join(" ");
      const turn: Turn = { id, speaker: line.speaker, text: "", interim: half, open: true, start: at / 1000 };
      later(at, () => emit({ type: "turn", turn }));
      later(at + (fast ? 0 : 700), () => {
        emit({ type: "turn", turn: { ...turn, text: line.text, interim: "", open: false } });
        if (line.speaker === "them" && line.text.endsWith("?")) answer("auto", line.text);
      });
    }
  }

  let levelTimer: number | undefined;

  const start = async () => {
    emit({ type: "transcriptCleared" });
    emit({ type: "status", state: "connecting", message: null });
    later(350, () => emit({ type: "status", state: "live", message: null }));
    levelTimer = window.setInterval(() => {
      const t = performance.now() / 300;
      emit({ type: "levels", them: 0.05 + 0.04 * Math.abs(Math.sin(t)), you: 0.02 * Math.abs(Math.cos(t * 1.7)) });
    }, 120);
    playScript(demo === "live");
  };

  if (demo === "live" || demo === "ended") {
    window.setTimeout(() => {
      void start().then(() => {
        if (demo === "ended") {
          later(200, () => {
            window.clearInterval(levelTimer);
            emit({ type: "status", state: "idle", message: null });
          });
        }
      });
    }, 50);
  }

  const bootstrap: Bootstrap = {
    settings,
    hasAnthropicKey: keys.anthropic,
    hasOpenaiKey: keys.openai,
    hasDeepgramKey: keys.deepgram,
    live: false,
    platform: navigator.platform.toLowerCase().includes("mac") ? "macos" : "windows",
    version: "0.1.0",
    models: [
      { id: "gpt-6.1-terra", label: "GPT-6.1 Terra — fast, recommended for live calls", provider: "openai" },
      { id: "gpt-6-luna", label: "GPT-6 Luna — fastest, lowest cost", provider: "openai" },
      { id: "gpt-6.2-sol", label: "GPT-6.2 Sol — smarter, a little slower", provider: "openai" },
      { id: "gpt-6.2-astra", label: "GPT-6.2 Astra — most capable, slowest", provider: "openai" },
      { id: "claude-opus-5-5", label: "Claude Opus 5.5 — best answers", provider: "anthropic" },
      { id: "claude-sonnet-5-5", label: "Claude Sonnet 5.5 — balanced", provider: "anthropic" },
      { id: "claude-haiku-5-5", label: "Claude Haiku 5.5 — fastest, lowest cost", provider: "anthropic" },
    ],
    shortcuts: { answer: "⌘⇧↩", screen: "⌥⌘↩", toggle: "⌘⇧Space" },
  };

  return {
    bootstrap: async () => ({
      ...bootstrap,
      settings,
      hasAnthropicKey: keys.anthropic,
      hasOpenaiKey: keys.openai,
      hasDeepgramKey: keys.deepgram,
    }),
    saveSettings: async (s) => (settings = s),
    saveKey: async (p, key) => {
      await new Promise((r) => setTimeout(r, 500));
      if (key.trim().length < 8) throw "That key wasn't accepted. Copy it again from the provider's console.";
      keys[p] = true;
      return null;
    },
    startSession: start,
    stopSession: async () => {
      window.clearInterval(levelTimer);
      emit({ type: "status", state: "idle", message: null });
    },
    answerNow: async () => answer("manual", SCRIPT[2]!.text),
    explainScreen: async () => answer("screen", "What's on my screen"),
    ask: async (text) => answer("ask", text),
    cancelAnswer: async () => emit({ type: "answerCancelled", id: answerId }),
    setMuted: async () => {},
    generateNotes: async () => {
      emit({ type: "notesStart" });
      streamText(
        NOTES,
        (t) => emit({ type: "notesDelta", text: t }),
        () => emit({ type: "notesDone", savedTo: "~/Library/Application Support/app.narenai.desktop/sessions/2026-12-01 10-02-11.md" }),
        demo === "ended" ? 0 : 300,
      );
    },
    setAlwaysOnTop: async () => {},
    onEvent: async (cb) => {
      listeners.add(cb);
      return () => listeners.delete(cb);
    },
  };
}
