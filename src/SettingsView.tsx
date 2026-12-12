import { useEffect, useState } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import { disable, enable, isEnabled } from "@tauri-apps/plugin-autostart";
import { api, Health, Settings, Update } from "./api";
import { openUrl, revealItemInDir } from "@tauri-apps/plugin-opener";
import { UpdatePrompt } from "./Prompts";
import { errText, Icon, Toggle, useToast } from "./ui";
import { ClipButtonSettings, SettingsTabs, SharedClipSettings, Tab } from "./ClipSettings";

export function SettingsView({ settings, health, onSaved }: { settings: Settings; health: Health | null; onSaved: (s: Settings) => void }) {
  const toast = useToast();
  const [s, setS] = useState(settings);
  const [autostart, setAutostart] = useState(false);
  const [downloading, setDownloading] = useState(false);
  useEffect(() => { isEnabled().then(setAutostart).catch(() => {}); }, []);

  const dirty = JSON.stringify(s) !== JSON.stringify(settings);
  const set = <K extends keyof Settings>(k: K, v: Settings[K]) => setS({ ...s, [k]: v });
  const [justSaved, setJustSaved] = useState(false);
  const save = async (next = s) => {
    try {
      await api.saveSettings(next); onSaved(next);
      setJustSaved(true); setTimeout(() => setJustSaved(false), 1600);
    } catch (e) { toast(errText(e), "error"); }
  };

  const pick = async (k: "replayDir" | "libraryDir" | "dolphinPath" | "isoPath" | "ffmpegPath", dir: boolean, ext?: string[]) => {
    const p = await open({ directory: dir, multiple: false, defaultPath: s[k] || undefined, filters: ext ? [{ name: ext.join(", "), extensions: ext }] : undefined });
    if (typeof p === "string") set(k, p);
  };

  const [tab, setTab] = useState<Tab>("general");
  const [version, setVersion] = useState("");
  const [checking, setChecking] = useState(false);
  const [checkNote, setCheckNote] = useState("");
  const [found, setFound] = useState<Update | null>(null);
  const [myName, setMyName] = useState("");
  useEffect(() => { api.version().then(setVersion); api.myName().then(setMyName).catch(() => {}); }, []);
  return (
    <div className="page settings">
      <div className="page-head">
        <div><h1>Settings</h1></div>
        <div className="head-actions">
          {dirty && <button className="btn ghost" onClick={() => setS(settings)}>Discard</button>}
          {justSaved && !dirty
            ? <span className="saved-note"><Icon name="check" size={14} /> Saved</span>
            : <button className="btn primary" disabled={!dirty} onClick={() => save()}>Save</button>}
        </div>
      </div>

      <SettingsTabs s={s} tab={tab} setTab={setTab} />

      {tab !== "general" ? <ClipButtonSettings s={s} set={set} setMany={(p) => setS({ ...s, ...p })} tab={tab} /> : <>
      <SharedClipSettings s={s} set={set} />

      <section>
        <h2>Folders and programs</h2>
        <PathRow label="Slippi replay folder" ok={health?.replayDir} value={s.replayDir} onPick={() => pick("replayDir", true)} onChange={(v) => set("replayDir", v)} />
        <PathRow label="Playback Dolphin" hint="Slippi Launcher installs it as playback\Slippi Dolphin.exe" ok={health?.dolphin} value={s.dolphinPath} onPick={() => pick("dolphinPath", false, ["exe", "AppImage", "app"])} onChange={(v) => set("dolphinPath", v)} />
        <PathRow label="Melee ISO" hint="NTSC 1.02" ok={health?.iso} value={s.isoPath} onPick={() => pick("isoPath", false, ["iso", "gcm", "ciso", "rvz"])} onChange={(v) => set("isoPath", v)} />
        <PathRow label="Library folder" hint="Clips, replay copies and exported videos" value={s.libraryDir} onPick={() => pick("libraryDir", true)} onChange={(v) => set("libraryDir", v)} />
        <div className="field-row">
          <span>ffmpeg<small>{health?.ffmpeg ? `Using ${health.ffmpeg}` : "Needed to export MP4s. About 80 MB, downloaded once."}</small></span>
          <div className="row">
            <input className="field" placeholder="Auto" value={s.ffmpegPath} onChange={(e) => set("ffmpegPath", e.target.value)} />
            <button className="btn" onClick={() => pick("ffmpegPath", false, ["exe"])}>Browse</button>
            {!health?.ffmpeg && (
              <button className="btn primary" disabled={downloading} onClick={async () => {
                setDownloading(true);
                try { await api.downloadFfmpeg(); toast("ffmpeg installed", "ok"); onSaved(s); } catch (e) { toast(errText(e), "error"); }
                setDownloading(false);
              }}><Icon name="download" size={14} /> {downloading ? "Downloading…" : "Get ffmpeg"}</button>
            )}
          </div>
        </div>
      </section>

      <section>
        <h2>Music</h2>
        <Toggle checked={s.removeMusicDefault} onChange={(v) => set("removeMusicDefault", v)} label="Remove music from new clips"
          hint="New clips render without the stage music (sound effects and announcer stay). You can still turn music back on per clip." />
        <div className="row">
          <button className="btn small" onClick={async () => {
            try {
              await api.saveSettings(s);
              const n = await api.setAllMusic(s.removeMusicDefault);
              toast(n ? `${n} ${n > 1 ? "clips" : "clip"} updated. They re-render in the background.` : "All clips already match", "ok");
              onSaved(s);
            } catch (e) { toast(errText(e), "error"); }
          }}>{s.removeMusicDefault ? "Remove music from all existing clips" : "Put music back on all existing clips"}</button>
        </div>
      </section>

      <section>
        <h2>Video export</h2>
        <Toggle checked={s.autoRender} onChange={(v) => set("autoRender", v)} label="Render clips to MP4 automatically"
          hint="New clips become videos in the background, so they're ready to share. Edited clips render when you press Export." />
        {s.autoRender && (
          <Toggle checked={s.renderDuringGames} onChange={(v) => set("renderDuringGames", v)} label="Keep rendering while I'm in a game"
            hint="Renders run at idle priority while you play, so they only use spare CPU and every clip is ready when you're done. Turn off if you notice lag." />
        )}
        <div className="fields">
          <label className="field-row">
            <span>Render window<small>Dolphin renders out of sight. Switch only if renders fail.</small></span>
            <select value={s.renderWindow} onChange={(e) => set("renderWindow", e.target.value)}>
              <option value="hideWindows">Hidden (recommended)</option>
              <option value="visible">Show (troubleshooting)</option>
            </select>
          </label>
          <label className="field-row">
            <span>Resolution</span>
            <select value={s.resolution} onChange={(e) => set("resolution", e.target.value)}>
              {["480p", "720p", "1080p", "1440p", "2160p"].map((r) => <option key={r}>{r}</option>)}
            </select>
          </label>
          <label className="field-row">
            <span>Quality<small>High looks clean at 1080p and 1440p. Best captures losslessly first: sharpest, but renders take longer and use more temporary disk.</small></span>
            <select value={s.quality} onChange={(e) => set("quality", e.target.value)}>
              <option value="standard">Standard (smaller files)</option>
              <option value="high">High (recommended)</option>
              <option value="best">Best</option>
            </select>
          </label>
          <label className="field-row">
            <span>Dolphin video backend<small>Try another if exports come out black or cropped.</small></span>
            <select value={s.videoBackend} onChange={(e) => set("videoBackend", e.target.value)}>
              {["D3D", "D3D12", "OGL", "Vulkan"].map((r) => <option key={r}>{r}</option>)}
            </select>
          </label>
        </div>
        <Toggle checked={s.widescreen} onChange={(v) => set("widescreen", v)} label="Widescreen 16:9" />
        <Toggle checked={s.hideHud} onChange={(v) => set("hideHud", v)} label="Hide HUD (percent and stocks)" />
        <Toggle checked={s.showPlayerNames} onChange={(v) => set("showPlayerNames", v)} label="Show player names" />
        <Toggle checked={s.disableScreenShake} onChange={(v) => set("disableScreenShake", v)} label="Disable screen shake" />
      </section>

      <section>
        <h2>Sharing</h2>
        <div className="field-row column">
          <span>Discord webhooks<small>One per channel or server. When you share, you pick which one. To get one in Discord: right-click the channel, go to Integrations, click Create Webhook, then Copy Webhook URL and paste it here.</small></span>
          {s.discordWebhooks.map((w, i) => (
            <div className="row" key={i}>
              <input className="field hook-name" placeholder={`Webhook ${i + 1}`} value={w.name} aria-label="Name"
                onChange={(e) => set("discordWebhooks", s.discordWebhooks.map((x, j) => (j === i ? { ...x, name: e.target.value } : x)))} />
              <input className="field grow" type="password" placeholder="https://discord.com/api/webhooks/…" value={w.url} aria-label="Webhook URL"
                onChange={(e) => set("discordWebhooks", s.discordWebhooks.map((x, j) => (j === i ? { ...x, url: e.target.value.trim() } : x)))} />
              <button className="btn ghost icon-btn" aria-label="Remove webhook" onClick={() => set("discordWebhooks", s.discordWebhooks.filter((_, j) => j !== i))}><Icon name="x" size={14} /></button>
            </div>
          ))}
          <div className="row">
            <button className="btn small" onClick={() => set("discordWebhooks", [...s.discordWebhooks, { name: s.discordWebhooks.length ? "" : "My server", url: "" }])}>
              <Icon name="plus" size={14} /> Add webhook
            </button>
          </div>
        </div>
        <label className="field-row">
          <span>Your name on posts<small>Added to the end of each Discord post as "(From: name)". Leave empty to use your Slippi name.</small></span>
          <input className="field" placeholder={myName || "Your name"} value={s.shareName} onChange={(e) => set("shareName", e.target.value)} />
        </label>
      </section>

      <section>
        <h2>App</h2>
        <Toggle checked={autostart} onChange={async (v) => {
          try { v ? await enable() : await disable(); setAutostart(v); } catch (e) { toast(errText(e), "error"); }
        }} label="Start with Windows" hint="Starts quietly in the tray so clips are always captured." />
        <Toggle checked={s.startMinimized} onChange={(v) => set("startMinimized", v)} label="Always start minimized to the tray" />
        <Toggle checked={s.checkUpdates} onChange={(v) => set("checkUpdates", v)} label="Check for updates when the app starts" />
        <div className="field-row">
          <span>Version {version}<small>{checkNote}</small></span>
          <div className="row end">
            <button className="btn ghost" onClick={() => api.repo().then((r) => openUrl(`https://github.com/${r}/blob/main/THIRD-PARTY-NOTICES.md`))}>Licenses</button>
            <button className="btn" disabled={checking} onClick={async () => {
              setChecking(true);
              try { const u = await api.checkUpdate(); if (u) setFound(u); else setCheckNote("You're on the latest version."); }
              catch (e) { setCheckNote(`Couldn't check: ${errText(e)}`); }
              setChecking(false);
            }}><Icon name="refresh" size={14} /> {checking ? "Checking…" : "Check for updates"}</button>
          </div>
        </div>
        <div className="field-row">
          <span>Problems?<small>The log helps track down bugs. Attach it when you report one.</small></span>
          <div className="row end">
            <button className="btn" onClick={() => api.logFile().then(revealItemInDir).catch((e) => toast(errText(e), "error"))}><Icon name="folder" size={14} /> Open logs</button>
            <button className="btn" onClick={() => onSaved({ ...settings, tourDone: false })}>Show the tour</button>
            <button className="btn" onClick={() => onSaved({ ...settings, setupDone: false })}>Run setup again</button>
          </div>
        </div>
        {found && <UpdatePrompt update={found} onClose={() => setFound(null)} onSkip={() => setFound(null)} />}
      </section>
      </>}
    </div>
  );
}

function PathRow({ label, hint, value, ok, onPick, onChange }: { label: string; hint?: string; value: string; ok?: boolean; onPick: () => void; onChange: (v: string) => void }) {
  return (
    <div className="field-row">
      <span>
        {label} {ok === false && <span className="bad">not found</span>}
        {hint && <small>{hint}</small>}
      </span>
      <div className="row">
        <input className="field" value={value} onChange={(e) => onChange(e.target.value)} />
        <button className="btn" onClick={onPick}>Browse</button>
      </div>
    </div>
  );
}
