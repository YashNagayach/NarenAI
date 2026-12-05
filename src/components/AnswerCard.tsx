import { useState } from "react";
import type { Answer } from "../lib/store";
import { toPlainText } from "../lib/markdown";
import { useSmoothText } from "../lib/useSmoothText";
import { Markdown } from "./Markdown";
import { Check, Copy, Stop } from "./icons";

function seconds(ms: number) {
  return ms < 1000 ? `${(ms / 1000).toFixed(2)}s` : `${(ms / 1000).toFixed(1)}s`;
}

/**
 * The current answer: the question in small type, the answer large and white,
 * revealed smoothly. No box around it, so the panel stays see-through.
 * Render with key={answer.id} so each answer animates from the start.
 */
export function AnswerCard({ answer, onStop }: { answer: Answer; onStop: () => void }) {
  const [copied, setCopied] = useState(false);
  // Animate answers that are still arriving when shown (and the instant intro).
  const [animate] = useState(answer.status === "streaming" || answer.kind === "intro");
  const streaming = answer.status === "streaming";
  const text = useSmoothText(answer.text, animate, !streaming);
  const waiting = streaming && answer.text.length === 0;

  const copy = async () => {
    try {
      await navigator.clipboard.writeText(toPlainText(answer.text));
      setCopied(true);
      setTimeout(() => setCopied(false), 1400);
    } catch {
      /* clipboard unavailable */
    }
  };

  return (
    <article className={`answer ${answer.status}`} aria-live="polite" aria-busy={streaming}>
      <p className="answer-q">{answer.kind === "intro" ? "Your intro" : answer.question}</p>

      {waiting ? (
        <div className="thinking" aria-label="Thinking">
          <i />
          <i />
          <i />
        </div>
      ) : (
        <Markdown text={text} streaming={streaming || text.length < answer.text.length} animate={animate} />
      )}

      {answer.status === "error" && <p className="answer-error">{answer.error}</p>}

      <footer className="answer-foot">
        {answer.status === "done" && answer.firstWordMs != null && (
          <span className="latency" title={`Complete in ${seconds(answer.totalMs ?? 0)}`}>
            {answer.kind === "intro" ? "Instant" : seconds(answer.firstWordMs)}
          </span>
        )}
        <span className="spacer" />
        {streaming ? (
          <button className="ghost small" onClick={onStop} title="Stop (Esc)">
            <Stop width={12} height={12} /> Stop
          </button>
        ) : (
          answer.text && (
            <button className="ghost small" onClick={copy} title="Copy this answer">
              {copied ? <Check width={12} height={12} /> : <Copy width={12} height={12} />}
              {copied ? "Copied" : "Copy"}
            </button>
          )
        )}
      </footer>
    </article>
  );
}

export function EarlierAnswers({ answers }: { answers: Answer[] }) {
  const [open, setOpen] = useState<number | null>(null);
  if (answers.length === 0) return null;
  return (
    <details className="earlier">
      <summary title="Show the earlier answers from this call">Previous answers ({answers.length})</summary>
      <ul>
        {answers.map((a) => (
          <li key={a.id}>
            <button
              className="earlier-item"
              title={open === a.id ? "Hide this answer" : "Show this answer"}
              onClick={() => setOpen(open === a.id ? null : a.id)} aria-expanded={open === a.id}>
              <span className="earlier-q">{a.kind === "intro" ? "Your intro" : a.question}</span>
            </button>
            {open === a.id && (
              <div className="earlier-body">
                <Markdown text={a.text || a.error || ""} />
              </div>
            )}
          </li>
        ))}
      </ul>
    </details>
  );
}
