import { useCallback, useEffect, useReducer, useRef, useState } from "react";
import { backend, errorText, publishLevels } from "./lib/api";
import { initialState, reduce, type AppState } from "./lib/store";
import { toPlainText } from "./lib/markdown";
import type { Bootstrap, QuickAction, Settings } from "./lib/types";
import { AnswerCard, EarlierAnswers } from "./components/AnswerCard";
import { Markdown } from "./components/Markdown";
import { IntroCard } from "./components/IntroCard";
import { MIN_RESUME_WORDS, ResumeInput, wordCount } from "./components/ResumeInput";
import { Onboarding } from "./components/Onboarding";
import { SettingsSheet } from "./components/SettingsSheet";
import { TranscriptView } from "./components/TranscriptView";
import { Bolt, Check, Clock, Copy, Gear, Lines, Mic, MicOff, Minus, Pause, Pin, Play, Send, Spark, X } from "./components/icons";
import { HistorySheet } from "./components/HistorySheet";
import { useWindowKey } from "./lib/useWindowKey";
import { NeuralLoader } from "./components/NeuralLoader";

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
  const [historyOpen, setHistoryOpen] = useState(false);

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
        else if (ev.type === "autoAnswer")
          setBoot((b) => (b ? { ...b, settings: { ...b.settings, autoAnswer: ev.on } } : b));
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

  // Appearance: always dark; panel opacity and text size live on <html>.
  const opacity = boot?.settings.overlayOpacity;
  const textSize = boot?.settings.textSize;
  useEffect(() => {
    const root = document.documentElement;
    root.dataset.theme = "dark";
    root.dataset.size = textSize ?? "medium";
    root.style.setProperty("--panel-alpha", String(opacity ?? 0.6));
  }, [opacity, textSize]);

  if (loadError) return <div className="fatal">NarenAI couldn't start: {loadError}</div>;
  if (!boot) return <div className="boot" aria-busy />;

  const needsSetup =
    !boot.settings.onboarded || !boot.hasDeepgramKey || !boot.hasOpenaiKey;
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
        <Main state={state} boot={boot} onSettings={saveSettings} onRefresh={refresh} warn={warn} onHistory={() => setHistoryOpen(true)} />
      )}

      <button className="resize-grip" aria-label="Resize" title="Drag to resize" onMouseDown={() => void backend.startResize()} />
      {historyOpen && <HistorySheet boot={boot} onClose={() => setHistoryOpen(false)} onWarning={warn} />}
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
    state.session === "live" && state.paused
      ? `Paused · ${elapsed}`
      : state.session === "live"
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
        <span className="status" data-state={state.paused && state.session === "live" ? "paused" : state.session} title={state.sessionMessage ?? undefined}>
          <i />
          {label}
        </span>
      )}
      {showControls && (
        <button
          className={`mode-chip ${boot.settings.autoAnswer ? "auto" : "manual"}`}
          onClick={() => void backend.setAutoAnswer(!boot.settings.autoAnswer)}
          aria-pressed={boot.settings.autoAnswer}
          title={
            boot.settings.autoAnswer
              ? `Auto: answers appear when a question ends. Click for manual (${boot.shortcuts.mode})`
              : `Manual: press Answer now when they've finished. Click for auto (${boot.shortcuts.mode})`
          }
        >
          {boot.settings.autoAnswer ? "Auto" : "Manual"}
        </button>
      )}
      <span className="spacer" data-tauri-drag-region />
      {showControls && !live && (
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
  onHistory,
}: {
  state: AppState;
  boot: Bootstrap;
  onSettings: (s: Settings) => Promise<void>;
  onRefresh: () => Promise<void>;
  warn: (m: string) => void;
  onHistory: () => void;
}) {
  const active = state.session === "connecting" || state.session === "live" || state.session === "reconnecting";
  const ended = !active && state.endedAt !== null && state.turns.length > 0;

  // Esc stops a streaming answer anywhere in the app.
  useWindowKey((e) => {
    if (e.key === "Escape" && state.answers[0]?.status === "streaming") void backend.cancelAnswer();
  });

  if (active) return <LiveView state={state} boot={boot} warn={warn} />;
  if (ended) return <EndView state={state} warn={warn} onHistory={onHistory} />;
  return <IdleView state={state} boot={boot} onSettings={onSettings} onRefresh={onRefresh} warn={warn} onHistory={onHistory} />;
}

function IdleView({
  state,
  boot,
  onSettings,
  onRefresh,
  warn,
  onHistory,
}: {
  state: AppState;
  boot: Bootstrap;
  onSettings: (s: Settings) => Promise<void>;
  onRefresh: () => Promise<void>;
  warn: (m: string) => void;
  onHistory: () => void;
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
        <dt>Show / hide</dt>
        <dd>
          <kbd>{boot.shortcuts.toggle}</kbd>
        </dd>
        <dt>Auto / manual answers</dt>
        <dd>
          <kbd>{boot.shortcuts.mode}</kbd>
        </dd>
      </dl>
      <button className="ghost small history-link" onClick={onHistory}>
        <Clock width={13} height={13} /> Past calls
      </button>
      <p className="fineprint center">
        NarenAI never joins the call: no bot, no browser extension, no virtual audio driver. It's a normal window, so it shows up if you share your whole
        screen.
      </p>
    </main>
  );
}

