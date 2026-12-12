import { invoke, convertFileSrc } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

export interface PlayerSummary {
  port: number;
  character: string;
  characterId: number;
  costume: number;
  name: string;
  code: string;
}

export interface GameSummary {
  replay: string;
  stage: string;
  stageId: number;
  players: PlayerSummary[];
  lastFrame: number;
  playedAt: string;
}

export type ClipSource = "combo" | "gameEnd" | "manual" | "auto";

export interface Clip {
  id: string;
  title: string;
  createdAt: string;
  source: ClipSource;
  replay: string;
  game: GameSummary;
  markFrame: number;
  startFrame: number;
  endFrame: number;
  muteMusic: boolean;
  favorite: boolean;
  video: string | null;
  videoKey: string | null;
  master?: Master | null;
  thumb?: string | null;
  highlight?: Highlight | null;
}

/** The combo or punish a clip shows. Ports are indexes (0-3). */
export interface Highlight {
  kind: "combo" | "conversion";
  attacker: number;
  victim: number;
  moves: number;
  damage: number;
  didKill: boolean;
  startFrame: number;
  endFrame: number;
  peakFrame: number;
}

/** A highlight found after a game that nobody clipped. */
export interface Suggestion {
  id: string;
  title: string;
  game: GameSummary;
  startFrame: number;
  endFrame: number;
  highlight: Highlight;
}

/** The full Dolphin render of a clip. Trims inside it are cut, not re-rendered. */
export interface Master {
  path: string;
  startFrame: number;
  endFrame: number;
  muteMusic: boolean;
  /** The file exists and has the clip's music setting. */
  current: boolean;
  /** Rendered with different video settings (resolution, quality, look) than now. */
  outdated: boolean;
}

/** The full render covers this trim, so it can play (and export) without Dolphin. */
export function coveringMaster(c: Clip): Master | null {
  const m = c.master;
  return m && m.current && m.muteMusic === c.muteMusic && m.startFrame <= c.startFrame && c.endFrame <= m.endFrame ? m : null;
}

export interface LibraryData {
  clips: Clip[];
  recentGames: GameSummary[];
  suggestions: Suggestion[];
}

export interface Settings {
  replayDir: string;
  dolphinPath: string;
  isoPath: string;
  ffmpegPath: string;
  libraryDir: string;
  comboButtons: number;
  holdFrames: number;
  secondsBefore: number;
  secondsAfter: number;
  removeMusicDefault: boolean;
  clipMode: string;
  timedEnabled: boolean;
  comboClipEnabled: boolean;
  comboClipAuto: boolean;
  comboClipButtons: number;
  comboClipHold: number;
  comboFilter: ComboFilter;
  conversionClipEnabled: boolean;
  conversionClipAuto: boolean;
  conversionClipButtons: number;
  conversionClipHold: number;
  conversionFilter: ComboFilter;
  myConnectCode: string;
  endOfGameGrace: boolean;
  notifyOnClip: boolean;
  soundOnClip: boolean;
  startMinimized: boolean;
  autoRender: boolean;
  renderDuringGames: boolean;
  renderWindow: string;
  settingsVersion: number;
  videoBackend: string;
  resolution: string;
  quality: string;
  widescreen: boolean;
  hideHud: boolean;
  showPlayerNames: boolean;
  disableScreenShake: boolean;
  discordWebhook: string;
  discordWebhooks: Webhook[];
  shareName: string;
  setupDone: boolean;
  checkUpdates: boolean;
  skippedUpdate: string;
  suggestHighlights: boolean;
  tourDone: boolean;
}

export interface Webhook {
  name: string;
  url: string;
}

export interface Update {
  version: string;
  notes: string;
  url: string;
  size: number;
  sha256: string | null;
  page: string;
}

export interface Detected {
  replayDir: string | null;
  dolphinPath: string | null;
  isoPath: string | null;
}

export interface CrashReport {
  path: string;
  text: string;
  log: string;
}

/** Which combos or conversions count. */
export interface ComboFilter {
  portFilter: number[];
  nameTags: string[];
  fuzzyNameTags: boolean;
  characterFilter: number[];
  minComboLength: number;
  minComboPercent: number;
  perCharacterMinPercent: { character: number; percent: number }[];
  comboMustKill: boolean;
  excludeCpus: boolean;
  excludeChainGrabs: boolean;
  chainGrabbers: number[];
  chainGrabThreshold: number;
  excludeWobbles: boolean;
  wobbleThreshold: number;
  excludeLargeHits: boolean;
  largeHitThreshold: number;
  oneVsOneOnly: boolean;
  sequence: number[];
  sequenceMode: string;
}

export const CHARACTERS = [
  "Captain Falcon", "Donkey Kong", "Fox", "Mr. Game & Watch", "Kirby", "Bowser", "Link", "Luigi", "Mario", "Marth",
  "Mewtwo", "Ness", "Peach", "Pikachu", "Ice Climbers", "Jigglypuff", "Samus", "Yoshi", "Zelda", "Sheik", "Falco",
  "Young Link", "Dr. Mario", "Roy", "Pichu", "Ganondorf",
];

