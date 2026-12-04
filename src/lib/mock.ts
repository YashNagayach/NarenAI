// Scripted stand-in for the Rust backend, used when the UI runs in a normal
// browser (design work, screenshots, UI tests). Never used inside the app.
// URL params: ?demo=onboarding | idle | noresume | live | code | ended

import type { Backend } from "./api";
import type { Bootstrap, PastCall, Settings, Turn, UiEvent } from "./types";

const CODE_Q = "Can you write a program to identify even and odd numbers?";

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
  { at: 5600, speaker: "them", text: demoName() === "code" ? CODE_Q : "Can you explain the activity lifecycle in Android?" },
];

function demoName() {
  return new URLSearchParams(window.location.search).get("demo") ?? "idle";
}

const ANSWER =
  "So the lifecycle is basically how the system moves an activity through being created, visible, in focus and then torn down. onCreate is where we set up the UI and the ViewModel, onStart and onResume are when it's visible and interactive, and onPause and onStop are where we release things like the camera or location. Most bugs we've seen came from configuration changes, so we keep state in the ViewModel and SavedStateHandle and collect flows with repeatOnLifecycle, which keeps things from leaking or restarting.";

const CODE_ANSWER =
  "**Problem**: Read a number and print whether it's even or odd.\n\n" +
  "**Approach**: Every integer is either even or odd, and the remainder after dividing by 2 tells us which. So we read the number, take `n % 2`, and if it's zero the number is even, otherwise it's odd. This also works for negative numbers in Kotlin because a negative even number still leaves a remainder of zero, while a negative odd number leaves -1, which is still non-zero. The edge case worth handling is bad input, so we trim the line before converting it. It's a single check, so there's nothing to optimise here.\n\n" +
  "```kotlin\n" +
  "fun main() {\n" +
  "    // read the number from input\n" +
  "    val n = readln().trim().toInt()\n" +
  "    // no remainder when divided by 2 means even\n" +
  "    if (n % 2 == 0) {\n" +
  "        // print that it's even\n" +
  "        println(\"$n is even\")\n" +
  "    } else {\n" +
  "        // otherwise it's odd\n" +
  "        println(\"$n is odd\")\n" +
  "    }\n" +
  "}\n" +
  "```\n\n" +
  "**Complexity**: Time O(1), a single modulo check. Space O(1), one variable.";

const NOTES =
  "**Summary**\nYash, this was a technical round for a senior Android role, covering your background and Android fundamentals.\n\n" +
  "**Questions asked**\n1. Can you explain the activity lifecycle in Android?\n2. Can you write a program to identify even and odd numbers?\n\n" +
  "**What you did well**\n- Clear, confident opening and good rapport\n\n" +
  "**Where you can improve**\n- You didn't answer the lifecycle question yourself; mention onDestroy and process death explicitly\n\n" +
  "**Tips for next time**\n- Tie each concept to a bug you actually fixed\n- Keep answers under a minute";

