import { toPlainText } from "./markdown";
import type { Answer } from "./store";

export type Affinity = "off" | "excludedByOs" | "redactionOnly";

export interface PrivacyStatus {
  enabled: boolean;
  affinity: Affinity;
  warning: string | null;
}

/** A receiver's observation is ephemeral and specific to the selected share. */
export function mayShowContent(status: PrivacyStatus, receiverChecked: boolean) {
  return !status.enabled || (status.affinity === "excludedByOs" && !status.warning && receiverChecked);
}

export function readerText(answer?: Pick<Answer, "status" | "question" | "text">) {
  if (answer?.status !== "done") return "Waiting for a completed answer.";
  // Bound both raster layout and IPC. Only completed answers enter the reader.
  return toPlainText([answer.question, answer.text].join("\n\n").slice(0, 12000));
}
