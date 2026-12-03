import { useEffect, useRef, useState } from "react";
import { defaultModel, hasAiKey, providerName, providerOf } from "../lib/providers";
import type { Bootstrap, Settings, TextSize, Theme } from "../lib/types";
import { KeyField } from "./KeyField";
import { ProviderPicker } from "./ProviderPicker";
import { ResumeInput } from "./ResumeInput";
import { X } from "./icons";

const LANGUAGES: Array<[string, string]> = [
  ["en", "English"],
  ["multi", "Multilingual (auto-detect)"],
  ["hi", "Hindi"],
  ["es", "Spanish"],
  ["fr", "French"],
  ["de", "German"],
  ["it", "Italian"],
  ["pt", "Portuguese"],
  ["nl", "Dutch"],
];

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

function Segmented<T extends string>({
  value,
  options,
  onChange,
  label,
}: {
  value: T;
  options: Array<[T, string]>;
  onChange: (v: T) => void;
  label: string;
}) {
  return (
    <div className="segmented" role="radiogroup" aria-label={label}>
      {options.map(([v, text]) => (
        <button key={v} role="radio" aria-checked={v === value} className={v === value ? "on" : ""} onClick={() => onChange(v)}>
          {text}
        </button>
      ))}
    </div>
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
  const timer = useRef<number | undefined>(undefined);
  const closeRef = useRef<HTMLButtonElement>(null);
  const ai = providerOf(s.model);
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
            <ResumeInput
              value={s.resume}
              remember={s.rememberResume}
              onChange={(resume) => update({ resume })}
              onRememberChange={(rememberResume) => update({ rememberResume }, true)}
            />
            <label className="field">
              <span>Role, company and other notes (optional)</span>
              <textarea
                rows={3}
                value={s.context}
                placeholder="e.g. Senior Android Engineer at Flipkart. Panel: engineering manager + tech lead."
                onChange={(e) => update({ context: e.target.value })}
              />
            </label>
          </section>

          <section>
            <h3>How answers sound</h3>
            <label className="field">
              <span>Answer style</span>
              <textarea rows={9} value={s.answerStyle} onChange={(e) => update({ answerStyle: e.target.value })} />
            </label>
            {s.answerStyle.trim() !== boot.defaultAnswerStyle.trim() && (
              <button className="link subtle" onClick={() => update({ answerStyle: boot.defaultAnswerStyle }, true)}>
                Reset to default style
              </button>
            )}
            <Toggle
              label="Answer automatically"
              hint="When the other side finishes a question. Off: press Answer now."
              checked={s.autoAnswer}
              onChange={(autoAnswer) => update({ autoAnswer }, true)}
            />
          </section>

          <section>
            <h3>Appearance</h3>
            <div className="field">
              <span>Theme</span>
              <Segmented<Theme>
                label="Theme"
                value={s.theme}
                options={[
                  ["dark", "Dark"],
                  ["light", "Light"],
                  ["system", "System"],
                ]}
                onChange={(theme) => update({ theme }, true)}
              />
            </div>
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
              <Segmented<TextSize>
                label="Text size"
                value={s.textSize}
                options={[
                  ["small", "Small"],
                  ["medium", "Medium"],
                  ["large", "Large"],
                ]}
                onChange={(textSize) => update({ textSize }, true)}
              />
            </div>
            <Toggle label="Keep NarenAI on top" checked={s.alwaysOnTop} onChange={(alwaysOnTop) => update({ alwaysOnTop }, true)} />
          </section>

          <section>
            <h3>Speech</h3>
            <label className="field">
              <span>Language</span>
              <select value={s.language} onChange={(e) => update({ language: e.target.value }, true)}>
                {LANGUAGES.map(([code, name]) => (
                  <option key={code} value={code}>
                    {name}
                  </option>
                ))}
              </select>
            </label>
            <label className="field">
              <span>Names and terms to spell correctly</span>
              <input value={s.keyTerms} placeholder="Comma-separated, e.g. Jetpack Compose, Hilt, Razorpay" onChange={(e) => update({ keyTerms: e.target.value })} />
            </label>
          </section>

          <section>
            <h3>AI for answers</h3>
            <ProviderPicker value={ai} onChange={(p) => p !== ai && update({ model: defaultModel(boot, p) }, true)} />
            {!hasAiKey(boot, ai) && <p className="field-error">Add your {providerName(ai)} key under API keys below to get answers.</p>}
            <label className="field" style={{ marginTop: 12 }}>
              <span>Model</span>
              <select value={s.model} onChange={(e) => update({ model: e.target.value }, true)}>
                {boot.models
                  .filter((m) => m.provider === ai)
                  .map((m) => (
                    <option key={m.id} value={m.id}>
                      {m.label}
                    </option>
                  ))}
              </select>
            </label>
            <Toggle
              label="Turbo"
              hint="Faster answers using the provider's fast mode. Costs about twice as much per answer."
              checked={s.turbo}
              onChange={(turbo) => update({ turbo }, true)}
            />
          </section>

          <section>
            <h3>Shortcuts</h3>
            <dl className="shortcuts">
              <dt>Answer now</dt>
              <dd>
                <kbd>{boot.shortcuts.answer}</kbd>
              </dd>
              <dt>Ask about screen</dt>
              <dd>
                <kbd>{boot.shortcuts.screen}</kbd>
              </dd>
              <dt>Show / hide NarenAI</dt>
              <dd>
                <kbd>{boot.shortcuts.toggle}</kbd>
              </dd>
            </dl>
          </section>

          <section>
            <h3>API keys</h3>
            <div className="stack">
              <KeyField provider="deepgram" saved={boot.hasDeepgramKey} onSaved={keySaved} />
              <KeyField key={ai} provider={ai} saved={hasAiKey(boot, ai)} onSaved={keySaved} />
            </div>
          </section>

          <p className="fineprint">
            During a call, audio streams to Deepgram for transcription and text goes to {providerName(ai)} for answers. Screenshots
            are only taken when you ask. Your resume is read on this computer; only its text is sent with each request.
            Transcripts and notes are saved on this computer. NarenAI {boot.version}
          </p>
        </div>
      </aside>
    </div>
  );
}
