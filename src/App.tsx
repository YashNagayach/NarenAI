import { useCallback, useEffect, useReducer, useRef, useState } from "react";
import { backend, errorText, publishLevels } from "./lib/api";
import { initialState, reduce, type AppState } from "./lib/store";
import { toPlainText } from "./lib/markdown";
import type { Bootstrap, Settings } from "./lib/types";
import { AnswerCard, EarlierAnswers } from "./components/AnswerCard";
import { Markdown } from "./components/Markdown";
import { Meter } from "./components/Meter";
import { IntroCard } from "./components/IntroCard";
import { MIN_RESUME_WORDS, ResumeInput, wordCount } from "./components/ResumeInput";
import { Onboarding } from "./components/Onboarding";
import { SettingsSheet } from "./components/SettingsSheet";
import { TranscriptView } from "./components/TranscriptView";
import { Check, Copy, Gear, Mic, MicOff, Minus, Pin, Screen, Send, Spark, Stop, X } from "./components/icons";

const reducer = (s: AppState, a: Parameters<typeof reduce>[1]) => reduce(s, a);

function useElapsed(since: number | null, until: number | null) {
  const [now, setNow] = useState(Date.now());
  useEffect(() => {
    if (!since || until) return;
    const t = window.setInterval(() => setNow(Date.now()), 1000);
    return () => window.clearInterval(t);
  }, [since, until]);
  if (!since) return "0:00";
  const secs = Math.max(0, Math.floor(((until ?? now) - since) / 1000));
  const m = Math.floor(secs / 60);
  return `${m}:${String(secs % 60).padStart(2, "0")}`;
}

export default function App() {
  const [boot, setBoot] = useState<Bootstrap | null>(null);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [state, dispatch] = useReducer(reducer, initialState);
  const [settingsOpen, setSettingsOpen] = useState(false);

  const refresh = useCallback(async () => {
    try {
      setBoot(await backend.bootstrap());
    } catch (e) {
      setLoadError(errorText(e));
    }
  }, []);

  useEffect(() => {
    void refresh();
    // Subscription resolves asynchronously; if we unmount first, unsubscribe
    // as soon as it arrives so events are never delivered twice.
    let off: (() => void) | undefined;
    let disposed = false;
    void backend
      .onEvent((ev) => {
        if (ev.type === "levels") publishLevels(ev.them, ev.you);
        else dispatch(ev);
      })
      .then((u) => {
        if (disposed) u();
        else off = u;
      });
    return () => {
      disposed = true;
      off?.();
    };
  }, [refresh]);

  const warn = useCallback((message: string) => dispatch({ type: "localNotice", level: "warn", message }), []);

  const saveSettings = useCallback(
    async (s: Settings) => {
      try {
        const saved = await backend.saveSettings(s);
        setBoot((b) => (b ? { ...b, settings: saved } : b));
        if (boot && saved.alwaysOnTop !== boot.settings.alwaysOnTop) await backend.setAlwaysOnTop(saved.alwaysOnTop);
        setBoot(await backend.bootstrap());
      } catch (e) {
        warn(errorText(e));
      }
    },
    [boot, warn],
  );

  // Appearance: theme, panel opacity and text size live on <html>.
  const theme = boot?.settings.theme;
  const opacity = boot?.settings.overlayOpacity;
  const textSize = boot?.settings.textSize;
  useEffect(() => {
    if (!theme) return;
    const root = document.documentElement;
    const media = window.matchMedia("(prefers-color-scheme: dark)");
    const apply = () => {
      root.dataset.theme = theme === "system" ? (media.matches ? "dark" : "light") : theme;
    };
    apply();
    root.dataset.size = textSize ?? "medium";
    root.style.setProperty("--panel-alpha", String(opacity ?? 0.82));
    media.addEventListener("change", apply);
    return () => media.removeEventListener("change", apply);
  }, [theme, opacity, textSize]);

  if (loadError) return <div className="fatal">NarenAI couldn't start: {loadError}</div>;
  if (!boot) return <div className="boot" aria-busy />;

  const needsSetup =
    !boot.settings.onboarded || !boot.hasDeepgramKey || !(boot.hasOpenaiKey || boot.hasAnthropicKey);
  const mac = boot.platform === "macos";

  return (
    <div className={`app ${mac ? "mac" : ""}`}>
      <TopBar
        state={state}
        boot={boot}
        showControls={!needsSetup}
        onSettings={() => setSettingsOpen(true)}
        onTogglePin={() => void saveSettings({ ...boot.settings, alwaysOnTop: !boot.settings.alwaysOnTop })}
      />
      <Notices state={state} onDismiss={(id) => dispatch({ type: "dismissNotice", id })} />

      {needsSetup ? (
        <Onboarding boot={boot} onKeysChanged={refresh} onDone={saveSettings} onWarning={warn} />
      ) : (
        <Main state={state} boot={boot} onSettings={saveSettings} onRefresh={refresh} warn={warn} />
      )}

      <button className="resize-grip" aria-label="Resize" title="Drag to resize" onMouseDown={() => void backend.startResize()} />
      {settingsOpen && (
        <SettingsSheet
          boot={boot}
          onChange={(s) => void saveSettings(s)}
          onKeysChanged={refresh}
          onClose={() => setSettingsOpen(false)}
          onWarning={warn}
        />
      )}
    </div>
  );
}

