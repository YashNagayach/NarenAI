import { useEffect, useRef, useState } from "react";
import type { Bootstrap, Settings, TextSize } from "../lib/types";
import { KeyField } from "./KeyField";
import { ResumeInput } from "./ResumeInput";
import { X } from "./icons";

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
  const closeRef = useRef<HTMLButtonElement>(null);
  const keySaved = async (w: string | null) => {
    if (w) onWarning(w);
    await onKeysChanged();
  };

  useEffect(() => closeRef.current?.focus(), []);
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => e.key === "Escape" && onClose();
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [onClose]);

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
              hint={`When the other side finishes a question. Off (manual): press Answer now once they've finished, even after long pauses. You can also switch with the Auto/Manual button at the top or ${boot.shortcuts.mode}.`}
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
            During a call, audio is sent to Deepgram for transcription (long silences are skipped) and text goes to OpenAI for answers.
            Your resume is read on this computer; only its text is sent with each request. Transcripts and reviews are saved on this
            computer. NarenAI {boot.version}
          </p>
        </div>
      </aside>
    </div>
  );
}
