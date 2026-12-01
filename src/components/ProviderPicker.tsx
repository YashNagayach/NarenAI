import { AI_PROVIDERS } from "../lib/providers";
import type { AiProvider } from "../lib/types";

/** Choose which AI writes the answers. Only that provider's key is needed. */
export function ProviderPicker({ value, onChange }: { value: AiProvider; onChange: (p: AiProvider) => void }) {
  return (
    <div className="segmented two" role="radiogroup" aria-label="AI provider">
      {AI_PROVIDERS.map((p) => (
        <button key={p.id} role="radio" aria-checked={p.id === value} className={p.id === value ? "on" : ""} onClick={() => onChange(p.id)}>
          {p.name} <span className="seg-sub">{p.blurb}</span>
        </button>
      ))}
    </div>
  );
}
