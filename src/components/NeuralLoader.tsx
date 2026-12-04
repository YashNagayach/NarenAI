import { useEffect, useRef } from "react";

/**
 * A quiet "neural network" animation: drifting nodes that link up when close,
 * with a soft pulse travelling through. One small canvas, ~40 nodes, paused
 * when off-screen or when the user prefers reduced motion.
 */
export function NeuralLoader({ height = 72, label }: { height?: number; label?: string }) {
  const ref = useRef<HTMLCanvasElement>(null);

  useEffect(() => {
    const canvas = ref.current;
    if (!canvas) return;
    const ctx = canvas.getContext("2d");
    if (!ctx) return;
    const reduce = window.matchMedia("(prefers-reduced-motion: reduce)").matches;
    const dpr = Math.min(window.devicePixelRatio || 1, 2);
    let w = 0;
    let h = 0;
    const resize = () => {
      w = canvas.clientWidth;
      h = canvas.clientHeight;
      canvas.width = w * dpr;
      canvas.height = h * dpr;
      ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    };
    resize();
    const ro = new ResizeObserver(resize);
    ro.observe(canvas);

    const css = getComputedStyle(canvas);
    const ink = css.getPropertyValue("--neural-ink").trim() || "255 255 255";
    const glow = css.getPropertyValue("--neural-glow").trim() || "143 196 176";

    const N = Math.max(18, Math.min(44, Math.round(w / 9)));
    const nodes = Array.from({ length: N }, () => ({
      x: Math.random() * w,
      y: Math.random() * h,
      vx: (Math.random() - 0.5) * 0.35,
      vy: (Math.random() - 0.5) * 0.35,
      r: 0.8 + Math.random() * 1.4,
    }));
    const link = Math.min(70, Math.max(46, w / 6));
    let t = 0;
    let raf = 0;
    let visible = true;
    const io = new IntersectionObserver(([e]) => (visible = !!e?.isIntersecting));
    io.observe(canvas);

    const frame = () => {
      raf = requestAnimationFrame(frame);
      if (!visible) return;
      t += 1;
      ctx.clearRect(0, 0, w, h);
      // A pulse sweeping left → right lights up nodes and links as it passes.
      const pulseX = ((t * 2.2) % (w + 160)) - 80;
      for (const n of nodes) {
        if (!reduce) {
          n.x += n.vx;
          n.y += n.vy;
          if (n.x < 0 || n.x > w) n.vx *= -1;
          if (n.y < 0 || n.y > h) n.vy *= -1;
        }
      }
      for (let i = 0; i < N; i++) {
        const a = nodes[i]!;
        for (let j = i + 1; j < N; j++) {
          const b = nodes[j]!;
          const d = Math.hypot(a.x - b.x, a.y - b.y);
          if (d < link) {
            const near = Math.max(0, 1 - Math.abs((a.x + b.x) / 2 - pulseX) / 90);
            const alpha = (1 - d / link) * (0.12 + 0.5 * near);
            ctx.strokeStyle = near > 0.05 ? `rgb(${glow} / ${alpha})` : `rgb(${ink} / ${alpha})`;
            ctx.lineWidth = 0.6;
            ctx.beginPath();
            ctx.moveTo(a.x, a.y);
            ctx.lineTo(b.x, b.y);
            ctx.stroke();
          }
        }
      }
      for (const n of nodes) {
        const near = Math.max(0, 1 - Math.abs(n.x - pulseX) / 70);
        ctx.fillStyle = near > 0.05 ? `rgb(${glow} / ${0.45 + 0.55 * near})` : `rgb(${ink} / 0.45)`;
        ctx.beginPath();
        ctx.arc(n.x, n.y, n.r + near * 1.2, 0, Math.PI * 2);
        ctx.fill();
      }
    };
    frame();
    return () => {
      cancelAnimationFrame(raf);
      ro.disconnect();
      io.disconnect();
    };
  }, []);

  return (
    <div className="neural" role="status" aria-label={label ?? "Working"}>
      <canvas ref={ref} style={{ height }} aria-hidden />
      {label && <span className="neural-label">{label}</span>}
    </div>
  );
}