const ACTIONS: Array<[QuickAction, string, string]> = [
  ["recap", "Recap", "A quick recap of the call so far"],
  ["followUps", "Questions to ask", "Smart questions you could ask them now"],
  ["factCheck", "Fact check", "Check recent claims, including yours"],
];

function isTyping(e: KeyboardEvent) {
  const el = e.target as HTMLElement | null;
  return !!el && (el.tagName === "INPUT" || el.tagName === "TEXTAREA" || el.tagName === "SELECT" || el.isContentEditable);
}

function LiveView({ state, boot, warn }: { state: AppState; boot: Bootstrap; warn: (m: string) => void }) {
  const [muted, setMuted] = useState(false);
  const [showTranscript, setShowTranscript] = useState(false);
  const [asking, setAsking] = useState(false);
  const [draft, setDraft] = useState("");
  const [thinkHarder, setThinkHarder] = useState(false);
  const askRef = useRef<HTMLInputElement>(null);
  const [latest, ...earlier] = state.answers;
  const call = useCallback((p: Promise<unknown>) => p.catch((e) => warn(errorText(e))), [warn]);
  const lastHeard = [...state.turns].reverse().find((t) => t.speaker === "them" && (t.text || t.interim));
  const manual = !boot.settings.autoAnswer;
  const paused = state.paused;
  const mod = boot.platform === "macos" ? "⌘" : "Ctrl+";

  const clear = useCallback(() => {
    void call(backend.clearContext());
  }, [call]);

  const submit = () => {
    const text = draft.trim();
    if (!text) return;
    void call(backend.ask(text, thinkHarder));
    setDraft("");
    setAsking(false);
  };

  // In-window keys: Tab answers, Cmd/Ctrl+Enter opens Ask, Cmd/Ctrl+R clears.
  useWindowKey((e) => {
    const primary = boot.platform === "macos" ? e.metaKey : e.ctrlKey;
    if (primary && e.key.toLowerCase() === "r") {
      e.preventDefault(); // never reload the app
      clear();
    } else if (primary && e.key === "Enter" && !e.shiftKey && !isTyping(e)) {
      e.preventDefault();
      setAsking(true);
    } else if (e.key === "Tab" && !e.shiftKey && !primary && !e.altKey && !isTyping(e) && !document.querySelector(".sheet")) {
      e.preventDefault();
      void call(backend.answerNow());
    }
  });

  useEffect(() => {
    if (asking) askRef.current?.focus();
  }, [asking]);

  return (
    <main className="live">
      <section className="answers">
        {latest ? (
          <AnswerCard key={latest.id} answer={latest} onStop={() => void backend.cancelAnswer()} />
        ) : (
          <div className="listening">
            <p className="listening-label">
              <i />
              {paused ? "Paused" : state.session === "live" ? "Listening" : "Connecting"}
            </p>
            {paused ? (
              <p className="field-hint center">Nothing is being captured. Press Resume to listen again.</p>
            ) : (
              manual && <p className="field-hint center">Manual: press Answer now once they've finished asking.</p>
            )}
          </div>
        )}
        <EarlierAnswers answers={earlier} />
      </section>

      {manual && state.pending.length > 0 && (
        <div className="chips pending" aria-label="Questions they asked">
          {state.pending.map((q) => (
            <button key={q.id} className="chip question" onClick={() => void call(backend.answerTurn(q.id))} title="Answer just this question">
              {q.text}
            </button>
          ))}
        </div>
      )}

      {showTranscript ? (
        <TranscriptView turns={state.turns} emptyHint="The conversation will appear here." />
      ) : (
        lastHeard && (
          <p className="last-heard" title="Last thing they said">
            {lastHeard.text}
            {lastHeard.interim && <span className="interim"> {lastHeard.interim}</span>}
          </p>
        )
      )}

      {asking ? (
        <form
          className="ask-bar"
          onSubmit={(e) => {
            e.preventDefault();
            submit();
          }}
        >
          <input
            ref={askRef}
            value={draft}
            onChange={(e) => setDraft(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "Escape") {
                e.stopPropagation();
                setAsking(false);
              }
            }}
            placeholder="Ask NarenAI anything…"
            aria-label="Ask NarenAI"
          />
          <button
            type="button"
            className={`icon ${thinkHarder ? "active" : ""}`}
            onClick={() => setThinkHarder(!thinkHarder)}
            aria-pressed={thinkHarder}
            title={thinkHarder ? "Think harder is on: slower, better for tricky or coding questions" : "Think harder (slower, better for tricky or coding questions)"}
            aria-label="Think harder"
          >
            <Bolt />
          </button>
          <button type="submit" className="icon send" disabled={!draft.trim()} aria-label="Ask">
            <Send />
          </button>
        </form>
      ) : (
        <div className="chips actions-row">
          {ACTIONS.map(([id, label, title]) => (
            <button key={id} className="chip" onClick={() => void call(backend.quickAction(id))} title={title}>
              {label}
            </button>
          ))}
          <button className="chip" onClick={() => setAsking(true)} title={`Type a question (${mod}Enter)`}>
            Ask…
          </button>
          <span className="spacer" />
          <button className="chip subtle" onClick={clear} title={`Forget the conversation so far; the call goes on (${mod}R)`}>
            Clear
          </button>
        </div>
      )}

      <footer className="dock">
        {manual ? (
          <>
            <button
              className="primary"
              onClick={() => void call(backend.answerNow())}
              title={`Answer everything they asked since you last spoke (${boot.shortcuts.answer} or Tab)`}
            >
              Answer now
            </button>
            <span className="spacer" />
          </>
        ) : (
          <>
            <span className="spacer" />
            <button
              className="icon"
              onClick={() => void call(backend.answerNow())}
              title={`Answer now (${boot.shortcuts.answer} or Tab)`}
              aria-label="Answer now"
            >
              <Spark />
            </button>
          </>
        )}
        <button
          className={`icon ${showTranscript ? "active" : ""}`}
          onClick={() => setShowTranscript(!showTranscript)}
          aria-pressed={showTranscript}
          title={showTranscript ? "Hide transcript" : "Show transcript"}
          aria-label="Transcript"
        >
          <Lines />
        </button>
        <button
          className={`icon ${paused ? "danger" : ""}`}
          onClick={() => void call(backend.setPaused(!paused))}
          aria-pressed={paused}
          title={paused ? "Resume listening" : "Pause listening to both sides (nothing is captured while paused)"}
          aria-label={paused ? "Resume listening" : "Pause listening"}
        >
          {paused ? <Play /> : <Pause />}
        </button>
        <button
          className={`icon ${muted ? "danger" : ""}`}
          onClick={() => {
            setMuted(!muted);
            void call(backend.setMuted(!muted));
          }}
          aria-pressed={muted}
          title={muted ? "Your mic is paused for NarenAI" : "Pause just your mic for NarenAI"}
          aria-label="Microphone"
        >
          {muted ? <MicOff /> : <Mic />}
        </button>
        <button className="ghost end" onClick={() => void call(backend.stopSession())} title="End the call">
          End
        </button>
      </footer>
    </main>
  );
}

