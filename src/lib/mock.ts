// Scripted stand-in for the Rust backend, used when the UI runs in a normal
// browser (design work, screenshots, UI tests). Never used inside the app.
// URL params: ?demo=onboarding | idle | noresume | live | ended

import type { Backend } from "./api";
import type { Bootstrap, Settings, Turn, UiEvent } from "./types";

const DEFAULT_STYLE =
  "Answer as me, a professional in a real interview, speaking naturally.\n- Sound like a real Indian professional talking, not an AI tool and not a textbook.\n- One single paragraph, under 100 words.";

const RESUME = `Yash Nagayach — Senior Android Engineer
6 years building consumer Android apps in Kotlin, Jetpack Compose, Coroutines, Hilt.
Payments app (2M users): led migration to Compose and modular architecture, cut crash rate by 48%.
EatWise: nutrition tracking app, offline-first with Room and WorkManager.
Mentored 4 engineers; set up CI with GitHub Actions and Firebase Test Lab.`;

const INTRO =
  "Hi, I'm Yash, a senior Android engineer with around six years of experience building consumer apps in Kotlin. Most recently I led our payments app, which has about two million users, through a move to Jetpack Compose and a modular architecture, and we brought the crash rate down by almost half. I enjoy owning features end to end, from architecture to release, and mentoring juniors. Now I'm looking for a role where I can work on product at scale and keep growing as a technical lead.";

const SCRIPT: Array<{ at: number; speaker: "them" | "you"; text: string }> = [
  { at: 600, speaker: "them", text: "Great, thanks for joining. I went through your resume." },
  { at: 3200, speaker: "you", text: "Thanks for having me, happy to walk through anything." },
  { at: 5600, speaker: "them", text: "Can you explain the activity lifecycle in Android?" },
];

const ANSWER =
  "So basically the activity lifecycle is how Android manages an activity as the user moves around. onCreate is where I set up the UI and ViewModel, onStart and onResume are when it becomes visible and interactive, and onPause and onStop are where I pause things like location or camera. Honestly, in our payments app most bugs came from configuration changes, so I keep state in the ViewModel and SavedStateHandle and collect flows with repeatOnLifecycle, so nothing leaks or restarts unnecessarily.";

const NOTES =
  "**Summary**\nA technical round for a senior Android role, covering your background and Android fundamentals.\n\n" +
  "**Questions asked**\n- Can you explain the activity lifecycle in Android?\n\n" +
  "**What went well**\n- Clear, confident opening and good rapport\n\n" +
  "**What to improve**\n- You didn't answer the lifecycle question yourself; mention onDestroy and process death explicitly\n\n" +
  "**Tips for next time**\n- Tie each concept to a bug you actually fixed\n- Keep answers under a minute";

export function createMockBackend(): Backend {
  const params = new URLSearchParams(window.location.search);
  const demo = params.get("demo") ?? "idle";
  const listeners = new Set<(ev: UiEvent) => void>();
  const emit = (ev: UiEvent) => listeners.forEach((l) => l(ev));
  const timers: number[] = [];
  let turnId = 0;
  let answerId = 0;
  const onboarding = demo === "onboarding";

  let settings: Settings = {
    resume: onboarding || demo === "noresume" ? "" : RESUME,
    rememberResume: true,
    context: onboarding ? "" : "Senior Android Engineer at Flipkart",
    answerStyle: DEFAULT_STYLE,
    intro: onboarding ? "" : INTRO,
    introSource: 1,
    keyTerms: "Jetpack Compose, Hilt",
    autoAnswer: true,
    language: "en",
    model: "gpt-6.1-terra",
    turbo: false,
    alwaysOnTop: true,
    overlayOpacity: 0.82,
    textSize: "medium",
    theme: "dark",
    onboarded: !onboarding,
  };
  let introFresh = !onboarding && demo !== "noresume";
  const keys = { deepgram: !onboarding, openai: !onboarding, anthropic: false };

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
    emit({ type: "answerStart", id, kind, question, replaces: null });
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
    playScript(demo === "live" || demo === "ended");
  };

  if (demo === "live" || demo === "ended") {
    window.setTimeout(() => {
      void start().then(() => {
        if (demo === "ended") {
          later(600, () => {
            window.clearInterval(levelTimer);
            emit({ type: "status", state: "idle", message: null });
          });
        }
      });
    }, 50);
  }

  const base: Omit<Bootstrap, "settings" | "hasAnthropicKey" | "hasOpenaiKey" | "hasDeepgramKey" | "introFresh"> = {
    live: false,
    platform: navigator.platform.toLowerCase().includes("mac") ? "macos" : "windows",
    version: "0.2.0",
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
    defaultAnswerStyle: DEFAULT_STYLE,
  };

  return {
    bootstrap: async () => ({
      ...base,
      settings,
      hasAnthropicKey: keys.anthropic,
      hasOpenaiKey: keys.openai,
      hasDeepgramKey: keys.deepgram,
      introFresh,
    }),
    saveSettings: async (s) => {
      if (s.resume !== settings.resume || s.answerStyle !== settings.answerStyle) introFresh = false;
      settings = s;
      return s;
    },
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
        () => emit({ type: "notesDone", savedTo: "~/Library/Application Support/app.narenai.desktop/sessions/2026-12-03 10-02-11.md" }),
        demo === "ended" ? 0 : 300,
      );
    },
    setAlwaysOnTop: async () => {},
    importResume: async (name, bytes) => {
      await new Promise((r) => setTimeout(r, 300));
      if (name.endsWith(".txt") || name.endsWith(".md")) return new TextDecoder().decode(bytes);
      return RESUME;
    },
    generateIntro: async () => {
      await new Promise((r) => setTimeout(r, 900));
      settings = { ...settings, intro: INTRO };
      introFresh = true;
      return INTRO;
    },
    minimize: async () => {},
    close: async () => {},
    startResize: async () => {},
    onEvent: async (cb) => {
      listeners.add(cb);
      return () => listeners.delete(cb);
    },
  };
}