const CALLS: PastCall[] = [
  {
    id: "2026-12-03 10-02-11.md",
    title: "Thursday 3 December 2026, 10:02",
    preview: "Can you explain the activity lifecycle in Android?",
    lines: 24,
    hasReview: true,
  },
  { id: "2026-11-28 16-40-02.md", title: "Saturday 28 November 2026, 16:40", preview: "How do you handle offline sync?", lines: 41, hasReview: false },
];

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
    intro: onboarding ? "" : INTRO,
    introSource: 1,
    autoAnswer: true,
    model: "gpt-6.1-terra",
    turbo: false,
    alwaysOnTop: true,
    overlayOpacity: 0.6,
    textSize: "medium",
    onboarded: !onboarding,
    saveHistory: true,
    keepDays: 30,
    optOutOfTraining: true,
    autoStop: true,
  };
  let calls = demo === "nocalls" ? [] : [...CALLS];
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

  function answer(kind: "auto" | "manual" | "ask", question: string) {
    const id = ++answerId;
    const t0 = performance.now();
    let first: number | null = null;
    emit({ type: "answerStart", id, kind, question, replaces: null });
    streamText(
      question === CODE_Q ? CODE_ANSWER : ANSWER,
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
        if (line.speaker === "them" && line.text.endsWith("?") && settings.autoAnswer) answer("auto", line.text);
      });
    }
  }

  let levelTimer: number | undefined;

  const start = async (continueCall = false) => {
    if (!continueCall) emit({ type: "transcriptCleared" });
    emit({ type: "status", state: "connecting", message: null });
    later(350, () => emit({ type: "status", state: "live", message: null }));
    levelTimer = window.setInterval(() => {
      const t = performance.now() / 300;
      emit({ type: "levels", them: 0.05 + 0.04 * Math.abs(Math.sin(t)), you: 0.02 * Math.abs(Math.cos(t * 1.7)) });
    }, 120);
    if (!continueCall) playScript(demo === "live" || demo === "ended" || demo === "code" || demo === "manual");
  };

  if (demo === "manual") settings.autoAnswer = false;
  if (demo === "live" || demo === "ended" || demo === "code" || demo === "manual") {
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
    version: "0.6.0",
    models: [
      { id: "gpt-6.1-terra", label: "GPT-6.1 Terra — fast, recommended for live calls", provider: "openai" },
      { id: "gpt-6-luna", label: "GPT-6 Luna — fastest, lowest cost", provider: "openai" },
      { id: "gpt-6.2-sol", label: "GPT-6.2 Sol — smarter, a little slower", provider: "openai" },
      { id: "gpt-6.2-astra", label: "GPT-6.2 Astra — most capable, slowest", provider: "openai" },
      { id: "claude-opus-5-5", label: "Claude Opus 5.5 — best answers", provider: "anthropic" },
      { id: "claude-sonnet-5-5", label: "Claude Sonnet 5.5 — balanced", provider: "anthropic" },
      { id: "claude-haiku-5-5", label: "Claude Haiku 5.5 — fastest, lowest cost", provider: "anthropic" },
    ],
    shortcuts: { answer: "⌘⇧↩", toggle: "⌘⇧Space", mode: "⌘⇧." },
    privacy: { enabled: false, affinity: "off", warning: null },
    keepDaysChoices: [1, 7, 30, 90, 0],
  };

  return {
    setPresentationPrivacy: async (enabled) => {
      base.privacy = { enabled, affinity: enabled ? "redactionOnly" : "off", warning: null };
      return base.privacy;
    },
    bootstrap: async () => ({
      ...base,
      settings,
      hasAnthropicKey: keys.anthropic,
      hasOpenaiKey: keys.openai,
      hasDeepgramKey: keys.deepgram,
      introFresh,
    }),
    saveSettings: async (s) => {
      if (s.resume !== settings.resume) introFresh = false;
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
    ask: async (text) => answer("ask", text),
    listCalls: async () => calls,
    readCall: async (id) => {
      const c = calls.find((x) => x.id === id);
      if (!c) throw "That call couldn't be found.";
      return `# Call — ${c.title}\n\n${c.hasReview ? `## Notes\n\n${NOTES}\n\n` : ""}## Transcript\n\nThem: ${c.preview}  \nYou: So basically we keep state in the ViewModel.  \n`;
    },
    deleteCall: async (id) => {
      calls = calls.filter((c) => c.id !== id);
    },
    deleteAllCalls: async () => {
      const n = calls.length;
      calls = [];
      return n;
    },
    cancelAnswer: async () => emit({ type: "answerCancelled", id: answerId }),
    setAutoAnswer: async (on) => {
      settings = { ...settings, autoAnswer: on };
      emit({ type: "autoAnswer", on });
      return settings;
    },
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
    exportReport: async () => {
      await new Promise((r) => setTimeout(r, 400));
      return "/Users/you/Downloads/NarenAI review 2026-12-04 10-02.docx";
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
