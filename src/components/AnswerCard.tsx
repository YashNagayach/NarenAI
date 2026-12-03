import { useState } from "react";
import type { Answer } from "../lib/store";
import { toPlainText } from "../lib/markdown";
import { Markdown } from "./Markdown";
import { Bolt, Check, Copy, Stop } from "./icons";

const KIND_LABEL: Record<Answer["kind"], string> = {
  auto: "Suggested reply",
  manual: "Suggested reply",
  ask: "Answer",
  screen: "About your screen",
  intro: "Your intro",
};

function seconds(ms: number) {
  return ms < 1000 ? `${(ms / 1000).toFixed(2)} s` : `${(ms / 1000).toFixed(1)} s`;
}

export function AnswerCard({ answer, onStop }: { answer: Answer; onStop: () => void }) {
  const [copied, setCopied] = useState(false);
  const streaming = answer.status === "streaming";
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
      <header className="answer-head">
        <span className="answer-kind">{KIND_LABEL[answer.kind]}</span>
        {answer.kind !== "screen" && <q className="answer-q">{answer.question}</q>}
      </header>

      {waiting ? (
        <div className="thinking" aria-label="Thinking">
          <i />
          <i />
          <i />
        </div>
      ) : (
        <Markdown text={answer.text} streaming={streaming} />
      )}

      {answer.status === "error" && <p className="answer-error">{answer.error}</p>}
      {answer.status === "cancelled" && answer.text.length > 0 && <p className="answer-muted">Stopped</p>}

      <footer className="answer-foot">
        {answer.status === "done" && answer.firstWordMs != null && (
          <span className="latency" title={`Complete in ${seconds(answer.totalMs ?? 0)}${answer.cached ? " · context cached" : ""}`}>
            <Bolt width={12} height={12} /> First words in {seconds(answer.firstWordMs)}
          </span>
        )}
        <span className="spacer" />
        {streaming ? (
          <button className="ghost small" onClick={onStop} title="Stop (Esc)">
            <Stop width={13} height={13} /> Stop
          </button>
        ) : (
          answer.text && (
            <button className="ghost small" onClick={copy}>
              {copied ? <Check width={13} height={13} /> : <Copy width={13} height={13} />}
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
      <summary>Earlier suggestions ({answers.length})</summary>
      <ul>
        {answers.map((a) => (
          <li key={a.id}>
            <button className="earlier-item" onClick={() => setOpen(open === a.id ? null : a.id)} aria-expanded={open === a.id}>
              <span className="earlier-q">{a.kind === "screen" ? "About your screen" : a.question}</span>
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
