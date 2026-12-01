import type { Mode } from "../lib/types";

const MODES: Array<{ id: Mode; label: string; hint: string }> = [
  { id: "general", label: "Meeting", hint: "Clear, confident answers for everyday meetings" },
  { id: "sales", label: "Sales", hint: "Handle objections and move the deal forward" },
  { id: "support", label: "Support", hint: "Calm, step-by-step help for customers" },
  { id: "technical", label: "Technical", hint: "Precise answers with examples and numbers" },
];

export function ModePicker({ value, onChange }: { value: Mode; onChange: (m: Mode) => void }) {
  const current = MODES.find((m) => m.id === value) ?? MODES[0]!;
  return (
    <div className="modepicker">
      <div className="segmented" role="radiogroup" aria-label="Call type">
        {MODES.map((m) => (
          <button
            key={m.id}
            role="radio"
            aria-checked={m.id === value}
            className={m.id === value ? "on" : ""}
            onClick={() => onChange(m.id)}
          >
            {m.label}
          </button>
        ))}
      </div>
      <p className="mode-hint">{current.hint}</p>
    </div>
  );
}
