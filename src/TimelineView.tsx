import { useEffect, useMemo, useRef, useState } from "react";
import { clock, FIRST_FRAME, FPS, PORT_COLORS, Timeline } from "./api";
import { Icon } from "./ui";

type Drag = { kind: "start" | "end" | "move"; originX: number; start: number; end: number } | null;

const H = 120;

export function TimelineView({ start, end, mark, lastFrame, timeline, whole, playhead, onPreview, onCommit }: {
  start: number; end: number; mark?: number; lastFrame: number; timeline: Timeline | null; whole: boolean; playhead?: number | null;
  onPreview: (s: number, e: number, edge: "start" | "end" | "move") => void; onCommit: (s: number, e: number) => void;
}) {
  const clip = { startFrame: start, endFrame: end, markFrame: mark ?? -99999 };
  const ref = useRef<HTMLDivElement>(null);
  const [drag, setDrag] = useState<Drag>(null);
  const last = timeline?.lastFrame ?? lastFrame;
  const [view, setView] = useState<[number, number]>([FIRST_FRAME, last]);

  // Recompute the visible window when not dragging.
  useEffect(() => {
    if (drag) return;
    if (whole) { setView([FIRST_FRAME, last]); return; }
    const pad = Math.max(10 * FPS, (clip.endFrame - clip.startFrame) * 0.6);
    setView([Math.max(FIRST_FRAME, clip.startFrame - pad), Math.min(last, clip.endFrame + pad)]);
  }, [whole, last, clip.startFrame, clip.endFrame, drag]);

  const [v0, v1] = view;
  const span = Math.max(1, v1 - v0);
  const x = (f: number) => ((f - v0) / span) * 100;
  const frameAt = (clientX: number) => {
    const r = ref.current!.getBoundingClientRect();
    return Math.round(v0 + ((clientX - r.left) / r.width) * span);
  };

  const curves = useMemo(() => {
    if (!timeline) return [];
    const maxPct = 200;
    return timeline.players.map((p) => {
      const pts: string[] = [];
      p.percent.forEach((pct, i) => {
        const f = FIRST_FRAME + i * timeline.step;
        if (f < v0 - timeline.step || f > v1 + timeline.step) return;
        pts.push(`${x(f).toFixed(3)},${(H - 8 - (Math.min(pct, maxPct) / maxPct) * (H - 24)).toFixed(1)}`);
      });
      return { port: p.port, d: pts.length ? "M" + pts.join("L") : "", losses: p.stockLost };
    });
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [timeline, v0, v1]);

  const ticks = useMemo(() => {
    const out: number[] = [];
    const every = span > 120 * FPS ? 30 * FPS : span > 40 * FPS ? 10 * FPS : 5 * FPS;
    for (let f = Math.ceil(Math.max(0, v0) / every) * every; f <= v1; f += every) out.push(f);
    return out;
  }, [v0, v1, span]);

  const onDown = (kind: "start" | "end" | "move") => (e: React.PointerEvent) => {
    e.preventDefault();
    e.stopPropagation();
    (e.target as Element).setPointerCapture(e.pointerId);
    setDrag({ kind, originX: e.clientX, start: clip.startFrame, end: clip.endFrame });
  };
  const onMove = (e: React.PointerEvent) => {
    if (!drag) return;
    const f = frameAt(e.clientX);
    const min = 30;
    if (drag.kind === "start") onPreview(Math.max(FIRST_FRAME, Math.min(f, clip.endFrame - min)), clip.endFrame, "start");
    else if (drag.kind === "end") onPreview(clip.startFrame, Math.min(last, Math.max(f, clip.startFrame + min)), "end");
    else {
      const delta = f - frameAt(drag.originX);
      const len = drag.end - drag.start;
      const s = Math.max(FIRST_FRAME, Math.min(last - len, drag.start + delta));
      onPreview(s, s + len, "move");
    }
  };
  const onUp = () => {
    if (!drag) return;
    setDrag(null);
    onCommit(clip.startFrame, clip.endFrame);
  };
  // Click on empty track: move the nearest edge there.
  const onTrackDown = (e: React.PointerEvent) => {
    const f = frameAt(e.clientX);
    const nearStart = Math.abs(f - clip.startFrame) < Math.abs(f - clip.endFrame);
    if (nearStart) onCommit(Math.max(FIRST_FRAME, Math.min(f, clip.endFrame - 30)), clip.endFrame);
    else onCommit(clip.startFrame, Math.min(last, Math.max(f, clip.startFrame + 30)));
  };

  return (
    <div className="timeline" ref={ref} onPointerMove={onMove} onPointerUp={onUp} onPointerDown={onTrackDown}>
      <svg className="tl-svg" viewBox={`0 0 100 ${H}`} preserveAspectRatio="none">
        {ticks.map((f) => <line key={f} x1={x(f)} x2={x(f)} y1={0} y2={H} className="tl-grid" vectorEffect="non-scaling-stroke" />)}
        {curves.map((c) => (
          <path key={c.port} d={c.d} fill="none" stroke={PORT_COLORS[c.port - 1]} strokeWidth={1.6} vectorEffect="non-scaling-stroke" opacity={0.9} />
        ))}
      </svg>
      {curves.flatMap((c) => c.losses.filter((f) => f >= v0 && f <= v1).map((f) => (
        <span key={`${c.port}-${f}`} className="tl-stock" style={{ left: `${x(f)}%`, background: PORT_COLORS[c.port - 1] }} title="Stock lost" />
      )))}
      {ticks.map((f) => <span key={f} className="tl-tick" style={{ left: `${x(f)}%` }}>{clock(f)}</span>)}
      <div className="tl-shade" style={{ left: 0, width: `${Math.max(0, x(clip.startFrame))}%` }} />
      <div className="tl-shade" style={{ left: `${Math.min(100, x(clip.endFrame))}%`, right: 0 }} />
      <div className="tl-sel" style={{ left: `${x(clip.startFrame)}%`, width: `${x(clip.endFrame) - x(clip.startFrame)}%` }} onPointerDown={onDown("move")}>
        <span className="tl-handle left" onPointerDown={onDown("start")} />
        <span className="tl-handle right" onPointerDown={onDown("end")} />
      </div>
      {playhead != null && playhead >= v0 && playhead <= v1 && <span className="tl-playhead" style={{ left: `${x(playhead)}%` }} />}
      {clip.markFrame >= v0 && clip.markFrame <= v1 && (
        <span className="tl-mark" style={{ left: `${x(clip.markFrame)}%` }} title="Where you pressed the combo"><Icon name="flag" size={12} /></span>
      )}
      {!timeline && <div className="tl-loading muted">Reading replay…</div>}
    </div>
  );
}