function TopBar({
  state,
  boot,
  showControls,
  onSettings,
  onTogglePin,
}: {
  state: AppState;
  boot: Bootstrap;
  showControls: boolean;
  onSettings: () => void;
  onTogglePin: () => void;
}) {
  const live = state.session === "live" || state.session === "reconnecting" || state.session === "connecting";
  const elapsed = useElapsed(state.startedAt, live ? null : state.endedAt);
  const label =
    state.session === "live"
      ? elapsed
      : state.session === "connecting"
        ? "Connecting"
        : state.session === "reconnecting"
          ? "Reconnecting"
          : "Ready";
  return (
    <header className="topbar" data-tauri-drag-region>
      <span className="brand" data-tauri-drag-region>
        <img src="/logo.svg" alt="" width={18} height={18} />
        NarenAI
      </span>
      {showControls && (
        <span className="status" data-state={state.session} title={state.sessionMessage ?? undefined}>
          <i />
          {label}
        </span>
      )}
      <span className="spacer" data-tauri-drag-region />
      {showControls && (
        <>
          <button
            className={`icon ${boot.settings.alwaysOnTop ? "active" : ""}`}
            onClick={onTogglePin}
            aria-pressed={boot.settings.alwaysOnTop}
            title={boot.settings.alwaysOnTop ? "Keeping NarenAI on top" : "Keep NarenAI on top"}
          >
            <Pin />
          </button>
          <button className="icon" onClick={onSettings} title="Settings" aria-label="Settings">
            <Gear />
          </button>
        </>
      )}
      <button className="icon" onClick={() => void backend.minimize()} title="Minimize" aria-label="Minimize">
        <Minus />
      </button>
      <button className="icon close" onClick={() => void backend.close()} title="Close NarenAI" aria-label="Close NarenAI">
        <X />
      </button>
    </header>
  );
}

function Notices({ state, onDismiss }: { state: AppState; onDismiss: (id: number) => void }) {
  useEffect(() => {
    if (state.notices.length === 0) return;
    const last = state.notices[state.notices.length - 1]!;
    const t = window.setTimeout(() => onDismiss(last.id), last.level === "info" ? 4000 : 9000);
    return () => window.clearTimeout(t);
  }, [state.notices, onDismiss]);
  if (state.notices.length === 0) return null;
  return (
    <div className="notices" role="status">
      {state.notices.map((n) => (
        <div key={n.id} className={`notice ${n.level}`}>
          <span>{n.message}</span>
          <button className="icon small" onClick={() => onDismiss(n.id)} aria-label="Dismiss">
            <X width={14} height={14} />
          </button>
        </div>
      ))}
    </div>
  );
}

function Main({
  state,
  boot,
  onSettings,
  onRefresh,
  warn,
}: {
  state: AppState;
  boot: Bootstrap;
  onSettings: (s: Settings) => Promise<void>;
  onRefresh: () => Promise<void>;
  warn: (m: string) => void;
}) {
  const active = state.session === "connecting" || state.session === "live" || state.session === "reconnecting";
  const ended = !active && state.endedAt !== null && state.turns.length > 0;

  // Esc stops a streaming answer anywhere in the app.
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape" && state.answers[0]?.status === "streaming") void backend.cancelAnswer();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [state.answers]);

  if (active) return <LiveView state={state} boot={boot} warn={warn} />;
  if (ended) return <EndView state={state} warn={warn} />;
  return <IdleView state={state} boot={boot} onSettings={onSettings} onRefresh={onRefresh} warn={warn} />;
}

