import { useRef, useState } from "react";
import { backend, errorText } from "../lib/api";

export function wordCount(s: string): number {
  return s.trim() ? s.trim().split(/\s+/).length : 0;
}

/** At least this many words before NarenAI treats the resume as usable. */
export const MIN_RESUME_WORDS = 30;

/**
 * Upload (PDF / Word / text) or paste a resume, plus the "remember" choice.
 * Text is extracted on this computer; the file itself isn't kept.
 */
export function ResumeInput({
  value,
  remember,
  onChange,
  onRememberChange,
  rows = 7,
}: {
  value: string;
  remember: boolean;
  onChange: (text: string) => void;
  onRememberChange: (remember: boolean) => void;
  rows?: number;
}) {
  const fileRef = useRef<HTMLInputElement>(null);
  const [busy, setBusy] = useState(false);
  const [status, setStatus] = useState<{ ok: boolean; text: string } | null>(null);
  const words = wordCount(value);

  const onFile = async (file: File | undefined) => {
    if (!file) return;
    setBusy(true);
    setStatus(null);
    try {
      const bytes = new Uint8Array(await file.arrayBuffer());
      const text = await backend.importResume(file.name, bytes);
      onChange(text);
      setStatus({ ok: true, text: `Imported ${file.name}` });
    } catch (e) {
      setStatus({ ok: false, text: errorText(e) });
    } finally {
      setBusy(false);
      if (fileRef.current) fileRef.current.value = "";
    }
  };

  return (
    <div className="resume-input">
      <div className="resume-actions">
        <button
          type="button"
          className="primary small"
          onClick={() => fileRef.current?.click()}
          disabled={busy}
          title="Choose a PDF, Word (.docx) or text file. It's read on this computer."
        >
          {busy ? "Reading…" : value ? "Upload a different file" : "Upload resume"}
        </button>
        <span className="field-hint">PDF, Word (.docx) or text, or paste below</span>
        <input
          ref={fileRef}
          type="file"
          accept=".pdf,.docx,.txt,.md,application/pdf,application/vnd.openxmlformats-officedocument.wordprocessingml.document,text/plain"
          hidden
          onChange={(e) => void onFile(e.target.files?.[0])}
        />
      </div>
      <textarea
        rows={rows}
        value={value}
        placeholder="…or paste your resume text here"
        onChange={(e) => onChange(e.target.value)}
        aria-label="Resume text"
      />
      <div className="resume-meta">
        {status ? (
          <span className={status.ok ? "ok-text" : "field-error inline"}>{status.text}</span>
        ) : (
          <span className={words > 0 && words < MIN_RESUME_WORDS ? "field-error inline" : "field-hint"}>
            {words === 0 ? "Required before your first call" : words < MIN_RESUME_WORDS ? "That looks too short for a resume" : `${words} words`}
          </span>
        )}
      </div>
      <label className="toggle-row" title="Keep your resume saved on this computer for future calls">
        <span>
          <span className="toggle-label">Remember my resume for future calls</span>
          <span className="toggle-hint">Off: you'll be asked for it again next time you open NarenAI.</span>
        </span>
        <input type="checkbox" role="switch" checked={remember} onChange={(e) => onRememberChange(e.target.checked)} />
      </label>
    </div>
  );
}
