import { useCallback, useEffect, useRef, useState } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { api, CrashReport, Health, Job, LibraryData, Settings, WatchEvent } from "./api";
import { Combo, Icon, Toast, ToastContext } from "./ui";
import { LibraryView } from "./Library";
import { Editor } from "./Editor";
import { GamesView } from "./Games";
import { ComboVideosView } from "./ComboVideos";
import { SettingsView } from "./SettingsView";
import { Setup } from "./Setup";
import { Tour } from "./Tour";
import { CrashPrompt, UpdatePrompt, useUpdateCheck } from "./Prompts";

type View = "library" | "games" | "videos" | "settings";
type Status = Extract<WatchEvent, { kind: "status" }>;

export default function App() {
  const [view, setView] = useState<View>("library");
  const [openClip, setOpenClip] = useState<string | null>(null);
  const [lib, setLib] = useState<LibraryData>({ clips: [], recentGames: [], suggestions: [] });
  const [settings, setSettings] = useState<Settings | null>(null);
  const [health, setHealth] = useState<Health | null>(null);
  const [status, setStatus] = useState<Status | null>(null);
  const [job, setJob] = useState<Job | null>(null);
  const [toasts, setToasts] = useState<Toast[]>([]);
  const [flash, setFlash] = useState(false);
  const [crash, setCrash] = useState<CrashReport | null>(null);
  const [update, setUpdate] = useUpdateCheck(settings);
  const settingsRef = useRef<Settings | null>(null);
  settingsRef.current = settings;

  const toast = useCallback((text: string, tone: Toast["tone"] = "info") => {
    const id = Date.now() + Math.random();
    setToasts((t) => [...t, { id, text, tone }]);
    setTimeout(() => setToasts((t) => t.filter((x) => x.id !== id)), tone === "error" ? 7000 : 3800);
  }, []);

  const refresh = useCallback(() => {
    api.library().then(setLib);
    api.health().then(setHealth);
  }, []);

  useEffect(() => {
    api.settings().then(setSettings);
    api.pendingCrash().then(setCrash).catch(() => {});
    refresh();
    const unWatch = api.onWatch((e) => {
      if (e.kind === "status") setStatus(e);
      if (e.kind === "libraryChanged") refresh();
      if (e.kind === "marked") {
        setFlash(true);
        setTimeout(() => setFlash(false), 1200);
        toast(e.endOfGame ? "Saved the end of your last game" : "Clip marked. It saves when the game ends.", "ok");
      }
      if (e.kind === "clipsSaved") toast(e.count > 1 ? `${e.count} clips saved` : `Clip saved: ${e.title}`, "ok");
    });
    const unJob = api.onJob((j) => setJob(j.done ? null : j));
    const unFail = api.onRenderFailed((f) => toast(`Couldn't render "${f.title}": ${f.error}`, "error"));
    return () => {
      unWatch.then((f) => f());
      unJob.then((f) => f());
      unFail.then((f) => f());
    };
  }, [refresh, toast]);

  const win = getCurrentWindow();
  const go = (v: View) => {
    setOpenClip(null);
    setView(v);
  };

  const live = status?.live;
  const setupNeeded = health && (!health.replayDir || !health.dolphin || !health.iso);

  return (
    <ToastContext.Provider value={toast}>
      <div className={`app ${flash ? "flash" : ""}`}>
        <header className="titlebar" data-tauri-drag-region>
          <div className="brand" data-tauri-drag-region>
            Melee Clipper
          </div>
          <div className="win-controls">
            <button onClick={() => win.minimize()} aria-label="Minimize"><Icon name="minimize" size={14} /></button>
            <button onClick={() => win.toggleMaximize()} aria-label="Maximize"><Icon name="maximize" size={12} /></button>
            <button className="close" onClick={() => api.closeToTray()} aria-label="Close to tray" title="Keeps listening in the tray"><Icon name="x" size={14} /></button>
          </div>
        </header>

        <nav className="sidebar">
          <NavItem icon="library" label="Clips" count={lib.clips.length} active={view === "library"} onClick={() => go("library")} />
          <NavItem icon="games" label="Games" active={view === "games"} onClick={() => go("games")} />
          <NavItem icon="film" label="Combo videos" active={view === "videos"} onClick={() => go("videos")} />
          <div className="nav-spacer" />
          <NavItem icon="settings" label="Settings" active={view === "settings"} onClick={() => go("settings")} />
          <div data-tour="listen" className={`listen ${status?.watching ? "on" : "off"} ${live ? "live" : ""}`} title={status?.error ?? status?.dir ?? ""}>
            <span className="listen-dot" />
            <div>
              <div className="listen-title">{status?.watching ? (live ? "In game" : "Listening") : "Not watching"}</div>
              <div className="listen-sub">
                {live
                  ? <>{live.players.join(" vs ")}<br />{live.marks ? `${live.marks} marked` : "Nothing marked yet"}</>
                  : status?.watching
                    ? <span className="listen-keys" title="Hold one of these on your controller to save a clip">
                        {([[settings?.timedEnabled !== false, settings?.comboButtons ?? 0, "Timed clip"],
                          [!!settings?.comboClipEnabled, settings?.comboClipButtons ?? 0, "Combo clip", !!settings?.comboClipAuto],
                          [!!settings?.conversionClipEnabled, settings?.conversionClipButtons ?? 0, "Conversion clip", !!settings?.conversionClipAuto]] as [boolean, number, string, boolean?][])
                          .filter(([e]) => e)
                          .map(([, m, t, auto]) => <span key={t} className="listen-key"><span className="listen-key-label">{t}</span>{auto ? <span className="auto-tag">Auto</span> : <Combo mask={m} />}</span>)}
                      </span>
                    : status?.error ?? "Check your replay folder"}
              </div>
            </div>
          </div>
        </nav>

        <main className="content">
          {setupNeeded && view !== "settings" && (
            <div className="banner">
              <span>
                <Icon name="alert" size={14} />
                {!health!.replayDir ? "Your Slippi replay folder wasn't found. " : ""}
                {!health!.dolphin || !health!.iso ? "Set the playback Dolphin and Melee ISO paths to watch and export clips." : ""}
              </span>
              <button className="btn small" onClick={() => go("settings")}>Open settings</button>
            </div>
          )}
          {openClip ? (
            <Editor id={openClip} lib={lib} health={health} job={job} onBack={() => setOpenClip(null)} onChanged={refresh} />
          ) : view === "library" ? (
            <LibraryView lib={lib} settings={settings} onOpen={setOpenClip} onChanged={refresh} onMadeVideo={() => go("videos")} />
          ) : view === "games" ? (
            <GamesView lib={lib} settings={settings} onOpen={setOpenClip} onChanged={refresh} />
          ) : view === "videos" ? (
            <ComboVideosView />
          ) : settings ? (
            <SettingsView settings={settings} health={health} onSaved={(s) => { setSettings(s); refresh(); }} />
          ) : null}
        </main>

        {job && (
          <div className="job">
            <div className="job-label">{job.label}</div>
            <div className="bar"><span style={{ width: `${Math.round(job.progress * 100)}%` }} /></div>
          </div>
        )}
        {settings && !settings.setupDone && (
          <Setup settings={settings} job={job} watching={status?.watching !== false} onDone={(s) => { setSettings(s); refresh(); }} />
        )}
        {settings?.setupDone && !settings.tourDone && !crash && !openClip && (
          <Tour onDone={() => {
            const s = { ...settings, tourDone: true };
            api.saveSettings(s).then(() => setSettings(s));
          }} />
        )}
        {crash && settings?.setupDone && <CrashPrompt report={crash} onClose={() => setCrash(null)} />}
        {update && !crash && settings?.setupDone && settings.tourDone && (
          <UpdatePrompt update={update} onClose={() => setUpdate(null)} onSkip={() => {
            const s = { ...settings, skippedUpdate: update.version };
            api.saveSettings(s).then(() => setSettings(s));
            setUpdate(null);
          }} />
        )}
        <div className="toasts">
          {toasts.map((t) => (
            <div key={t.id} className={`toast ${t.tone}`} role="status">
              {t.tone === "ok" && <Icon name="check" size={14} />}
              {t.tone === "error" && <Icon name="alert" size={14} />}
              <span>{t.text}</span>
            </div>
          ))}
        </div>
      </div>
    </ToastContext.Provider>
  );
}

function NavItem({ icon, label, count, active, onClick }: { icon: string; label: string; count?: number; active: boolean; onClick: () => void }) {
  return (
    <button className={`nav-item ${active ? "active" : ""}`} onClick={onClick} data-tour={icon}>
      <Icon name={icon} size={16} />
      <span>{label}</span>
      {count ? <span className="nav-count">{count}</span> : null}
    </button>
  );
}
