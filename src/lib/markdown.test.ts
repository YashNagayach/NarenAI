import { describe, expect, it } from "vitest";
import { parseBlocks, parseInline, toPlainText } from "./markdown";

describe("markdown", () => {
  it("parses paragraphs, lists and emphasis", () => {
    const blocks = parseBlocks("We can ship **by Friday**.\n\n- Tests are green\n- Docs `ready`\n\n1. One\n2. Two");
    expect(blocks.map((b) => b.t)).toEqual(["p", "ul", "ol"]);
    expect(blocks[0]).toEqual({
      t: "p",
      c: [
        { t: "text", v: "We can ship " },
        { t: "b", c: [{ t: "text", v: "by Friday" }] },
        { t: "text", v: "." },
      ],
    });
  });

  it("never produces links", () => {
    const inl = parseInline("see [the docs](https://evil.example/x) now");
    expect(inl).toEqual([{ t: "text", v: "see the docs now" }]);
  });

  it("keeps snake_case and math literal", () => {
    expect(parseInline("use user_id and 2*3*4")).toEqual([{ t: "text", v: "use user_id and 2*3*4" }]);
  });

  it("tolerates unterminated markers while streaming", () => {
    expect(parseInline("this is **partial")).toEqual([{ t: "text", v: "this is **partial" }]);
  });

  it("treats a bold-only line as a heading", () => {
    const blocks = parseBlocks("**Summary**\nWe agreed to ship.\n**Action items:**\n- You: send quote");
    expect(blocks.map((b) => b.t)).toEqual(["h", "p", "h", "ul"]);
  });

  it("keeps a still-streaming (unclosed) code block", () => {
    const blocks = parseBlocks("**Approach**: use modulo.\n\n```python\nn = int(input())  # read\nif n % 2")
    expect(blocks[blocks.length - 1]).toEqual({ t: "pre", v: "n = int(input())  # read\nif n % 2", lang: "python" });
  });

  it("handles code fences", () => {
    expect(parseBlocks("```\nlet x = 1;\n```")).toEqual([{ t: "pre", v: "let x = 1;", lang: "" }]);
    expect(parseBlocks("```Kotlin\nval x = 1 // one\n  println(x)\n```")).toEqual([
      { t: "pre", v: "val x = 1 // one\n  println(x)", lang: "kotlin" },
    ]);
  });

  it("renders plain text for copying", () => {
    expect(toPlainText("**Yes** — we can.\n\n- a\n- b")).toBe("Yes — we can.\n\n• a\n• b");
  });
});
