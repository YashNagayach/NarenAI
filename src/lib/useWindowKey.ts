import { useEffect, useRef } from "react";

/**
 * Listen for keydown on the window with a listener that is added once.
 * Re-adding a listener on every render loses keys: when another keydown
 * handler causes a synchronous re-render, the browser skips listeners that
 * were swapped during that same event.
 */
export function useWindowKey(handler: (e: KeyboardEvent) => void) {
  const latest = useRef(handler);
  latest.current = handler;
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => latest.current(e);
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);
}