function IdleView({
  state,
  boot,
  onSettings,
  onRefresh,
  warn,
}: {
  state: AppState;
  boot: Bootstrap;
  onSettings: (s: Settings) => Promise<void>;
  onRefresh: () => Promise<void>;
  warn: (m: string) => void;
}) {
  const [starting, setStarting] = useState(false);
  const [draft, setDraft] = useState(boot.settings.resume);
  const [remember, setRemember] = useState(boot.settings.rememberResume);
  const resume = boot.settings.resume.trim();
  const start = async () => {
    setStarting(true);
    try {
      await backend.startSession();
    } catch (e) {
      warn(errorText(e));
    } finally {
      setStarting(false);
    }
  };

  if (!resume) {
    // Resume is required (e.g. "remember" was off and NarenAI was reopened).
    return (
      <main className="idle">
        <div className="idle-card">
          <h1>Add your resume for this call</h1>
          <p className="lede">Answers about your projects and experience, and your intro, come from it.</p>
          <ResumeInput value={draft} remember={remember} onChange={setDraft} onRememberChange={setRemember} />
          <button
            className="primary large"
            disabled={wordCount(draft) < MIN_RESUME_WORDS}
            onClick={() => void onSettings({ ...boot.settings, resume: draft, rememberResume: remember })}
          >
            Use this resume
          </button>
        </div>
      </main>
    );
  }

  return (
    <main className="idle">
      <div className="idle-card">
        <h1>Ready for your call</h1>
        <p className="lede">Press start when the call begins. NarenAI answers each question as soon as it's asked.</p>
        <p className="context-line">
          <b>Resume:</b> {wordCount(resume)} words{boot.settings.rememberResume ? "" : " · just for now"}
          {boot.settings.context.trim() && (
            <>
              {" · "}
              {boot.settings.context.trim().slice(0, 60)}
              {boot.settings.context.trim().length > 60 ? "…" : ""}
            </>
          )}
        </p>
        <button className="primary large start" onClick={start} disabled={starting}>
          <Mic /> {starting ? "Starting…" : "Start listening"}
        </button>
        {state.session === "error" && state.sessionMessage && <p className="field-error center">{state.sessionMessage}</p>}
      </div>
      <IntroCard boot={boot} onChanged={onRefresh} />
      <dl className="shortcuts compact">
        <dt>Answer now</dt>
        <dd>
          <kbd>{boot.shortcuts.answer}</kbd>
        </dd>
        <dt>Ask about screen</dt>
        <dd>
          <kbd>{boot.shortcuts.screen}</kbd>
        </dd>
        <dt>Show / hide</dt>
        <dd>
          <kbd>{boot.shortcuts.toggle}</kbd>
        </dd>
      </dl>
      <p className="fineprint center">
        NarenAI never joins the call, but it's a normal window: it shows up if you share your whole screen.
      </p>
    </main>
  );
}