function EndView({ state, warn, onHistory }: { state: AppState; warn: (m: string) => void; onHistory: () => void }) {
  const [copied, setCopied] = useState(false);
  const [exporting, setExporting] = useState(false);
  const [exportedTo, setExportedTo] = useState<string | null>(null);
  const exportDoc = async () => {
    setExporting(true);
    try {
      setExportedTo(await backend.exportReport(notes.text));
    } catch (e) {
      warn(errorText(e));
    } finally {
      setExporting(false);
    }
  };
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
            <p>Get a personal review: a summary, every question you were asked, what you did well and where you can improve. Uses one AI request.</p>
            <button className="primary" onClick={() => void backend.generateNotes().catch((e) => warn(errorText(e)))}>
              Generate Summary/Feedback
            </button>
          </div>
        )}
        {notes.status !== "idle" && (
          <>
            {notes.text ? <Markdown text={notes.text} streaming={notes.status === "streaming"} /> : <NeuralLoader height={80} label="Reviewing your call" />}
            {notes.status === "error" && <p className="field-error">{notes.error}</p>}
            {exportedTo && (
              <p className="field-hint" title={exportedTo}>
                Saved to your Downloads folder as a Word file. To open it in Google Docs, drag it into Google Drive (or in Google Docs: File → Open → Upload).
              </p>
            )}
            {notes.status === "done" && (
              <footer className="answer-foot report-actions">
                <button className="primary small" onClick={() => void exportDoc()} disabled={exporting}>
                  {exporting ? "Downloading…" : "Download now"}
                </button>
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

      <div className="end-actions">
        <button className="primary large start" onClick={() => void backend.startSession().catch((e) => warn(errorText(e)))}>
          <Mic /> Start a new call
        </button>
        <button
          className="ghost"
          onClick={() => void backend.startSession(true).catch((e) => warn(errorText(e)))}
          title="Keep listening with everything said so far, if the call carries on"
        >
          Continue this call
        </button>
        <button className="ghost" onClick={onHistory}>
          <Clock width={14} height={14} /> Past calls
        </button>
      </div>
    </main>
  );
}
