import { useCallback, useEffect, useReducer, useRef, useState } from "react";
import { backend, errorText, publishLevels } from "./lib/api";
import { initialState, reduce, type AppState } from "./lib/store";
import { toPlainText } from "./lib/markdown";
import type { Bootstrap, Settings } from "./lib/types";
import { AnswerCard, EarlierAnswers } from "./components/AnswerCard";
import { Markdown } from "./components/Markdown";
import { Meter } from "./components/Meter";
import { ModePicker } from "./components/ModePicker";
import { Onboarding } from "./components/Onboarding";
import { SettingsSheet } from "./components/SettingsSheet";
import { TranscriptView } from "./components/TranscriptView";
import { Check, Copy, Gear, Mic, MicOff, Pin, Screen, Send, Spark, Stop, X } from "./components/icons";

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
      } catch (e) {
        warn(errorText(e));
      }
    },
    [boot, warn],
  );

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
        <Main state={state} boot={boot} onSettings={saveSettings} warn={warn} />
      )}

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
  warn,
}: {
  state: AppState;
  boot: Bootstrap;
  onSettings: (s: Settings) => Promise<void>;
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
  return <IdleView state={state} boot={boot} onSettings={onSettings} warn={warn} />;
}

function IdleView({
  state,
  boot,
  onSettings,
  warn,
}: {
  state: AppState;
  boot: Bootstrap;
  onSettings: (s: Settings) => Promise<void>;
  warn: (m: string) => void;
}) {
  const [starting, setStarting] = useState(false);
  const ctx = boot.settings.context.trim();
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
  return (
    <main className="idle">
      <div className="idle-card">
        <h1>Ready for your call</h1>
        <p className="lede">Start listening when your call begins. NarenAI suggests a reply whenever you're asked something.</p>
        <ModePicker value={boot.settings.mode} onChange={(mode) => void onSettings({ ...boot.settings, mode })} />
        <p className="context-line">
          {ctx ? (
            <>
              <b>Context:</b> {ctx.length > 90 ? ctx.slice(0, 90) + "…" : ctx}
            </>
          ) : (
            <>No context yet. Add a few lines about you in Settings for sharper answers.</>
          )}
        </p>
        <button className="primary large start" onClick={start} disabled={starting}>
          <Mic /> {starting ? "Starting…" : "Start listening"}
        </button>
        {state.session === "error" && state.sessionMessage && <p className="field-error center">{state.sessionMessage}</p>}
      </div>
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
      <p className="fineprint center">NarenAI is visible to you only on your screen and never joins the call. Let others know if you're transcribing.</p>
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
              Listening. When someone asks you something, a suggested reply appears here.
              {!boot.settings.autoAnswer && " Auto-suggest is off, so press Answer now."}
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
            <p>Turn the conversation into a summary, decisions and action items.</p>
            <button className="primary" onClick={() => void backend.generateNotes().catch((e) => warn(errorText(e)))}>
              Write notes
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
                  {copied ? "Copied" : "Copy notes"}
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
