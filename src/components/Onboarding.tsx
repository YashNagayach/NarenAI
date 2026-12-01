import { useState } from "react";
import { defaultModel, hasAiKey, providerOf } from "../lib/providers";
import type { AiProvider, Bootstrap, Settings } from "../lib/types";
import { KeyField } from "./KeyField";
import { ModePicker } from "./ModePicker";
import { ProviderPicker } from "./ProviderPicker";
import { Bolt, Mic, Notes } from "./icons";

export function Onboarding({
  boot,
  onKeysChanged,
  onDone,
  onWarning,
}: {
  boot: Bootstrap;
  onKeysChanged: () => Promise<void>;
  onDone: (s: Settings) => Promise<void>;
  onWarning: (msg: string) => void;
}) {
  const [step, setStep] = useState(0);
  const [draft, setDraft] = useState<Settings>(boot.settings);
  const ai: AiProvider = providerOf(draft.model);
  const hasKeys = boot.hasDeepgramKey && hasAiKey(boot, ai);
  const chooseAi = (p: AiProvider) => {
    if (p !== ai) setDraft({ ...draft, model: defaultModel(boot, p) });
  };
  const [saving, setSaving] = useState(false);

  const keySaved = async (warning: string | null) => {
    if (warning) onWarning(warning);
    await onKeysChanged();
  };

  return (
    <main className="onboarding">
      <div className="steps" aria-label={`Step ${step + 1} of 3`}>
        {[0, 1, 2].map((i) => (
          <span key={i} className={i === step ? "on" : i < step ? "done" : ""} />
        ))}
      </div>

      {step === 0 && (
        <section className="ob-step">
          <img className="ob-logo" src="/logo.svg" alt="" width={56} height={56} />
          <h1>Never get caught without an answer</h1>
          <p className="lede">
            NarenAI listens to both sides of your call and shows you what to say the moment you're asked something.
          </p>
          <ul className="features">
            <li>
              <Mic /> <span><b>Hears both sides.</b> Your mic and the call audio, with no bot joining the meeting.</span>
            </li>
            <li>
              <Bolt /> <span><b>Answers in about a second.</b> Suggestions start streaming as soon as they're asked.</span>
            </li>
            <li>
              <Notes /> <span><b>Notes when you're done.</b> Summary, decisions and action items in one click.</span>
            </li>
          </ul>
          <button className="primary large" onClick={() => setStep(1)}>
            Get started
          </button>
          <p className="fineprint">
            Audio goes to Deepgram for transcription and text to your chosen AI (OpenAI or Anthropic) for answers. Transcripts stay on this computer.
          </p>
        </section>
      )}

      {step === 1 && (
        <section className="ob-step">
          <h1>Connect your AI</h1>
          <p className="lede">NarenAI uses your own API keys, so you pay providers directly and nothing is resold. You need two: one for transcription and one for answers.</p>
          <div className="stack">
            <KeyField provider="deepgram" saved={boot.hasDeepgramKey} onSaved={keySaved} />
            <div className="field ob-ai">
              <span>Who should write your answers?</span>
              <ProviderPicker value={ai} onChange={chooseAi} />
            </div>
            <KeyField key={ai} provider={ai} saved={hasAiKey(boot, ai)} onSaved={keySaved} />
          </div>
          <div className="ob-actions">
            <button className="ghost" onClick={() => setStep(0)}>
              Back
            </button>
            <button className="primary" disabled={!hasKeys} onClick={() => setStep(2)}>
              Continue
            </button>
          </div>
        </section>
      )}

      {step === 2 && (
        <section className="ob-step">
          <h1>Help NarenAI sound like you</h1>
          <p className="lede">Optional, but answers get much better when NarenAI knows who you are.</p>
          <label className="field">
            <span>About you and this call</span>
            <textarea
              rows={5}
              placeholder={"e.g. I'm Sam, an account executive at Northwind. Our product is an analytics platform; pricing is per seat. Today I'm meeting Contoso about expanding."}
              value={draft.context}
              onChange={(e) => setDraft({ ...draft, context: e.target.value })}
            />
          </label>
          <label className="field">
            <span>Names and terms to spell correctly</span>
            <input
              placeholder="Northwind, Contoso, Kubernetes"
              value={draft.keyTerms}
              onChange={(e) => setDraft({ ...draft, keyTerms: e.target.value })}
            />
          </label>
          <div className="field">
            <span>What kind of calls?</span>
            <ModePicker value={draft.mode} onChange={(mode) => setDraft({ ...draft, mode })} />
          </div>
          <div className="ob-actions">
            <button className="ghost" onClick={() => setStep(1)}>
              Back
            </button>
            <button
              className="primary"
              disabled={saving}
              onClick={async () => {
                setSaving(true);
                try {
                  await onDone({ ...draft, onboarded: true });
                } finally {
                  setSaving(false);
                }
              }}
            >
              Finish setup
            </button>
          </div>
        </section>
      )}
    </main>
  );
}