/** slippi-js move ids (lastAttackLanded). */
export const MOVES: [number, string][] = [
  [2, "Jab 1"], [3, "Jab 2"], [4, "Jab 3"], [5, "Rapid jabs"], [6, "Dash attack"], [7, "Forward tilt"], [8, "Up tilt"],
  [9, "Down tilt"], [10, "Forward smash"], [11, "Up smash"], [12, "Down smash"], [13, "Neutral air"], [14, "Forward air"],
  [15, "Back air"], [16, "Up air"], [17, "Down air"], [18, "Neutral B"], [19, "Side B"], [20, "Up B"], [21, "Down B"],
  [50, "Getup attack"], [51, "Getup attack (slow)"], [52, "Pummel"], [53, "Forward throw"], [54, "Back throw"],
  [55, "Up throw"], [56, "Down throw"], [61, "Edge attack (slow)"], [62, "Edge attack"], [1, "Other"],
];

export interface Health {
  replayDir: boolean;
  dolphin: boolean;
  iso: boolean;
  ffmpeg: string | null;
}

export interface Timeline {
  firstFrame: number;
  lastFrame: number;
  step: number;
  players: { port: number; character: string; percent: number[]; stockLost: number[] }[];
}

export interface VideoFile {
  path: string;
  name: string;
  size: number;
  modified: string;
}

export type WatchEvent =
  | { kind: "status"; watching: boolean; dir: string; error: string | null; live: { stage: string; players: string[]; frame: number; marks: number } | null }
  | { kind: "marked"; frame: number; endOfGame: boolean }
  | { kind: "clipsSaved"; count: number; title: string }
  | { kind: "libraryChanged" };

export interface Job {
  id: string;
  label: string;
  progress: number;
  done: boolean;
}

export type ExportPreset = "x" | "discord" | "shorts";
export const PRESETS: { id: ExportPreset; label: string; hint: string }[] = [
  { id: "x", label: "X / Twitter", hint: "1080p H.264, fits X's limits" },
  { id: "discord", label: "Discord", hint: "Under 10 MB, for free accounts" },
  { id: "shorts", label: "Shorts / TikTok", hint: "Vertical 1080×1920" },
];

/** The other player in a 1v1, from my connect code (or the highlight's victim). */
export function opponentOf(players: PlayerSummary[], code: string | undefined, h?: Highlight | null): PlayerSummary | undefined {
  if (h) return players.find((p) => p.port === h.victim + 1);
  const mine = myPlayers(players, code);
  return players.find((p) => !mine.includes(p)) ?? (players.length === 2 ? players[1] : undefined);
}

export const api = {
  settings: () => invoke<Settings>("get_settings"),
  saveSettings: (settings: Settings) => invoke<void>("save_settings", { settings }),
  health: () => invoke<Health>("health"),
  downloadFfmpeg: () => invoke<string>("download_ffmpeg"),
  library: () => invoke<LibraryData>("get_library"),
  updateClip: (id: string, patch: Partial<Pick<Clip, "title" | "startFrame" | "endFrame" | "muteMusic" | "favorite">>) =>
    invoke<Clip>("update_clip", { id, patch }),
  deleteClip: (id: string) => invoke<void>("delete_clip", { id }),
  duplicateClip: (id: string) => invoke<Clip>("duplicate_clip", { id }),
  clipGame: (replay: string, markFrame?: number) => invoke<Clip>("clip_game", { replay, markFrame }),
  importReplay: (path: string) => invoke<GameSummary>("import_replay", { path }),
  timeline: (id: string) => invoke<Timeline>("clip_timeline", { id }),
  gameTimeline: (replay: string) => invoke<Timeline>("game_timeline", { replay }),
  clipRange: (replay: string, startFrame: number, endFrame: number) => invoke<Clip>("clip_range", { replay, startFrame, endFrame }),
  replayBytes: (path: string) => invoke<ArrayBuffer>("replay_bytes", { path }),
  setEditing: (id: string | null) => invoke<void>("set_editing", { id }),
  setAllMusic: (mute: boolean) => invoke<number>("set_all_music", { mute }),
  dragIcon: () => invoke<string>("drag_icon"),
  watch: (ids: string[]) => invoke<void>("watch_clips", { ids }),
  exportClip: (id: string, rerender = false) => invoke<string>("export_clip", { id, rerender }),
  closeToTray: () => invoke<void>("close_to_tray"),
  comboVideo: (ids: string[], title: string) => invoke<string>("make_combo_video", { ids, title }),
  comboVideos: () => invoke<VideoFile[]>("list_combo_videos"),
  deleteVideo: (path: string) => invoke<void>("delete_video", { path }),
  shareDiscord: (path: string, message: string, webhook: number) => invoke<void>("share_discord", { path, message, webhook }),
  myName: () => invoke<string>("my_name"),
  copyVideo: (path: string) => invoke<void>("copy_video", { path }),
  keepSuggestion: (id: string) => invoke<Clip>("keep_suggestion", { id }),
  dismissSuggestion: (id: string) => invoke<void>("dismiss_suggestion", { id }),
  exportPreset: (id: string, preset: ExportPreset) => invoke<string>("export_preset", { id, preset }),
  detectPaths: () => invoke<Detected>("detect_paths"),
  checkUpdate: () => invoke<Update | null>("check_update"),
  installUpdate: (update: Update) => invoke<void>("install_update", { update }),
  pendingCrash: () => invoke<CrashReport | null>("pending_crash"),
  dismissCrash: (path: string) => invoke<void>("dismiss_crash", { path }),
  logFile: () => invoke<string>("log_file"),
  version: () => invoke<string>("app_version"),
  repo: () => invoke<string>("repo"),
  onWatch: (cb: (e: WatchEvent) => void) => listen<WatchEvent>("watch", (e) => cb(e.payload)),
  onJob: (cb: (j: Job) => void) => listen<Job>("job", (e) => cb(e.payload)),
  onRenderFailed: (cb: (f: { id: string; title: string; error: string }) => void) =>
    listen<{ id: string; title: string; error: string }>("render-failed", (e) => cb(e.payload)),
};

