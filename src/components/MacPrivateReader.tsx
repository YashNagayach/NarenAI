import { Channel, invoke } from "@tauri-apps/api/core";
import { useEffect, useRef, useState } from "react";
import { readerText } from "../lib/presentation";
import type { Answer } from "../lib/store";

export function MacPrivateReader({ answers, disabled }: { answers: Answer[]; disabled: boolean }) {
  const [active, setActive] = useState(false);
  const [warning, setWarning] = useState("");
  const opening = useRef(false);
  const answer = active ? answers.find((entry) => entry.status === "done") : undefined;
  useEffect(() => {
    if (!active) return;
    void invoke("update_private_reader", { text: readerText(answer) }).catch(() => {
      setWarning("The reader could not refresh. Press Esc to return to redaction and try again.");
    });
  }, [active, answer]);

  const open = async () => {
    if (opening.current) return;
    opening.current = true;
    setWarning("");
    const closed = new Channel<boolean>();
    closed.onmessage = (failed) => {
      opening.current = false;
      setActive(false);
      if (failed) setWarning("macOS could not display a protected frame. Content is redacted.");
    };
    try {
      await invoke("open_private_reader", { closed });
      setActive(opening.current);
    } catch {
      opening.current = false;
      setWarning("Could not open the protected reader. Content is redacted.");
    }
  };
  return <>
    <button className="ghost" disabled={disabled || active} onClick={() => void open()}>Test private answer reader</button>
    {warning && <p role="alert">{warning}</p>}
  </>;
}
