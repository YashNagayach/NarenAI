import { memo, useEffect, useMemo, useState } from "react";
import type { HLJSApi } from "highlight.js";
import { Check, Copy } from "./icons";

const LABELS: Record<string, string> = {
  js: "JavaScript",
  javascript: "JavaScript",
  ts: "TypeScript",
  typescript: "TypeScript",
  py: "Python",
  python: "Python",
  kt: "Kotlin",
  kotlin: "Kotlin",
  java: "Java",
  cpp: "C++",
  "c++": "C++",
  c: "C",
  cs: "C#",
  csharp: "C#",
  go: "Go",
  golang: "Go",
  swift: "Swift",
  rust: "Rust",
  rs: "Rust",
  sql: "SQL",
  dart: "Dart",
  ruby: "Ruby",
  php: "PHP",
  bash: "Shell",
  sh: "Shell",
  shell: "Shell",
};

const ALIASES: Record<string, string> = { "c++": "cpp", golang: "go", rs: "rust", kt: "kotlin", py: "python", js: "javascript", ts: "typescript", sh: "bash", cs: "csharp" };

// The highlighter loads on first use, so it costs nothing until code appears.
let hljsInstance: HLJSApi | null = null;
let hljsLoading: Promise<HLJSApi> | null = null;
function loadHljs(): Promise<HLJSApi> {
  hljsLoading ??= import("highlight.js/lib/common").then((m) => (hljsInstance = m.default));
  return hljsLoading;
}

function escapeHtml(s: string) {
  return s.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;");
}

/** Highlighted HTML. highlight.js escapes the source, so model output can't inject markup. */
function highlight(hljs: HLJSApi | null, code: string, lang: string): { html: string; lang: string } {
  if (!hljs) return { html: escapeHtml(code), lang };
  const id = ALIASES[lang] ?? lang;
  if (id && hljs.getLanguage(id)) {
    return { html: hljs.highlight(code, { language: id, ignoreIllegals: true }).value, lang: id };
  }
  const auto = hljs.highlightAuto(code);
  return { html: auto.value, lang: auto.language ?? "" };
}

/**
 * Editor-style code panel: language label, Copy, line numbers, syntax colours,
 * and exact indentation. Long lines scroll sideways instead of wrapping.
 */
export const CodeBlock = memo(function CodeBlock({ code: raw, lang }: { code: string; lang: string }) {
  const code = raw.replace(/\s+$/, "");
  const [copied, setCopied] = useState(false);
  const [hljs, setHljs] = useState<HLJSApi | null>(hljsInstance);
  useEffect(() => {
    if (!hljs) void loadHljs().then(setHljs);
  }, [hljs]);
  const { html, lang: detected } = useMemo(() => highlight(hljs, code, lang), [hljs, code, lang]);
  const lines = useMemo(() => Math.max(1, code.split("\n").length), [code]);
  const label = LABELS[lang] ?? LABELS[detected] ?? (lang || detected || "Code");

  const copy = async () => {
    try {
      await navigator.clipboard.writeText(code);
      setCopied(true);
      setTimeout(() => setCopied(false), 1400);
    } catch {
      /* clipboard unavailable */
    }
  };

  return (
    <div className="codeblock">
      <div className="codeblock-head">
        <span className="codeblock-lang">{label}</span>
        <button className="ghost small" onClick={copy} title="Copy the code">
          {copied ? <Check width={12} height={12} /> : <Copy width={12} height={12} />}
          {copied ? "Copied" : "Copy code"}
        </button>
      </div>
      <div className="codeblock-body">
        <pre className="codeblock-gutter" aria-hidden>
          {Array.from({ length: lines }, (_, i) => i + 1).join("\n")}
        </pre>
        <pre className="codeblock-code">
          {/* eslint-disable-next-line react/no-danger */}
          <code className="hljs" dangerouslySetInnerHTML={{ __html: html }} />
        </pre>
      </div>
    </div>
  );
});