export const fileUrl = (p: string) => convertFileSrc(p);

// ---------- formatting helpers ----------

export const FPS = 60;
export const FIRST_FRAME = -123;

/** The connect codes in the settings field (comma separated, for alt accounts). */
export function codes(list: string | undefined): string[] {
  return (list ?? "").split(/[,;\s]+/).map((c) => c.trim().toUpperCase()).filter(Boolean);
}

/** The user's own players in a game, found by connect code (all players if none match). */
export function myPlayers(players: PlayerSummary[], code: string | undefined): PlayerSummary[] {
  const cs = codes(code);
  if (!cs.length) return players;
  const mine = players.filter((p) => cs.includes(p.code.toUpperCase()));
  return mine.length ? mine : players;
}

/** Game clock from a frame number, as m:ss (frame 0 is "GO"). */
export function clock(frame: number): string {
  const s = Math.max(0, Math.floor(frame / FPS));
  return `${Math.floor(s / 60)}:${String(s % 60).padStart(2, "0")}`;
}

export function seconds(frames: number): string {
  return `${(frames / FPS).toFixed(1)}s`;
}

export function ago(iso: string): string {
  const d = (Date.now() - new Date(iso).getTime()) / 1000;
  if (d < 60) return "just now";
  if (d < 3600) return `${Math.floor(d / 60)}m ago`;
  if (d < 86400) return `${Math.floor(d / 3600)}h ago`;
  if (d < 86400 * 7) return `${Math.floor(d / 86400)}d ago`;
  return new Date(iso).toLocaleDateString(undefined, { month: "short", day: "numeric" });
}

export function bytes(n: number): string {
  if (n < 1024 * 1024) return `${Math.round(n / 1024)} KB`;
  return `${(n / 1024 / 1024).toFixed(1)} MB`;
}

export const PORT_COLORS = ["#f15a55", "#5a8cf5", "#f2c230", "#3fbf6b"];

export const BUTTONS: { bit: number; label: string; short: string }[] = [
  { bit: 0x0040, label: "L", short: "L" },
  { bit: 0x0020, label: "R", short: "R" },
  { bit: 0x0010, label: "Z", short: "Z" },
  { bit: 0x0100, label: "A", short: "A" },
  { bit: 0x0200, label: "B", short: "B" },
  { bit: 0x0400, label: "X", short: "X" },
  { bit: 0x0800, label: "Y", short: "Y" },
  { bit: 0x1000, label: "Start", short: "Start" },
  { bit: 0x0008, label: "D-pad Up", short: "D↑" },
  { bit: 0x0004, label: "D-pad Down", short: "D↓" },
  { bit: 0x0001, label: "D-pad Left", short: "D←" },
  { bit: 0x0002, label: "D-pad Right", short: "D→" },
];

export function comboLabel(mask: number): string {
  const names = BUTTONS.filter((b) => mask & b.bit).map((b) => b.short);
  return names.length ? names.join(" + ") : "No combo set";
}

/** A short, quiet two-note chime to confirm a clip mark. */
export function chime() {
  try {
    const ctx = new AudioContext();
    const now = ctx.currentTime;
    [880, 1318.5].forEach((f, i) => {
      const o = ctx.createOscillator();
      const g = ctx.createGain();
      o.type = "sine";
      o.frequency.value = f;
      g.gain.setValueAtTime(0, now + i * 0.09);
      g.gain.linearRampToValueAtTime(0.12, now + i * 0.09 + 0.01);
      g.gain.exponentialRampToValueAtTime(0.0001, now + i * 0.09 + 0.25);
      o.connect(g).connect(ctx.destination);
      o.start(now + i * 0.09);
      o.stop(now + i * 0.09 + 0.3);
    });
    setTimeout(() => ctx.close(), 800);
  } catch {
    /* audio unavailable */
  }
}
