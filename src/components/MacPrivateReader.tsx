import { Channel, invoke } from "@tauri-apps/api/core";
import { useCallback, useEffect, useRef, useState, type ReactNode } from "react";
import { backend } from "../lib/api";
import { readerText } from "../lib/presentation";
import type { Answer } from "../lib/store";

export function MacPrivateReader({ answers, disabled, controls }: { answers: Answer[]; disabled: boolean; controls: (button: ReactNode) => ReactNode }) {
  const [active, setActive] = useState(false);
  const [warning, setWarning] = useState("");
  const [showControls, setShowControls] = useState(false);
  const attempted = useRef(false);
  const opening = useRef(false);
  const answer = active ? answers.find((entry) => entry.status === "done") : undefined;
  useEffect(() => {
    if (!active) return;
    void invoke("update_private_reader", { text: readerText(answer) }).catch(() => {
      setWarning("The reader could not refresh. Press Esc to return to redaction and try again.");
    });
  }, [active, answer]);

  const open = useCallback(async () => {
    if (opening.current) return;
    opening.current = true;
    setShowControls(false);
    setWarning("");
    const closed = new Channel<boolean>();
    closed.onmessage = (failed) => {
      opening.current = false;
      setActive(false);
      setShowControls(true);
      if (failed) setWarning("macOS could not display a protected frame. Content is redacted.");
    };
    try {
      await invoke("open_private_reader", { closed });
      setActive(opening.current);
    } catch {
      opening.current = false;
      try { await backend.hide(); } catch { /* Keep only redacted recovery controls. */ }
      setShowControls(true);
      setWarning("Could not open the protected reader. Content is redacted.");
    }
  }, []);
  useEffect(() => {
    if (disabled || attempted.current) return;
    attempted.current = true;
    void open();
  }, [disabled, open]);

  if (!showControls) return null;
  return controls(<>
    <button className="ghost" disabled={disabled || active} onClick={() => void open()}>Test private answer reader</button>
    {warning && <p role="alert">{warning}</p>}
  </>);
}
