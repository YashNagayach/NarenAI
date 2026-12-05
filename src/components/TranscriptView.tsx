import { memo, useEffect, useLayoutEffect, useRef, useState } from "react";
import type { Turn } from "../lib/types";

const Line = memo(function Line({ turn }: { turn: Turn }) {
  return (
    <li className={`turn ${turn.speaker}`}>
      <span className="who">{turn.speaker === "them" ? "Them" : "You"}</span>
      <span className="said">
        {turn.text}
        {turn.interim && (
          <span className="interim">
            {turn.text ? " " : ""}
            {turn.interim}
          </span>
        )}
      </span>
    </li>
  );
});

/** Live transcript that follows new speech unless you've scrolled up. */
export function TranscriptView({ turns, emptyHint }: { turns: Turn[]; emptyHint: string }) {
  const ref = useRef<HTMLDivElement>(null);
  const [follow, setFollow] = useState(true);

  useLayoutEffect(() => {
    const el = ref.current;
    if (el && follow) el.scrollTop = el.scrollHeight;
  }, [turns, follow]);

  useEffect(() => {
    const el = ref.current;
    if (!el) return;
    const onScroll = () => setFollow(el.scrollHeight - el.scrollTop - el.clientHeight < 40);
    el.addEventListener("scroll", onScroll, { passive: true });
    return () => el.removeEventListener("scroll", onScroll);
  }, []);

  const visible = turns.filter((t) => t.text || t.interim);
  return (
    <div className="transcript" ref={ref} tabIndex={0} aria-label="Live transcript">
      {visible.length === 0 ? (
        <p className="transcript-empty">{emptyHint}</p>
      ) : (
        <ol>
          {visible.map((t) => (
            <Line key={t.id} turn={t} />
          ))}
        </ol>
      )}
      {!follow && (
        <button
          className="jump"
          title="Scroll to the newest line and keep following"
          onClick={() => {
            setFollow(true);
          }}
        >
          Jump to latest
        </button>
      )}
    </div>
  );
}
