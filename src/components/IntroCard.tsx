import { useCallback, useEffect, useRef, useState } from "react";
import { backend, errorText } from "../lib/api";
import type { Bootstrap } from "../lib/types";
import { Check, Copy } from "./icons";

/**
 * Your ready-made intro (under 100 words). It's written once from the resume
 * and shown instantly when someone asks "tell me about yourself".
 */
export function IntroCard({ boot, onChanged }: { boot: Bootstrap; onChanged: () => Promise<void> }) {
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [copied, setCopied] = useState(false);
  const started = useRef(false);
  const intro = boot.introFresh ? boot.settings.intro : "";
  const hasResume = boot.settings.resume.trim().length > 0;

  const write = useCallback(async () => {
    setBusy(true);
    setError(null);
    try {
      await backend.generateIntro();
      await onChanged();
    } catch (e) {
      setError(errorText(e));
    } finally {
      setBusy(false);
    }
  }, [onChanged]);

  // Write it automatically the first time a resume is there without an intro.
  useEffect(() => {
    if (hasResume && !boot.introFresh && !started.current) {
      started.current = true;
      void write();
    }
  }, [hasResume, boot.introFresh, write]);

  if (!hasResume) return null;

  const copy = async () => {
    try {
      await navigator.clipboard.writeText(intro);
      setCopied(true);
      setTimeout(() => setCopied(false), 1400);
    } catch {
      /* ignore */
    }
  };

  return (
    <section className="intro-card">
      <header>
        <span className="answer-kind">Your intro</span>
        <span className="field-hint">Shown instantly for "Tell me about yourself"</span>
      </header>
      {busy && !intro ? (
        <div className="thinking" aria-label="Writing your intro">
          <i />
          <i />
          <i />
        </div>
      ) : intro ? (
        <p className="intro-text">{intro}</p>
      ) : null}
      {error && <p className="field-error">{error}</p>}
      <footer className="answer-foot">
        <button
          className="ghost small"
          onClick={() => void write()}
          disabled={busy}
          title="Write a fresh 100-word intro from your resume. It's shown instantly when they say 'tell me about yourself'."
        >
          {busy ? "Writing…" : intro ? "Rewrite" : "Write my intro"}
        </button>
        <span className="spacer" />
        {intro && (
          <button className="ghost small" onClick={copy} title="Copy your intro">
            {copied ? <Check width={13} height={13} /> : <Copy width={13} height={13} />}
            {copied ? "Copied" : "Copy"}
          </button>
        )}
      </footer>
    </section>
  );
}
