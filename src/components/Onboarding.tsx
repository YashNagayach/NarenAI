import { useState } from "react";
import type { Bootstrap, Settings } from "../lib/types";
import { KeyField } from "./KeyField";
import { MIN_RESUME_WORDS, ResumeInput, wordCount } from "./ResumeInput";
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
  const hasKeys = boot.hasDeepgramKey && boot.hasOpenaiKey;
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
          <button className="primary large" onClick={() => setStep(1)} title="Set up NarenAI: connect your keys, then add your resume">
            Get started
          </button>
          <p className="fineprint">
            Audio goes to Deepgram for transcription and text to OpenAI for answers. Transcripts stay on this computer.
          </p>
        </section>
      )}

      {step === 1 && (
        <section className="ob-step">
          <h1>Connect your AI</h1>
          <p className="lede">NarenAI uses your own API keys, so you pay providers directly and nothing is resold. You need two: one for transcription and one for answers.</p>
          <div className="stack">
            <KeyField provider="deepgram" saved={boot.hasDeepgramKey} onSaved={keySaved} />
            <KeyField provider="openai" saved={boot.hasOpenaiKey} onSaved={keySaved} />
          </div>
          <div className="ob-actions">
            <button className="ghost" onClick={() => setStep(0)} title="Go back">
              Back
            </button>
            <button className="primary" disabled={!hasKeys} onClick={() => setStep(2)} title="Next: add your resume">
              Continue
            </button>
          </div>
        </section>
      )}

      {step === 2 && (
        <section className="ob-step">
          <h1>Add your resume</h1>
          <p className="lede">
            Answers about your projects and experience come from your resume, and NarenAI writes your intro from it.
          </p>
          <ResumeInput
            value={draft.resume}
            remember={draft.rememberResume}
            onChange={(resume) => setDraft({ ...draft, resume })}
            onRememberChange={(rememberResume) => setDraft({ ...draft, rememberResume })}
          />
          <div className="ob-actions">
            <button className="ghost" onClick={() => setStep(1)} title="Go back to your API keys">
              Back
            </button>
            <button
              className="primary"
              title="Save your resume and finish setup"
              disabled={saving || wordCount(draft.resume) < MIN_RESUME_WORDS}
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
