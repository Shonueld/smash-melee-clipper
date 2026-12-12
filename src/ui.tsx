import { ReactNode, createContext, useContext } from "react";
import { BUTTONS, PORT_COLORS, PlayerSummary, comboLabel } from "./api";

const paths: Record<string, string> = {
  library: "M4 5h16M4 12h16M4 19h10",
  games: "M7 4h10a3 3 0 0 1 3 3v10a3 3 0 0 1-3 3H7a3 3 0 0 1-3-3V7a3 3 0 0 1 3-3zM9 9v6l5-3z",
  film: "M4 6h16v12H4zM8 6v12M16 6v12M4 10h4M16 10h4M4 14h4M16 14h4",
  settings: "M12 15a3 3 0 1 0 0-6 3 3 0 0 0 0 6zM19 12a7 7 0 0 0-.1-1.2l2-1.6-2-3.4-2.4 1a7 7 0 0 0-2-1.2L14 3h-4l-.5 2.6a7 7 0 0 0-2 1.2l-2.4-1-2 3.4 2 1.6A7 7 0 0 0 5 12c0 .4 0 .8.1 1.2l-2 1.6 2 3.4 2.4-1a7 7 0 0 0 2 1.2L10 21h4l.5-2.6a7 7 0 0 0 2-1.2l2.4 1 2-3.4-2-1.6c.1-.4.1-.8.1-1.2z",
  play: "M8 5v14l11-7z",
  star: "M12 3.5l2.6 5.3 5.9.9-4.3 4.1 1 5.8L12 16.9l-5.2 2.7 1-5.8L3.5 9.7l5.9-.9z",
  trash: "M5 7h14M10 7V4h4v3M7 7l1 13h8l1-13",
  back: "M15 5l-7 7 7 7",
  share: "M12 4v11M7 9l5-5 5 5M5 14v5h14v-5",
  download: "M12 4v11M7 10l5 5 5-5M5 19h14",
  check: "M5 12.5l4.5 4.5L19 7.5",
  plus: "M12 5v14M5 12h14",
  x: "M6 6l12 12M18 6L6 18",
  up: "M12 19V5M6 11l6-6 6 6",
  down: "M12 5v14M6 13l6 6 6-6",
  music: "M9 18V6l11-2v12M9 18a3 3 0 1 1-6 0 3 3 0 0 1 6 0zM20 16a3 3 0 1 1-6 0 3 3 0 0 1 6 0z",
  musicOff: "M9 18V9M9 6l11-2v8M9 18a3 3 0 1 1-6 0 3 3 0 0 1 6 0zM3 3l18 18",
  folder: "M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z",
  copy: "M8 8h11v11H8zM5 16V5h11",
  scissors: "M6 9a3 3 0 1 0 0-6 3 3 0 0 0 0 6zM6 21a3 3 0 1 0 0-6 3 3 0 0 0 0 6zM8.1 7.9L20 20M8.1 16.1L20 4",
  minimize: "M6 12h12",
  maximize: "M6 6h12v12H6z",
  flag: "M5 21V4M5 4h12l-2 4 2 4H5",
  more: "M5 12h.01M12 12h.01M19 12h.01",
  dup: "M9 9h11v11H9zM5 15V4h11",
  pause: "M8 5v14M16 5v14",
  volume: "M4 9v6h4l5 4V5L8 9zM16 9a4 4 0 0 1 0 6M18.5 6.5a8 8 0 0 1 0 11",
  mute: "M4 9v6h4l5 4V5L8 9zM16 9l5 6M21 9l-5 6",
  fullscreen: "M4 9V4h5M20 9V4h-5M4 15v5h5M20 15v5h-5",
  bolt: "M13 3L5 14h6l-1 7 8-11h-6z",
  alert: "M12 8v5M12 16.5h.01M10.3 4.2L2.8 17.5A2 2 0 0 0 4.5 20.5h15a2 2 0 0 0 1.7-3L13.7 4.2a2 2 0 0 0-3.4 0z",
  refresh: "M20 11a8 8 0 1 0-2.3 5.7M20 5v6h-6",
};

export function Icon({ name, size = 16, fill = false }: { name: keyof typeof paths | string; size?: number; fill?: boolean }) {
  return (
    <svg width={size} height={size} viewBox="0 0 24 24" fill={fill ? "currentColor" : "none"} stroke="currentColor" strokeWidth={1.7} strokeLinecap="round" strokeLinejoin="round" aria-hidden>
      <path d={paths[name] ?? ""} />
    </svg>
  );
}

