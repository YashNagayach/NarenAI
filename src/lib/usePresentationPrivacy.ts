import { useCallback, useEffect, useRef, useState } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { backend, isTauri } from "./api";
import { mayShowContent, type PrivacyStatus } from "./presentation";

const redacted: PrivacyStatus = { enabled: true, affinity: "redactionOnly", warning: null };

export function usePresentationPrivacy(initial?: PrivacyStatus, platform?: string) {
  const [override, setOverride] = useState<PrivacyStatus>();
  const [checked, setChecked] = useState(false);
  const [busy, setBusy] = useState(false);
  const saved = override ?? initial ?? redacted;
  const [tracking, setTracking] = useState<"starting" | "ready" | "failed">("starting");
  const trackWindow = saved.enabled && platform === "windows" && isTauri;
  const status = trackWindow && tracking !== "ready" && saved.affinity === "excludedByOs"
    ? { ...redacted, warning: tracking === "failed" ? "Could not monitor window changes. Keep content redacted." : null }
    : saved;
  const environment = useRef(0);
  const latest = useRef(0);
  const queue = useRef(Promise.resolve());

  const invalidate = useCallback(() => {
    environment.current++;
    setChecked(false);
  }, []);

  const change = useCallback((enabled: boolean, receiverChecked = false) => {
    const request = ++latest.current;
    const context = environment.current;
    // Mask immediately, including pending/error/disable transitions. Serialize
    // native writes so a late disable cannot overtake a subsequent redact.
    setChecked(false);
    setOverride(redacted);
    setBusy(true);
    queue.current = queue.current.then(async () => {
      if (latest.current !== request) return;
      try {
        const result = await backend.setPresentationPrivacy(enabled);
        if (latest.current !== request) return;
        setOverride(result);
        setChecked(receiverChecked && environment.current === context && document.hasFocus());
      } catch {
        if (latest.current === request) setOverride({
          ...redacted, warning: "Could not update presentation privacy. Retry before restarting.",
        });
      } finally {
        if (latest.current === request) setBusy(false);
      }
    });
  }, []);

  useEffect(() => {
    if (!trackWindow) return;
    setTracking("starting");
    window.addEventListener("blur", invalidate);
    window.addEventListener("resize", invalidate);
    window.addEventListener("pagehide", invalidate);
    document.addEventListener("visibilitychange", invalidate);
    let disposed = false;
    let unlisten: (() => void) | undefined;
    void getCurrentWindow().onMoved(invalidate).then((off) => {
      if (disposed) off();
      else {
        unlisten = off;
        setTracking("ready");
      }
    }).catch(() => {
      if (!disposed) {
        invalidate();
        setTracking("failed");
      }
    });
    return () => {
      disposed = true;
      unlisten?.();
      window.removeEventListener("blur", invalidate);
      window.removeEventListener("resize", invalidate);
      window.removeEventListener("pagehide", invalidate);
      document.removeEventListener("visibilitychange", invalidate);
    };
  }, [invalidate, trackWindow]);

  return { status, busy, covered: !mayShowContent(status, checked), change };
}
