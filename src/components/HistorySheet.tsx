import { useCallback, useEffect, useRef, useState } from "react";
import { backend, errorText } from "../lib/api";
import { parseCall } from "../lib/history";
import { useWindowKey } from "../lib/useWindowKey";
import { toPlainText } from "../lib/markdown";
import type { Bootstrap, PastCall } from "../lib/types";
import { Markdown } from "./Markdown";
import { Check, Copy, Trash, X } from "./icons";

function keepText(days: number) {
  return days === 0 ? "until you delete them" : days === 1 ? "for 1 day" : `for ${days} days`;
}

/** Calls saved on this computer: read, copy, download or delete them. */
export function HistorySheet({ boot, onClose, onWarning }: { boot: Bootstrap; onClose: () => void; onWarning: (m: string) => void }) {
  const [calls, setCalls] = useState<PastCall[] | null>(null);
  const [open, setOpen] = useState<PastCall | null>(null);
  const [confirmAll, setConfirmAll] = useState(false);
  const closeRef = useRef<HTMLButtonElement>(null);

  const load = useCallback(async () => {
    try {
      setCalls(await backend.listCalls());
    } catch (e) {
      onWarning(errorText(e));
      setCalls([]);
    }
  }, [onWarning]);

  useEffect(() => {
    void load();
    closeRef.current?.focus();
  }, [load]);
  useWindowKey((e) => {
    if (e.key !== "Escape") return;
    if (open) setOpen(null);
    else onClose();
  });

  const deleteAll = async () => {
    if (!confirmAll) {
      setConfirmAll(true);
      return;
    }
    try {
      await backend.deleteAllCalls();
      setConfirmAll(false);
      await load();
    } catch (e) {
      onWarning(errorText(e));
    }
  };

  return (
    <div className="sheet-backdrop" onClick={onClose}>
      <aside className="sheet" role="dialog" aria-modal="true" aria-label="Past calls" onClick={(e) => e.stopPropagation()}>
        <header className="sheet-head">
          <h2>{open ? open.title : "Past calls"}</h2>
          <span className="spacer" />
          {open && (
            <button className="ghost small" onClick={() => setOpen(null)} title="Back to the list of calls">
              All calls
            </button>
          )}
          <button ref={closeRef} className="icon" onClick={onClose} aria-label="Close past calls" title="Close (Esc)">
            <X />
          </button>
        </header>

        <div className="sheet-body">
          {open ? (
            <CallDetail
              call={open}
              onDeleted={async () => {
                setOpen(null);
                await load();
              }}
              onWarning={onWarning}
            />
          ) : (
            <>
              <p className="field-hint flush">
                {boot.settings.saveHistory
                  ? `Saved only on this computer and kept ${keepText(boot.settings.keepDays)}. Change this in Settings → Privacy.`
                  : "Saving calls is off, so new calls aren't kept. Turn it on in Settings → Privacy."}
              </p>
              {calls === null ? null : calls.length === 0 ? (
                <p className="history-empty">No saved calls.</p>
              ) : (
                <ul className="history-list">
                  {calls.map((c) => (
                    <li key={c.id}>
                      <button className="history-item" onClick={() => setOpen(c)} title="Open this call">
                        <span className="history-title">
                          {c.title}
                          {c.hasReview && <span className="badge">Review</span>}
                        </span>
                        <span className="history-preview">{c.preview || `${c.lines} lines`}</span>
                      </button>
                    </li>
                  ))}
                </ul>
              )}
              {calls && calls.length > 0 && (
                <button
                  className={`ghost small danger-text ${confirmAll ? "confirm" : ""}`}
                  onClick={() => void deleteAll()}
                  onBlur={() => setConfirmAll(false)}
                  title="Delete every saved call from this computer (asks you to confirm)"
                >
                  <Trash width={13} height={13} />
                  {confirmAll ? `Delete all ${calls.length}? Click again` : "Delete all saved calls"}
                </button>
              )}
            </>
          )}
        </div>
      </aside>
    </div>
  );
}

function CallDetail({ call, onDeleted, onWarning }: { call: PastCall; onDeleted: () => Promise<void>; onWarning: (m: string) => void }) {
  const [file, setFile] = useState<string | null>(null);
  const [copied, setCopied] = useState<"review" | "transcript" | null>(null);
  const [confirm, setConfirm] = useState(false);
  const [saved, setSaved] = useState(false);

  useEffect(() => {
    backend
      .readCall(call.id)
      .then(setFile)
      .catch((e) => onWarning(errorText(e)));
  }, [call.id, onWarning]);

  if (file === null) return null;
  const { review, transcript } = parseCall(file);

  const copy = async (what: "review" | "transcript") => {
    try {
      await navigator.clipboard.writeText(what === "review" ? toPlainText(review) : transcript.join("\n"));
      setCopied(what);
      setTimeout(() => setCopied(null), 1400);
    } catch {
      /* clipboard unavailable */
    }
  };
  const remove = async () => {
    if (!confirm) {
      setConfirm(true);
      return;
    }
    try {
      await backend.deleteCall(call.id);
      await onDeleted();
    } catch (e) {
      onWarning(errorText(e));
    }
  };

  return (
    <div className="call-detail">
      {review ? (
        <section>
          <h3>Review</h3>
          <Markdown text={review} />
          <div className="answer-foot">
            <button
              className="primary small"
              title="Save the review as a Word file in your Downloads folder"
              onClick={() =>
                void backend
                  .exportReport(review)
                  .then(() => setSaved(true))
                  .catch((e) => onWarning(errorText(e)))
              }
            >
              {saved ? "Saved to Downloads" : "Download now"}
            </button>
            <button className="ghost small" onClick={() => void copy("review")} title="Copy the review as plain text">
              {copied === "review" ? <Check width={13} height={13} /> : <Copy width={13} height={13} />}
              {copied === "review" ? "Copied" : "Copy"}
            </button>
          </div>
        </section>
      ) : null}
      <section>
        <h3>Transcript</h3>
        <ul className="history-transcript">
          {transcript.map((line, i) => {
            const [who, ...rest] = line.split(": ");
            return (
              <li key={i}>
                <b>{who}</b> {rest.join(": ")}
              </li>
            );
          })}
        </ul>
        <div className="answer-foot">
          <button className="ghost small" onClick={() => void copy("transcript")} title="Copy the whole transcript">
            {copied === "transcript" ? <Check width={13} height={13} /> : <Copy width={13} height={13} />}
            {copied === "transcript" ? "Copied" : "Copy transcript"}
          </button>
          <span className="spacer" />
          <button
            className={`ghost small danger-text ${confirm ? "confirm" : ""}`}
            onClick={() => void remove()}
            onBlur={() => setConfirm(false)}
            title="Delete this call from this computer (asks you to confirm)"
          >
            <Trash width={13} height={13} />
            {confirm ? "Delete? Click again" : "Delete this call"}
          </button>
        </div>
      </section>
    </div>
  );
}
