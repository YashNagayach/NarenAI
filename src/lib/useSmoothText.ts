import { useEffect, useRef, useState } from "react";

/** Characters to reveal this frame: close any gap in ~6 frames, at least 2/frame. */
export function revealStep(behind: number): number {
  return behind <= 0 ? 0 : Math.min(behind, Math.max(2, Math.ceil(behind / 6)));
}

/**
 * Network text arrives in bursts. This reveals it at a steady, quick pace that
 * speeds up the further behind it is (never slower than the source), so the
 * answer flows smoothly instead of jumping. The animation loop stops once the
 * text is complete and fully shown.
 *
 * Mount a fresh component per answer (key by id): the hook only handles growth.
 */
export function useSmoothText(target: string, animate: boolean, complete: boolean): string {
  const [shown, setShown] = useState(() => (animate ? "" : target));
  const pos = useRef(animate ? 0 : target.length);
  const targetRef = useRef(target);
  const completeRef = useRef(complete);
  targetRef.current = target;
  completeRef.current = complete;
  const [running, setRunning] = useState(animate);

  // New text after the loop stopped (e.g. it finished early): run again.
  useEffect(() => {
    if (animate && !running && pos.current < target.length) setRunning(true);
  }, [animate, running, target]);

  useEffect(() => {
    if (!running) return;
    let raf = 0;
    const step = () => {
      const t = targetRef.current;
      const n = revealStep(t.length - pos.current);
      if (n > 0) {
        pos.current += n;
        setShown(t.slice(0, pos.current));
      } else if (completeRef.current) {
        setRunning(false);
        return;
      }
      raf = requestAnimationFrame(step);
    };
    raf = requestAnimationFrame(step);
    return () => cancelAnimationFrame(raf);
  }, [running]);

  return animate ? shown : target;
}