export function Toggle({ checked, onChange, label, hint }: { checked: boolean; onChange: (v: boolean) => void; label: ReactNode; hint?: ReactNode }) {
  return (
    <label className="toggle-row">
      <span className="toggle-text">
        <span>{label}</span>
        {hint && <small>{hint}</small>}
      </span>
      <button type="button" role="switch" aria-checked={checked} className={`switch ${checked ? "on" : ""}`} onClick={() => onChange(!checked)}>
        <span />
      </button>
    </label>
  );
}

/** "Fox vs Falco" with port-colored dots. */
export function Matchup({ players, compact }: { players: PlayerSummary[]; compact?: boolean }) {
  return (
    <span className="matchup">
      {players.map((p, i) => (
        <span key={p.port} className="mu-player">
          {i > 0 && <span className="mu-vs">vs</span>}
          <span className="port-dot" style={{ background: PORT_COLORS[p.port - 1] }} />
          <span className="mu-char">{p.character}</span>
          {!compact && p.name && !p.name.startsWith("Port ") && <span className="mu-name">{p.name}</span>}
        </span>
      ))}
    </span>
  );
}

/** Thumbnail stand-in for a clip with no exported video: character names in port colors. */
export function ClipArt({ players }: { players: PlayerSummary[] }) {
  return (
    <span className="clip-art">
      <span className="clip-art-names">
        {players.map((p) => (
          <span key={p.port} style={{ color: PORT_COLORS[p.port - 1] }}>{p.character}</span>
        ))}
      </span>
    </span>
  );
}

const DPAD_ARM: Record<string, { x: number; y: number; width: number; height: number }> = {
  up: { x: 6.5, y: 1, width: 5, height: 5.5 },
  down: { x: 6.5, y: 11.5, width: 5, height: 5.5 },
  left: { x: 1, y: 6.5, width: 5.5, height: 5 },
  right: { x: 11.5, y: 6.5, width: 5.5, height: 5 },
};
// Small arrow inside the pressed arm, pointing outward.
const DPAD_ARROW: Record<string, string> = {
  up: "M9 2.4l2 2.6H7z",
  down: "M9 15.6l2-2.6H7z",
  left: "M2.4 9l2.6-2v4z",
  right: "M15.6 9l-2.6-2v4z",
};

/** One GameCube button drawn the way it looks on the controller. */
export function Glyph({ bit, off }: { bit: number; off?: boolean }) {
  const b = BUTTONS.find((x) => x.bit === bit);
  if (!b) return null;
  const dpad = ({ 0x0008: "up", 0x0004: "down", 0x0001: "left", 0x0002: "right" } as Record<number, string>)[bit];
  if (dpad) {
    return (
      <span className={`gc gc-dpad ${off ? "off" : ""}`} title={b.label} aria-label={b.label}>
        <svg width="22" height="22" viewBox="0 0 18 18" aria-hidden>
          <path className="gc-dpad-body" d="M6.5 1h5v5.5H17v5h-5.5V17h-5v-5.5H1v-5h5.5z" />
          <rect className="gc-dpad-lit" {...DPAD_ARM[dpad]} />
          <path className="gc-dpad-arrow" d={DPAD_ARROW[dpad]} />
        </svg>
      </span>
    );
  }
  const kind = b.short.toLowerCase();
  return <span className={`gc gc-${kind} ${off ? "off" : ""}`} title={b.label} aria-label={b.label}>{kind === "start" ? "Start" : b.short}</span>;
}

/** The clip combo as controller buttons. */
export function Combo({ mask }: { mask: number }) {
  const bits = BUTTONS.filter((b) => mask & b.bit).map((b) => b.bit);
  if (!bits.length) return <span className="muted">{comboLabel(mask)}</span>;
  return (
    <span className="combo" title={comboLabel(mask)}>
      {bits.map((bit) => <Glyph key={bit} bit={bit} />)}
    </span>
  );
}

/** Secondary details shown side by side, separated by space rather than dots. */
export function Meta({ children, className = "" }: { children: ReactNode; className?: string }) {
  return <span className={`meta ${className}`}>{children}</span>;
}

// ---------- toasts ----------

export interface Toast {
  id: number;
  text: string;
  tone?: "ok" | "error" | "info";
}

export const ToastContext = createContext<(text: string, tone?: Toast["tone"]) => void>(() => {});
export const useToast = () => useContext(ToastContext);

export function errText(e: unknown): string {
  return typeof e === "string" ? e : e instanceof Error ? e.message : JSON.stringify(e);
}
