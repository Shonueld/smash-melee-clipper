import { useCallback, useEffect, useRef, useState } from "react";
import { api, FPS } from "./api";
import { Icon } from "./ui";

/*
  Two players that share one control bar:
  - VideoPlayer plays a rendered MP4.
  - FastPlayer draws the replay itself with the fast preview from Slippi Lab /
    slippi-viewer (MIT). It loads in about a second, so trims can be previewed
    without waiting for Dolphin.
*/

type FastEl = HTMLElement & {
  load: (bytes: Uint8Array, start: number, end: number) => Promise<{ start: number; end: number }>;
  seek: (frame: number) => void;
  cancel: () => void;
  unload?: () => void;
};

declare module "react" {
  // eslint-disable-next-line @typescript-eslint/no-namespace
  namespace JSX {
    interface IntrinsicElements {
      "fast-replay": React.DetailedHTMLProps<React.HTMLAttributes<HTMLElement>, HTMLElement>;
    }
  }
}

let viewerScript: Promise<void> | null = null;
function loadViewer(): Promise<void> {
  if (!viewerScript) {
    const g = globalThis as unknown as { __MC_ZIPS__?: string };
    g.__MC_ZIPS__ ??= navigator.userAgent.includes("Windows") ? "http://mcasset.localhost/" : "mcasset://localhost/";
    viewerScript = new Promise((resolve, reject) => {
      const s = document.createElement("script");
      s.src = "/vendor/slippi-viewer/viewer.js";
      s.onload = () => resolve();
      s.onerror = () => { viewerScript = null; reject(new Error("The fast preview couldn't load.")); };
      document.head.appendChild(s);
    });
  }
  return viewerScript.then(() => customElements.whenDefined("fast-replay")).then(() => undefined);
}

const fmt = (sec: number) => {
  const s = Math.max(0, sec);
  return `${Math.floor(s / 60)}:${(s % 60).toFixed(1).padStart(4, "0")}`;
};

function Controls({ playing, onToggle, pos, len, onSeek, children }: {
  playing: boolean; onToggle: () => void; pos: number; len: number; onSeek: (sec: number) => void; children?: React.ReactNode;
}) {
  return (
    <div className="player-bar" onPointerDown={(e) => e.stopPropagation()}>
      <button className="pb-btn" onClick={onToggle} aria-label={playing ? "Pause" : "Play"} title={playing ? "Pause (Space)" : "Play (Space). ← → step a frame"}>
        <Icon name={playing ? "pause" : "play"} size={16} fill={!playing} />
      </button>
      <span className="pb-time num">{fmt(pos)} / {fmt(len)}</span>
      <input className="pb-seek" type="range" min={0} max={Math.max(0.01, len)} step={1 / FPS} value={Math.min(pos, len)}
        style={{ ["--p" as string]: `${len ? (Math.min(pos, len) / len) * 100 : 0}%` }}
        onChange={(e) => onSeek(Number(e.target.value))} aria-label="Seek" />
      {children}
    </div>
  );
}

/**
 * Player keys, unless the user is typing: Space plays or pauses, the arrow keys
 * step one frame (Shift: one second).
 */
function usePlayerKeys(toggle: () => void, step: (frames: number) => void) {
  useEffect(() => {
    const on = (e: KeyboardEvent) => {
      const t = e.target as HTMLElement;
      if (t.closest("input[type=text], input:not([type]), textarea, select") || e.ctrlKey || e.metaKey || e.altKey) return;
      if (e.code === "Space") {
        if (t.closest("button")) return;
        e.preventDefault();
        toggle();
      } else if (e.key === "ArrowLeft" || e.key === "ArrowRight") {
        if (t.closest("input[type=range]")) return;
        e.preventDefault();
        step((e.key === "ArrowLeft" ? -1 : 1) * (e.shiftKey ? FPS : 1));
      }
    };
    window.addEventListener("keydown", on);
    return () => window.removeEventListener("keydown", on);
  }, [toggle, step]);
}

