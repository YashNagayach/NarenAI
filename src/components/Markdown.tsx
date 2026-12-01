import { memo, type ReactNode } from "react";
import { parseBlocks, type Inline } from "../lib/markdown";

function renderInline(nodes: Inline[]): ReactNode[] {
  return nodes.map((n, i) => {
    switch (n.t) {
      case "text":
        return n.v;
      case "code":
        return <code key={i}>{n.v}</code>;
      case "b":
        return <strong key={i}>{renderInline(n.c)}</strong>;
      case "i":
        return <em key={i}>{renderInline(n.c)}</em>;
    }
  });
}

/** Renders model output as React elements only: no HTML strings, no links. */
export const Markdown = memo(function Markdown({ text, streaming }: { text: string; streaming?: boolean }) {
  const blocks = parseBlocks(text);
  const lastIdx = blocks.length - 1;
  const caret = streaming ? <span className="caret" aria-hidden /> : null;
  return (
    <div className="md">
      {blocks.map((b, i) => {
        const tail = i === lastIdx ? caret : null;
        switch (b.t) {
          case "p":
            return (
              <p key={i}>
                {renderInline(b.c)}
                {tail}
              </p>
            );
          case "h":
            return (
              <p key={i} className="md-h">
                {renderInline(b.c)}
                {tail}
              </p>
            );
          case "ul":
          case "ol": {
            const Tag = b.t;
            return (
              <Tag key={i}>
                {b.items.map((it, j) => (
                  <li key={j}>
                    {renderInline(it)}
                    {j === b.items.length - 1 ? tail : null}
                  </li>
                ))}
              </Tag>
            );
          }
          case "pre":
            return (
              <pre key={i}>
                <code>{b.v}</code>
              </pre>
            );
        }
      })}
      {blocks.length === 0 && caret}
    </div>
  );
});
