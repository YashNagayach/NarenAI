import { useEffect, useRef, useState } from "react";
import { backend, errorText } from "../lib/api";
import { useWindowKey } from "../lib/useWindowKey";
import type { Bootstrap, Settings, TextSize } from "../lib/types";
import { KeyField } from "./KeyField";
import { ResumeInput } from "./ResumeInput";
import { Trash, X } from "./icons";

function Toggle({ checked, onChange, label, hint }: { checked: boolean; onChange: (v: boolean) => void; label: string; hint?: string }) {
  return (
    <label className="toggle-row">
      <span>
        <span className="toggle-label">{label}</span>
        {hint && <span className="toggle-hint">{hint}</span>}
      </span>
      <input type="checkbox" role="switch" checked={checked} onChange={(e) => onChange(e.target.checked)} />
    </label>
  );
}

export function SettingsSheet({
  boot,
  onChange,
  onKeysChanged,
  onClose,
  onWarning,
}: {
  boot: Bootstrap;
  onChange: (s: Settings) => void;
  onKeysChanged: () => Promise<void>;
  onClose: () => void;
  onWarning: (m: string) => void;
}) {
  const [s, setS] = useState(boot.settings);
  // Auto/manual can also change from the top bar or the shortcut.
  useEffect(() => {
    setS((cur) => (cur.autoAnswer === boot.settings.autoAnswer ? cur : { ...cur, autoAnswer: boot.settings.autoAnswer }));
  }, [boot.settings.autoAnswer]);
  const timer = useRef<number | undefined>(undefined);
  const [deleteState, setDeleteState] = useState<"idle" | "confirm" | string>("idle");
  const deleteAll = async () => {
    if (deleteState !== "confirm") {
      setDeleteState("confirm");
      return;
    }
    try {
      const n = await backend.deleteAllCalls();
      setDeleteState(n === 1 ? "Deleted 1 call" : `Deleted ${n} calls`);
    } catch (e) {
      onWarning(errorText(e));
      setDeleteState("idle");
    }
  };
  const mod = boot.platform === "macos" ? "⌘" : "Ctrl+";
  const keepLabel = (d: number) => (d === 0 ? "Until I delete them" : d === 1 ? "1 day" : `${d} days`);
  const closeRef = useRef<HTMLButtonElement>(null);
  const keySaved = async (w: string | null) => {
    if (w) onWarning(w);
    await onKeysChanged();
  };

  useEffect(() => closeRef.current?.focus(), []);
  useWindowKey((e) => e.key === "Escape" && onClose());

  /** Apply immediately in the UI; persist after typing pauses. */
  const update = (patch: Partial<Settings>, immediate = false) => {
    const next = { ...s, ...patch };
    setS(next);
    window.clearTimeout(timer.current);
    if (immediate) onChange(next);
    else timer.current = window.setTimeout(() => onChange(next), 450);
  };

  return (
    <div className="sheet-backdrop" onClick={onClose}>
      <aside className="sheet" role="dialog" aria-modal="true" aria-label="Settings" onClick={(e) => e.stopPropagation()}>
        <header className="sheet-head">
          <h2>Settings</h2>
          <button ref={closeRef} className="icon" onClick={onClose} aria-label="Close settings">
            <X />
          </button>
        </header>

        <div className="sheet-body">
          <section>
            <h3>Your resume</h3>
            <p className="field-hint flush">Adding a different resume starts fresh: your intro is rewritten from the new one.</p>
            <ResumeInput
              value={s.resume}
              remember={s.rememberResume}
              onChange={(resume) => update({ resume })}
              onRememberChange={(rememberResume) => update({ rememberResume }, true)}
            />
          </section>

          <section>
            <h3>Answers</h3>
            <Toggle
              label="Answer automatically"
              hint={`When the other side finishes a question. Off (manual): press Answer now once they've finished, even after long pauses. Switch any time with the Auto/Manual button at the top or with ${boot.shortcuts.mode} anywhere.`}
              checked={s.autoAnswer}
              onChange={(autoAnswer) => update({ autoAnswer }, true)}
            />
            <label className="field">
              <span>OpenAI model</span>
              <select value={s.model} onChange={(e) => update({ model: e.target.value }, true)}>
                {boot.models
                  .filter((m) => m.provider === "openai")
                  .map((m) => (
                    <option key={m.id} value={m.id}>
                      {m.label}
                    </option>
                  ))}
              </select>
            </label>
            <Toggle
              label="Turbo"
              hint="Uses OpenAI's priority processing, so answers start and finish faster, especially when OpenAI is busy. Each answer costs about twice as much."
              checked={s.turbo}
              onChange={(turbo) => update({ turbo }, true)}
            />
          </section>

          <section>
            <h3>Language</h3>
            <label className="field">
              <span>Language spoken on calls</span>
              <select value={s.callLanguage} onChange={(e) => update({ callLanguage: e.target.value }, true)}>
                {boot.languages.map((l) => (
                  <option key={l.code} value={l.code}>
                    {l.label}
                  </option>
                ))}
              </select>
              <span className="field-hint">Used for transcription. Takes effect from your next call.</span>
            </label>
            <label className="field">
              <span>Answer in</span>
              <select value={s.answerLanguage} onChange={(e) => update({ answerLanguage: e.target.value }, true)}>
                <option value="">The language of the call</option>
                {boot.languages
                  .filter((l) => l.code !== "multi")
                  .map((l) => (
                    <option key={l.code} value={l.code}>
                      {l.label}
                    </option>
                  ))}
              </select>
            </label>
          </section>

          <section>
            <h3>Privacy</h3>
            <Toggle
              label="Save calls on this computer"
              hint="Keeps each call's transcript and review in Past calls. Off: nothing from a call is written to disk."
              checked={s.saveHistory}
              onChange={(saveHistory) => update({ saveHistory }, true)}
            />
            {s.saveHistory && (
              <label className="field">
                <span>Keep saved calls for</span>
                <select value={s.keepDays} onChange={(e) => update({ keepDays: Number(e.target.value) }, true)}>
                  {boot.keepDaysChoices.map((d) => (
                    <option key={d} value={d}>
                      {keepLabel(d)}
                    </option>
                  ))}
                </select>
                <span className="field-hint">Older calls are deleted automatically.</span>
              </label>
            )}
            <Toggle
              label="Don't let Deepgram train on my calls"
              hint="Opts out of Deepgram's model improvement program, so your audio is kept only as long as needed to transcribe it. Deepgram may charge a higher rate for opted-out audio."
              checked={s.optOutOfTraining}
              onChange={(optOutOfTraining) => update({ optOutOfTraining }, true)}
            />
            <Toggle
              label="Stop listening after 10 quiet minutes"
              hint="Ends the session if nobody speaks for 10 minutes, so NarenAI never keeps listening after a call."
              checked={s.autoStop}
              onChange={(autoStop) => update({ autoStop }, true)}
            />
            <button
              className={`ghost small danger-text ${deleteState === "confirm" ? "confirm" : ""}`}
              onClick={() => void deleteAll()}
              onBlur={() => deleteState === "confirm" && setDeleteState("idle")}
            >
              <Trash width={13} height={13} />
              {deleteState === "idle" ? "Delete all saved calls" : deleteState === "confirm" ? "Delete everything? Click again" : deleteState}
            </button>
          </section>

          <section>
            <h3>Appearance</h3>
            <label className="field">
              <span>
                Background opacity <b className="value">{Math.round(s.overlayOpacity * 100)}%</b>
              </span>
              <input
                type="range"
                min={30}
                max={100}
                step={1}
                value={Math.round(s.overlayOpacity * 100)}
                onChange={(e) => update({ overlayOpacity: Number(e.target.value) / 100 })}
                aria-label="Background opacity"
              />
            </label>
            <div className="field">
              <span>Text size</span>
              <div className="segmented" role="radiogroup" aria-label="Text size">
                {(
                  [
                    ["small", "Small"],
                    ["medium", "Medium"],
                    ["large", "Large"],
                  ] as Array<[TextSize, string]>
                ).map(([v, label]) => (
                  <button key={v} role="radio" aria-checked={s.textSize === v} className={s.textSize === v ? "on" : ""} onClick={() => update({ textSize: v }, true)}>
                    {label}
                  </button>
                ))}
              </div>
            </div>
            <Toggle label="Keep NarenAI on top" checked={s.alwaysOnTop} onChange={(alwaysOnTop) => update({ alwaysOnTop }, true)} />
          </section>

          <section>
            <h3>Shortcuts</h3>
            <dl className="shortcuts">
              <dt>Answer now</dt>
              <dd>
                <kbd>{boot.shortcuts.answer}</kbd>
              </dd>
              <dt>Show / hide NarenAI</dt>
              <dd>
                <kbd>{boot.shortcuts.toggle}</kbd>
              </dd>
              <dt>Auto / manual answers</dt>
              <dd>
                <kbd>{boot.shortcuts.mode}</kbd>
              </dd>
              <dt>During a call, in NarenAI: answer now</dt>
              <dd>
                <kbd>Tab</kbd>
              </dd>
              <dt>Ask NarenAI</dt>
              <dd>
                <kbd>{mod}Enter</kbd>
              </dd>
              <dt>Clear the conversation so far</dt>
              <dd>
                <kbd>{mod}R</kbd>
              </dd>
            </dl>
          </section>

          <section>
            <h3>API keys</h3>
            <div className="stack">
              <KeyField provider="deepgram" saved={boot.hasDeepgramKey} onSaved={keySaved} />
              <KeyField provider="openai" saved={boot.hasOpenaiKey} onSaved={keySaved} />
            </div>
          </section>

          <p className="fineprint">
            NarenAI has no account and no server of its own. During a call, audio goes straight from this computer to Deepgram for
            transcription (long silences and paused time are never sent) and text goes to OpenAI for answers, using your own keys. OpenAI
            is asked not to store answers. Keys stay in your system keychain; saved calls stay on this computer. NarenAI {boot.version}
          </p>
        </div>
      </aside>
    </div>
  );
}
