import { useEffect, useRef } from "react";
import { onLevels } from "../lib/api";

/** Five-bar level meter, driven outside React state for zero re-renders. */
export function Meter({ source, label }: { source: "them" | "you"; label: string }) {
  const ref = useRef<HTMLSpanElement>(null);
  useEffect(
    () =>
      onLevels((them, you) => {
        const el = ref.current;
        if (!el) return;
        const rms = source === "them" ? them : you;
        // Speech RMS sits around 0.02–0.2; map log-ish onto 0–5 bars.
        const db = 20 * Math.log10(Math.max(rms, 1e-5));
        const bars = Math.max(0, Math.min(5, Math.round((db + 50) / 7)));
        el.dataset.level = String(bars);
      }),
    [source],
  );
  return (
    <span className="meter" title={`${label} audio level`}>
      <span className="meter-label">{label}</span>
      <span className="meter-bars" ref={ref} data-level="0" aria-hidden>
        <i />
        <i />
        <i />
        <i />
        <i />
      </span>
    </span>
  );
}
