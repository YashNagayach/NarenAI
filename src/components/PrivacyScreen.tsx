import { useState } from "react";
import type { PrivacyStatus } from "../lib/presentation";

import { isTauri } from "../lib/api";
import type { ReactNode } from "react";
import type { Answer } from "../lib/store";
import { MacPrivateReader } from "./MacPrivateReader";

export function compatibility(platform: string) {
  if (platform === "windows") return "Windows 10 version 2004 and later can exclude a window in supported capture paths. Other capture software can still show it.";
  if (platform === "macos") return "macOS can capture the regular window. Test the private answer reader with a receiver before using it on a shared display. Some receivers see a blank patch. Esc hides the panel. Restore controls with ⌘⇧Space after sharing.";
  return "This platform uses local redaction. The shared display may still show this window.";
}

interface Props {
  answers: Answer[];
  status: PrivacyStatus;
  platform: string;
  busy: boolean;
  live: boolean;
  onEnd: () => void;
  onExit: () => void;
  onRetry: () => void;
  onVerified: () => void;
  onHide: () => void;
}

export function PrivacyScreen({ answers, status, platform, busy, live, onEnd, onExit, onRetry, onVerified, onHide }: Props) {
  const [step, setStep] = useState<"idle" | "check" | "exit">("idle");
  const canVerify = status.affinity === "excludedByOs" && !status.warning;
  const controls = (readerButton?: ReactNode) => (
    <div className="app privacy-screen">
      <header className="topbar" data-tauri-drag-region>
        <span className="brand" data-tauri-drag-region>Presentation Privacy</span>
        <span className="spacer" data-tauri-drag-region />
        <button className="ghost small" onClick={onHide} title={platform === "macos" ? "Restore with ⌘⇧Space" : "Restore with Ctrl+Shift+Space"}>Hide panel</button>
      </header>
      <main className="sheet-body stack">
        <h2>Content redacted</h2>
        <p role="status">{status.affinity === "excludedByOs" ? "Windows reports capture exclusion. Check the receiving screen before displaying notes." : compatibility(platform)}</p>
        {status.warning && <p role="alert">{status.warning}</p>}
        {status.warning && <button className="ghost" disabled={busy} onClick={onRetry}>Retry privacy setting</button>}
        <p className="field-hint">Get everyone’s consent before transcribing. Use the assistant only where authorized.</p>
        {live && <button className="ghost" onClick={onEnd}>End listening</button>}
        {step === "check" ? <>
          <strong>Test marker · BLUE CIRCLE</strong>
          <p>Place this panel over a harmless document. Share the intended window or display with a consenting receiver. Ask if they see the document behind the panel, this marker, or a blank area.</p>
          {canVerify && <button className="primary" disabled={busy} onClick={onVerified}>Receiver saw the document only · show notes</button>}
          <button className="ghost" onClick={() => setStep("idle")}>Keep content redacted</button>
          <p className="field-hint">Check again whenever the app, monitor or sharing source changes.</p>
        </> : step === "exit" ? <>
          <p>Stop sharing or select a different window first. Turning this off displays your meeting content.</p>
          <button className="primary" disabled={busy} onClick={onExit}>Turn off and show content</button>
          <button className="ghost" onClick={() => setStep("idle")}>Keep content redacted</button>
        </> : <>
          {readerButton ?? <button className="ghost" disabled={busy} onClick={() => setStep("check")}>Verify shared view</button>}
          <button className="ghost" disabled={busy} onClick={() => setStep("exit")}>Turn off presentation privacy…</button>
        </>}
      </main>
    </div>
  );
  if (platform === "macos" && isTauri && !status.warning) {
    return <MacPrivateReader answers={answers} disabled={busy} controls={controls} />;
  }
  return controls();
}
