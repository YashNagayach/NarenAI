// A tiny, safe Markdown subset for model output. Produces a plain AST that
// the renderer turns into React elements: no HTML injection, and links are
// rendered as text (never navigable), so model output can't open anything.

export type Inline =
  | { t: "text"; v: string }
  | { t: "b"; c: Inline[] }
  | { t: "i"; c: Inline[] }
  | { t: "code"; v: string };

export type Block =
  | { t: "p"; c: Inline[] }
  | { t: "h"; c: Inline[] }
  | { t: "ul"; items: Inline[][] }
  | { t: "ol"; items: Inline[][] }
  | { t: "pre"; v: string; lang: string };

export function parseInline(src: string): Inline[] {
  // Links → their text; bare autolinks stay as text.
  const s = src.replace(/!?\[([^\]]*)\]\([^)]*\)/g, "$1");
  const out: Inline[] = [];
  let buf = "";
  const flush = () => {
    if (buf) out.push({ t: "text", v: buf });
    buf = "";
  };
  let i = 0;
  while (i < s.length) {
    const ch = s[i]!;
    if (ch === "`") {
      const end = s.indexOf("`", i + 1);
      if (end > i) {
        flush();
        out.push({ t: "code", v: s.slice(i + 1, end) });
        i = end + 1;
        continue;
      }
    }
    if ((ch === "*" || ch === "_") && s[i + 1] === ch) {
      const marker = ch + ch;
      const end = s.indexOf(marker, i + 2);
      if (end > i + 2) {
        flush();
        out.push({ t: "b", c: parseInline(s.slice(i + 2, end)) });
        i = end + 2;
        continue;
      }
    }
    if (ch === "*" || ch === "_") {
      const prev = i === 0 ? " " : s[i - 1]!;
      const end = s.indexOf(ch, i + 1);
      // Require a word boundary before so snake_case and 2*3 stay literal.
      if (end > i + 1 && /[\s(\["'—-]/.test(prev) && s[i + 1] !== " ") {
        flush();
        out.push({ t: "i", c: parseInline(s.slice(i + 1, end)) });
        i = end + 1;
        continue;
      }
    }
    buf += ch;
    i++;
  }
  flush();
  return out;
}

const UL = /^\s*[-*•]\s+(.*)$/;
const OL = /^\s*\d+[.)]\s+(.*)$/;
const H = /^\s*#{1,6}\s+(.*)$/;
/** A line that is only bold text (e.g. "**Summary**" or "**Action items:**") acts as a heading. */
const BOLD_LINE = /^\s*\*\*([^*]+?)\*\*:?\s*$/;

export function parseBlocks(md: string): Block[] {
  const lines = md.replace(/\r\n/g, "\n").split("\n");
  const blocks: Block[] = [];
  let para: string[] = [];
  let list: { t: "ul" | "ol"; items: string[] } | null = null;

  const flushPara = () => {
    if (para.length) blocks.push({ t: "p", c: parseInline(para.join(" ")) });
    para = [];
  };
  const flushList = () => {
    if (list) blocks.push({ t: list.t, items: list.items.map(parseInline) });
    list = null;
  };

  for (let i = 0; i < lines.length; i++) {
    const line = lines[i]!;
    if (line.trim().startsWith("```")) {
      flushPara();
      flushList();
      const lang = line.trim().slice(3).trim().toLowerCase();
      const body: string[] = [];
      i++;
      while (i < lines.length && !lines[i]!.trim().startsWith("```")) body.push(lines[i++]!);
      blocks.push({ t: "pre", v: body.join("\n"), lang });
      continue;
    }
    if (!line.trim()) {
      flushPara();
      flushList();
      continue;
    }
    const h = H.exec(line) ?? BOLD_LINE.exec(line);
    if (h) {
      flushPara();
      flushList();
      blocks.push({ t: "h", c: parseInline(h[1]!) });
      continue;
    }
    const ul = UL.exec(line);
    const ol = ul ? null : OL.exec(line);
    if (ul || ol) {
      flushPara();
      const kind = ul ? "ul" : "ol";
      if (!list || list.t !== kind) {
        flushList();
        list = { t: kind, items: [] };
      }
      list.items.push((ul ?? ol)![1]!);
      continue;
    }
    if (list && /^\s{2,}/.test(line)) {
      // Continuation of the previous list item.
      list.items[list.items.length - 1] += " " + line.trim();
      continue;
    }
    flushList();
    para.push(line.trim());
  }
  flushPara();
  flushList();
  return blocks;
}

export function toPlainText(md: string): string {
  const inline = (c: Inline[]): string =>
    c.map((n) => (n.t === "text" || n.t === "code" ? n.v : inline(n.c))).join("");
  return parseBlocks(md)
    .map((b) => {
      switch (b.t) {
        case "p":
        case "h":
          return inline(b.c);
        case "ul":
          return b.items.map((it) => `• ${inline(it)}`).join("\n");
        case "ol":
          return b.items.map((it, i) => `${i + 1}. ${inline(it)}`).join("\n");
        case "pre":
          return b.v;
      }
    })
    .join("\n\n");
}