function LiveView({ state, boot, warn }: { state: AppState; boot: Bootstrap; warn: (m: string) => void }) {
  const [muted, setMuted] = useState(false);
  const [text, setText] = useState("");
  const [withScreen, setWithScreen] = useState(false);
  const input = useRef<HTMLInputElement>(null);
  const [latest, ...earlier] = state.answers;

  const call = (p: Promise<void>) => p.catch((e) => warn(errorText(e)));
  const submit = () => {
    if (!text.trim()) return;
    void call(backend.ask(text, withScreen));
    setText("");
  };

  return (
    <main className="live">
      <div className="hearing">
        <Meter source="them" label="Them" />
        <Meter source="you" label="You" />
        {state.session === "reconnecting" && <span className="hearing-note">Reconnecting, still listening…</span>}
      </div>

      <section className="answers">
        {latest ? (
          <AnswerCard answer={latest} onStop={() => void backend.cancelAnswer()} />
        ) : (
          <div className="answer placeholder">
            <Spark />
            <p>
              Listening. When they finish a question, your answer appears here.
              {!boot.settings.autoAnswer && " Automatic answers are off, so press Answer now."}
            </p>
          </div>
        )}
        <EarlierAnswers answers={earlier} />
      </section>

      <TranscriptView turns={state.turns} emptyHint="The conversation will appear here as people speak." />

      <footer className="dock">
        <form
          className="ask"
          onSubmit={(e) => {
            e.preventDefault();
            submit();
          }}
        >
          <input
            ref={input}
            value={text}
            onChange={(e) => setText(e.target.value)}
            placeholder={withScreen ? "Ask about your screen…" : "Ask NarenAI anything…"}
            aria-label="Ask NarenAI"
          />
          <button
            type="button"
            className={`icon ${withScreen ? "active" : ""}`}
            onClick={() => setWithScreen(!withScreen)}
            aria-pressed={withScreen}
            title={withScreen ? "Your screen will be included" : "Include your screen"}
          >
            <Screen />
          </button>
          <button className="icon send" disabled={!text.trim()} aria-label="Send">
            <Send />
          </button>
        </form>
        <div className="actions">
          <button className="primary" onClick={() => void call(backend.answerNow())} title={`Answer the last question (${boot.shortcuts.answer})`}>
            <Spark /> Answer now
          </button>
          <button className="ghost" onClick={() => void call(backend.explainScreen())} title={`Ask about your screen (${boot.shortcuts.screen})`}>
            <Screen /> <span className="opt-label">Screen</span>
          </button>
          <span className="spacer" />
          <button
            className={`icon ${muted ? "danger" : ""}`}
            onClick={() => {
              setMuted(!muted);
              void call(backend.setMuted(!muted));
            }}
            aria-pressed={muted}
            title={muted ? "Your mic is paused for NarenAI" : "Pause your mic for NarenAI"}
          >
            {muted ? <MicOff /> : <Mic />}
          </button>
          <button className="ghost danger-text" onClick={() => void call(backend.stopSession())} title="End and keep the transcript">
            <Stop /> End
          </button>
        </div>
      </footer>
    </main>
  );
}

function EndView({ state, warn }: { state: AppState; warn: (m: string) => void }) {
  const [copied, setCopied] = useState(false);
  const minutes = state.startedAt && state.endedAt ? Math.max(1, Math.round((state.endedAt - state.startedAt) / 60000)) : null;
  const notes = state.notes;
  const copy = async () => {
    try {
      await navigator.clipboard.writeText(toPlainText(notes.text));
      setCopied(true);
      setTimeout(() => setCopied(false), 1400);
    } catch {
      /* ignore */
    }
  };
  return (
    <main className="ended">
      <div className="ended-head">
        <h1>Call ended</h1>
        <p className="lede">
          {minutes ? `${minutes} min · ` : ""}
          {state.turns.length} {state.turns.length === 1 ? "line" : "lines"} transcribed
          {state.answers.length ? ` · ${state.answers.length} ${state.answers.length === 1 ? "suggestion" : "suggestions"}` : ""}
        </p>
      </div>

      <section className="notes-card">
        {notes.status === "idle" && (
          <div className="notes-empty">
            <p>Get a summary of the call, the questions asked, and honest feedback on your answers: what went well and what to improve. Uses one AI request.</p>
            <button className="primary" onClick={() => void backend.generateNotes().catch((e) => warn(errorText(e)))}>
              Summary &amp; feedback
            </button>
          </div>
        )}
        {notes.status !== "idle" && (
          <>
            {notes.text ? <Markdown text={notes.text} streaming={notes.status === "streaming"} /> : <div className="thinking"><i /><i /><i /></div>}
            {notes.status === "error" && <p className="field-error">{notes.error}</p>}
            {notes.status === "done" && (
              <footer className="answer-foot">
                {notes.savedTo && <span className="saved-to" title={notes.savedTo}>Saved on this computer</span>}
                <span className="spacer" />
                <button className="ghost small" onClick={copy}>
                  {copied ? <Check width={13} height={13} /> : <Copy width={13} height={13} />}
                  {copied ? "Copied" : "Copy"}
                </button>
              </footer>
            )}
          </>
        )}
      </section>

      <details className="earlier">
        <summary>Transcript</summary>
        <TranscriptView turns={state.turns} emptyHint="" />
      </details>

      <button className="primary large start" onClick={() => void backend.startSession().catch((e) => warn(errorText(e)))}>
        <Mic /> Start a new call
      </button>
    </main>
  );
}
