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
