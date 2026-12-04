/** Split a saved call file into its review (if any) and transcript lines. */
export function parseCall(file: string): { review: string; transcript: string[] } {
  const [head = "", transcript = ""] = file.split(/\n## Transcript\n/);
  const review = head.includes("\n## Notes\n") ? (head.split("\n## Notes\n")[1] ?? "").trim() : "";
  return {
    review,
    transcript: transcript
      .split("\n")
      .map((l) => l.trim())
      .filter(Boolean),
  };
}
