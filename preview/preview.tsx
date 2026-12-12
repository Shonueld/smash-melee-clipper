// Design preview with mocked backend. Not part of the app build.
import { mockIPC, mockWindows } from "@tauri-apps/api/mocks";

const P = (port: number, character: string, characterId: number, name = "", code = "") => ({ port, character, characterId, costume: 0, name, code });
const games = [
  { replay: "C:/Users/you/Documents/Slippi/Game_20261209T221455.slp", stage: "Battlefield", stageId: 31, players: [P(1, "Fox", 2, "me", "ME#123"), P(2, "Marth", 9, "kenny", "KEN#88")], lastFrame: 10340, playedAt: new Date(Date.now() - 3.6e6).toISOString() },
  { replay: "C:/Users/you/Documents/Slippi/Game_20261209T220210.slp", stage: "Final Destination", stageId: 32, players: [P(1, "Fox", 2, "me", "ME#123"), P(2, "Jigglypuff", 15, "puffguy", "PUFF#1")], lastFrame: 8120, playedAt: new Date(Date.now() - 4.2e6).toISOString() },
  { replay: "C:/Users/you/Documents/Slippi/Game_20261209T214500.slp", stage: "Yoshi's Story", stageId: 8, players: [P(1, "Falco", 20, "me", "ME#123"), P(2, "Sheik", 19, "nana", "NANA#3")], lastFrame: 6400, playedAt: new Date(Date.now() - 8.2e6).toISOString() },
  { replay: "C:/Users/you/Documents/Slippi/Game_20261208T201000.slp", stage: "Pokémon Stadium", stageId: 3, players: [P(1, "Captain Falcon", 0, "me", "ME#123"), P(2, "Peach", 12, "", "")], lastFrame: 12000, playedAt: new Date(Date.now() - 9e7).toISOString() },
];
const mk = (i: number, g: any, title: string, mark: number, extra: any = {}) => ({
  id: `clip-${i}-xxxxxxxx`, title, createdAt: g.playedAt, source: "combo", replay: g.replay, game: g,
  markFrame: mark, startFrame: mark - 900, endFrame: mark + 120, muteMusic: false, favorite: false, video: null, videoKey: null, ...extra,
});
const clips = [
  mk(1, games[0], "Fox vs Marth, 6-hit combo, 64%, kill", 5200, { favorite: true, highlight: { kind: "combo", attacker: 0, victim: 1, moves: 6, damage: 64, didKill: true, startFrame: 4500, endFrame: 5000, peakFrame: 4900 } }),
  mk(2, games[0], "Shine spike off the top", 9100, { muteMusic: true, highlight: { kind: "combo", attacker: 0, victim: 1, moves: 3, damage: 21, didKill: true, startFrame: 8800, endFrame: 9000, peakFrame: 8990 } }),
  mk(3, games[1], "Fox vs Jigglypuff on Final Destination", 7900, { source: "gameEnd" }),
  mk(4, games[2], "Falco vs Sheik on Yoshi's Story", 3000, { video: "C:/x/old.mp4", videoKey: "other" }),
  mk(5, games[3], "Knee of justice", 11000, { source: "manual", favorite: true }),
];
const sugg = [
  { id: "s1", title: "Fox vs Marth, 5-hit punish, 53%, kill", game: games[0], startFrame: 1431, endFrame: 1979, highlight: { kind: "conversion", attacker: 0, victim: 1, moves: 5, damage: 53, didKill: true, startFrame: 10491, endFrame: 10934, peakFrame: 10847 } },
  { id: "s2", title: "Fox vs Jigglypuff, 7-hit punish, 63%", game: games[1], startFrame: 2168, endFrame: 2768, highlight: { kind: "conversion", attacker: 0, victim: 1, moves: 7, damage: 63, didKill: false, startFrame: 2228, endFrame: 2753, peakFrame: 2559 } },
];
const settings = {
  replayDir: "C:\\Users\\you\\Documents\\Slippi", dolphinPath: "C:\\Users\\you\\AppData\\Roaming\\Slippi Launcher\\playback\\Slippi Dolphin.exe",
  isoPath: "C:\\Games\\Melee.iso", ffmpegPath: "", libraryDir: "C:\\Users\\you\\Documents\\Melee Clipper",
  comboButtons: 0x0070, holdFrames: 1, secondsBefore: 15, secondsAfter: 2, myConnectCode: "ME#123, ALT#456", endOfGameGrace: true,
  notifyOnClip: false, soundOnClip: true, startMinimized: false, videoBackend: "D3D", resolution: "1080p",
  widescreen: false, hideHud: false, showPlayerNames: false, disableScreenShake: false, discordWebhook: "", discordWebhooks: [{ name: "Friends", url: "https://discord.com/api/webhooks/1/a" }, { name: "Netplay club", url: "https://discord.com/api/webhooks/2/b" }], shareName: "", comboClipAuto: false, conversionClipAuto: true, setupDone: new URLSearchParams(location.search).get("setup") == null, checkUpdates: true, skippedUpdate: "", suggestHighlights: true, tourDone: new URLSearchParams(location.search).get("tour") == null,
  quality: "high", removeMusicDefault: false, clipMode: "fixed", timedEnabled: true, comboClipEnabled: true,
  comboClipButtons: 0x0071, comboClipHold: 20,
  comboFilter: { portFilter: [1,2,3,4], nameTags: [], fuzzyNameTags: true, characterFilter: [], minComboLength: 1,
    minComboPercent: 0, perCharacterMinPercent: [], comboMustKill: false, excludeCpus: false, excludeChainGrabs: false,
    chainGrabbers: [9,12,13,22], chainGrabThreshold: 0.8, excludeWobbles: false, wobbleThreshold: 8,
    excludeLargeHits: false, largeHitThreshold: 0.8, oneVsOneOnly: false, sequence: [], sequenceMode: "include" },
  conversionClipEnabled: true, conversionClipButtons: 0x0002, conversionClipHold: 20,
  conversionFilter: { portFilter: [1,2,3,4], nameTags: [], fuzzyNameTags: true, characterFilter: [], minComboLength: 1,
    minComboPercent: 0, perCharacterMinPercent: [], comboMustKill: false, excludeCpus: false, excludeChainGrabs: false,
    chainGrabbers: [9,12,13,22], chainGrabThreshold: 0.8, excludeWobbles: false, wobbleThreshold: 8,
    excludeLargeHits: false, largeHitThreshold: 0.8, oneVsOneOnly: false, sequence: [], sequenceMode: "include" },
};
function timeline(last: number) {
  const step = 4;
  const players = [0, 1].map((k) => {
    const percent: number[] = []; const stockLost: number[] = []; let pct = 0;
    for (let f = -123, i = 0; f <= last; f += step, i++) {
      if (f > 0 && Math.random() < 0.03) pct += Math.random() * 14;
      if (pct > (k ? 120 : 95) && Math.random() < 0.01) { pct = 0; stockLost.push(f); }
      percent.push(pct);
    }
    return { port: k + 1, character: k ? "Marth" : "Fox", percent, stockLost };
  });
  return { firstFrame: -123, lastFrame: last, step, players };
}
(globalThis as any).__MC_ZIPS__ = "https://raw.githubusercontent.com/gcpreston/slippi-viewer/38d054fccd1d8fd417e9f203bf38f10545f8c912/public/";
for (const c of clips as any[]) { c.video = "C:/x/v.mp4"; c.videoKey = `${c.replay}:${c.startFrame}:${c.endFrame}:${c.muteMusic}:x`; c.master = { path: c.video, startFrame: c.startFrame, endFrame: c.endFrame, muteMusic: c.muteMusic, current: true }; }
if (location.search.includes("readme")) {
  // For README screenshots: every clip from the sample replay (Fox vs Mario on
  // Battlefield), with thumbnails taken from the fast preview.
  const opp = [["kenny", "KEN#88"], ["puffguy", "PUFF#1"], ["nana", "NANA#3"], ["marioman", "MAR#42"], ["kenny", "KEN#88"], ["ledgedash", "LD#7"]];
  const names = [["6-hit combo, 64%, kill", 6, 64, true], ["4-hit combo, 48%", 4, 48, false], ["5-hit punish, 71%, kill", 5, 71, true],
    ["3-hit combo, 38%, kill", 3, 38, true], ["7-hit punish, 82%", 7, 82, false], ["4-hit combo, 55%, kill", 4, 55, true]] as const;
  clips.length = 0;
  sugg.length = 0;
  names.forEach(([t, moves, dmg, kill], i) => {
    const g = { ...games[0], players: [P(1, "Fox", 2, "me", "ME#123"), P(2, "Mario", 8, opp[i][0], opp[i][1])], playedAt: new Date(Date.now() - (i + 1) * 1.1e6).toISOString() };
    if (i === 0) games[0] = g;
    clips.push(mk(i + 1, g, `Fox vs Mario, ${t}`, 1900, { favorite: i === 0 || i === 3, thumb: `/preview/thumbs/t${i}.jpg`, highlight: { kind: t.includes("punish") ? "conversion" : "combo", attacker: 0, victim: 1, moves, damage: dmg, didKill: kill, startFrame: 1500, endFrame: 1880, peakFrame: 1800 } }) as any);
    (clips[i] as any).startFrame = 1431;
    (clips[i] as any).endFrame = 1979;
  });
  sugg.push({ id: "s1", title: "Fox vs Mario, 5-hit punish, 53%, kill", game: games[0], startFrame: 1431, endFrame: 1979, highlight: { kind: "conversion", attacker: 0, victim: 1, moves: 5, damage: 53, didKill: true, startFrame: 1491, endFrame: 1934, peakFrame: 1847 } } as any);
  for (const c of clips as any[]) { c.video = "C:/x/v.mp4"; c.videoKey = `${c.replay}:${c.startFrame}:${c.endFrame}:${c.muteMusic}:x`; c.master = { path: c.video, startFrame: c.startFrame, endFrame: c.endFrame, muteMusic: c.muteMusic, current: true }; }
}
if (!location.search.includes("readme")) for (let i = 0; i < 7; i++) clips.push({ ...(clips[i % 5] as any), id: `extra-${i}-xxxxxxxx` });
{ const c: any = clips[1]; c.video = "C:/x/fresh.mp4"; c.videoKey = `${c.replay}:${c.startFrame}:${c.endFrame}:${c.muteMusic}:x`; c.master = { path: c.video, startFrame: c.startFrame, endFrame: c.endFrame, muteMusic: c.muteMusic, current: true }; }
mockWindows("main");
mockIPC((cmd, args: any) => {
  switch (cmd) {
    case "get_settings": return settings;
    case "save_settings": Object.assign(settings, args.settings); return null;
    case "detect_paths": return { replayDir: settings.replayDir, dolphinPath: settings.dolphinPath, isoPath: null };
    case "check_update": return new URLSearchParams(location.search).get("update") != null ? { version: "0.7.1", notes: "- Faster combo detection\n- Fixed the Games tab scroll", url: "", size: 0, sha256: null, page: "" } : null;
    case "pending_crash": return new URLSearchParams(location.search).get("crash") != null ? { path: "x", text: "Melee Clipper 0.7.0\nOS: windows\nAt: src/watcher.rs:212\n\nindex out of bounds", log: "" } : null;
    case "app_version": return "0.9.0";
    case "my_name": return "Shon";
    case "log_file": return "C:/x.log";
    case "health": return { replayDir: true, dolphin: true, iso: true, ffmpeg: null };
    case "get_library": return { clips, recentGames: games, suggestions: sugg };
    case "keep_suggestion": { const x = sugg.shift()!; const c = mk(20, x.game, x.title, x.endFrame); clips.unshift(c); return c; }
    case "dismiss_suggestion": { const k = sugg.findIndex((x) => x.id === args.id); if (k >= 0) sugg.splice(k, 1); return null; }
    case "export_preset": return new Promise((r) => setTimeout(() => r("C:/Users/you/Documents/Melee Clipper/exports/Fox vs Marth (Shorts).mp4"), 800));
    case "clip_timeline": return timeline(10340);
    case "update_clip": { const c = clips.find((x) => x.id === args.id)!; Object.assign(c, Object.fromEntries(Object.entries(args.patch).filter(([, v]) => v != null))); return c; }
    case "list_combo_videos": return [];
    case "game_timeline": return timeline(5000);
    case "replay_bytes": return fetch("/preview/sample.slp").then((r) => r.arrayBuffer());
    case "set_editing": return null;
    case "clip_range": { const c = mk(9, games[2], "Picked moment", args.endFrame); c.startFrame = args.startFrame; clips.unshift(c); return c; }
    case "plugin:event|listen": return 1;
    case "plugin:autostart|is_enabled": return true;
    default: return null;
  }
}, { shouldMockEvents: true });
(window as any).__emitStatus = true;
(window as any).__TAURI_INTERNALS__.convertFileSrc = (p: string) => (p.endsWith(".mp4") ? "/preview/sample.mp4" : p.startsWith("/preview/") ? p : p.endsWith(".jpg") ? "/preview/thumb.jpg" : p);
if (location.search.includes("thumbs")) for (const c of clips as any[]) c.thumb = "C:/x/t.jpg";
await import("../src/main");
const { emit } = await import("@tauri-apps/api/event");
setTimeout(() => emit("watch", { kind: "status", watching: true, dir: settings.replayDir, error: null, live: null }), 300);