/** Plays `src`, or only seconds `from`..`to` of it (looping), so a trim inside a render plays without re-rendering. */
export function VideoPlayer({ src, from = 0, to, baseFrame, onFrame }: {
  src: string; from?: number; to?: number;
  /** Game frame at time 0 of the file, so the playhead can be reported in game frames. */
  baseFrame?: number;
  onFrame?: (f: number) => void;
}) {
  const ref = useRef<HTMLVideoElement>(null);
  const box = useRef<HTMLDivElement>(null);
  const [playing, setPlaying] = useState(false);
  const [pos, setPos] = useState(0);
  const [dur, setDur] = useState(0);
  const [muted, setMuted] = useState(false);
  const [failed, setFailed] = useState(false);
  const end = to ?? dur;
  const range = useRef({ from, end });
  range.current = { from, end };
  const report = useRef(onFrame);
  report.current = onFrame;
  const tell = useCallback((t: number) => {
    if (baseFrame !== undefined) report.current?.(Math.round(baseFrame + t * FPS));
  }, [baseFrame]);

  useEffect(() => { setFailed(false); }, [src]);
  // Release the decoder and its buffers as soon as the player closes.
  useEffect(() => () => { const v = ref.current; if (v) { v.pause(); v.removeAttribute("src"); v.load(); } }, [src]);
  // Jump into the range when it changes (e.g. while trimming).
  useEffect(() => {
    const v = ref.current;
    if (v && v.readyState >= 1 && (v.currentTime < from || v.currentTime > end)) v.currentTime = from;
  }, [from, end]);

  // Keep playback inside the range, checked every frame for a clean loop.
  useEffect(() => {
    if (!playing) return;
    let raf = 0;
    const tick = () => {
      const v = ref.current;
      if (v) {
        const r = range.current;
        if (r.end > 0 && v.currentTime >= r.end - 0.005) v.currentTime = r.from;
        setPos(v.currentTime - r.from);
        tell(v.currentTime);
      }
      raf = requestAnimationFrame(tick);
    };
    raf = requestAnimationFrame(tick);
    return () => cancelAnimationFrame(raf);
  }, [playing, tell]);

  const toggle = useCallback(() => {
    const v = ref.current;
    if (!v) return;
    if (v.paused) v.play().catch(() => {}); else v.pause();
  }, []);
  const step = useCallback((frames: number) => {
    const v = ref.current;
    if (!v) return;
    v.pause();
    const r = range.current;
    const t = Math.max(r.from, Math.min(r.end > 0 ? r.end - 1 / FPS : v.duration, v.currentTime + frames / FPS));
    v.currentTime = t;
    setPos(t - r.from);
    tell(t);
  }, [tell]);
  usePlayerKeys(toggle, step);

  return (
    <div className="player" ref={box}>
      <div className="screen" onClick={toggle}>
        <video key={src} ref={ref} src={src} autoPlay preload="auto" muted={muted} playsInline
          onPlay={() => setPlaying(true)} onPause={() => setPlaying(false)}
          onTimeUpdate={(e) => { if (!playing) { setPos(e.currentTarget.currentTime - range.current.from); tell(e.currentTarget.currentTime); } }}
          onLoadedMetadata={(e) => { setDur(e.currentTarget.duration || 0); e.currentTarget.currentTime = range.current.from; }}
          onDurationChange={(e) => setDur(e.currentTarget.duration || 0)}
          onError={() => setFailed(true)} />
        {failed && <div className="screen-note">This video couldn't be played. Try exporting it again.</div>}
      </div>
      <Controls playing={playing} onToggle={toggle} pos={pos} len={Math.max(0, end - from)} onSeek={(t) => { if (ref.current) ref.current.currentTime = from + t; setPos(t); tell(from + t); }}>
        <button className="pb-btn" onClick={() => setMuted(!muted)} aria-label={muted ? "Unmute" : "Mute"} title={muted ? "Unmute" : "Mute"}>
          <Icon name={muted ? "mute" : "volume"} size={16} />
        </button>
        <button className="pb-btn" onClick={() => (document.fullscreenElement ? document.exitFullscreen() : box.current?.requestFullscreen())} aria-label="Full screen" title="Full screen">
          <Icon name="fullscreen" size={16} />
        </button>
      </Controls>
    </div>
  );
}

/**
 * Fast preview of `replay`, playing frames `start`..`end` (looping).
 * `seek` jumps the playhead (e.g. to a trim handle being dragged); `onFrame`
 * reports the playhead.
 */
export function FastPlayer({ replay, start, end, seek, onFrame, onError, badge, autoPlay = true, children }: {
  replay: string; start: number; end: number;
  seek?: { frame: number; n: number } | null;
  onFrame?: (f: number) => void;
  onError?: (msg: string) => void;
  badge?: React.ReactNode;
  autoPlay?: boolean;
  children?: React.ReactNode;
}) {
  const el = useRef<FastEl | null>(null);
  const [loaded, setLoaded] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [playing, setPlaying] = useState(false);
  const [frame, setFrame] = useState(start);
  const frameRef = useRef(start);
  const range = useRef({ start, end });
  range.current = { start, end };

  const show = useCallback((f: number) => {
    const r = range.current;
    const clamped = Math.max(r.start, Math.min(r.end, f));
    frameRef.current = clamped;
    el.current?.seek(Math.round(clamped));
    setFrame(clamped);
    onFrame?.(Math.round(clamped));
  }, [onFrame]);

  // Load the replay into the viewer.
  useEffect(() => {
    let cancelled = false;
    setError(null);
    setLoaded(null);
    setPlaying(false);
    (async () => {
      try {
        await loadViewer();
        const buf = await api.replayBytes(replay);
        if (cancelled || !el.current) return;
        await el.current.load(new Uint8Array(buf), range.current.start, range.current.start + 1);
        if (cancelled) return;
        setLoaded(replay);
        show(range.current.start);
        if (autoPlay) setPlaying(true);
      } catch (e) {
        if (cancelled) return;
        const msg = String((e as Error)?.message ?? e).replace("Use Game preview.", "").replace("Switch to Game preview.", "").trim();
        setError(msg);
        console.warn("fast preview:", msg);
        onError?.(msg);
      }
    })();
    // Free the replay and animations when the preview closes; it reloads in about a second.
    return () => { cancelled = true; el.current?.unload ? el.current.unload() : el.current?.cancel?.(); };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [replay]);

  // Keep the playhead inside the range when the range changes.
  useEffect(() => {
    if (!loaded) return;
    if (frameRef.current < start || frameRef.current > end) show(start);
  }, [start, end, loaded, show]);

  useEffect(() => {
    if (seek && loaded) { setPlaying(false); show(seek.frame); }
  }, [seek, loaded, show]);

  // Playback at 60 fps, looping over the range.
  useEffect(() => {
    if (!playing || !loaded) return;
    let raf = 0;
    let last = performance.now();
    let shown = Math.round(frameRef.current);
    const tick = (now: number) => {
      const dt = Math.min(0.1, (now - last) / 1000);
      last = now;
      let f = frameRef.current + dt * FPS;
      const r = range.current;
      if (f >= r.end) f = r.start;
      frameRef.current = f;
      if (Math.round(f) !== shown) {
        shown = Math.round(f);
        el.current?.seek(shown);
        setFrame(f);
        onFrame?.(shown);
      }
      raf = requestAnimationFrame(tick);
    };
    raf = requestAnimationFrame(tick);
    return () => cancelAnimationFrame(raf);
  }, [playing, loaded, onFrame]);

  const toggle = useCallback(() => {
    if (!loaded) return;
    if (!playing && frameRef.current >= range.current.end - 1) show(range.current.start);
    setPlaying((p) => !p);
  }, [loaded, playing, show]);
  const step = useCallback((frames: number) => {
    if (!loaded) return;
    setPlaying(false);
    show(Math.round(frameRef.current) + frames);
  }, [loaded, show]);
  usePlayerKeys(toggle, step);

  return (
    <div className="player fast">
      <div className="screen" onClick={toggle}>
        <fast-replay ref={(n: HTMLElement | null) => { el.current = n as FastEl | null; }} className="fast-el" />
        {!loaded && !error && <div className="screen-note">Loading preview…</div>}
        {error && <div className="screen-note">{error}</div>}
        {badge && <span className="screen-badge">{badge}</span>}
      </div>
      <Controls playing={playing} onToggle={toggle} pos={(frame - start) / FPS} len={(end - start) / FPS}
        onSeek={(t) => { setPlaying(false); show(start + t * FPS); }}>
        {children}
      </Controls>
    </div>
  );
}
