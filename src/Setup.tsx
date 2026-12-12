import { useEffect, useState } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import { api, Health, Job, Settings } from "./api";
import { ButtonPicker } from "./ClipSettings";
import { Combo, errText, Icon, useToast } from "./ui";

type Step = "slippi" | "ffmpeg" | "controller" | "test";
const STEPS: Step[] = ["slippi", "ffmpeg", "controller", "test"];

/** First-run setup: paths, ffmpeg, connect code and clip button, then a live test. */
export function Setup({ settings, job, watching, onDone }: { settings: Settings; job: Job | null; watching: boolean; onDone: (s: Settings) => void }) {
  const toast = useToast();
  const [s, setS] = useState(settings);
  const [step, setStep] = useState<Step>("slippi");
  const [health, setHealth] = useState<Health | null>(null);
  const [downloading, setDownloading] = useState(false);
  const [seen, setSeen] = useState(false);
  const set = <K extends keyof Settings>(k: K, v: Settings[K]) => setS((x) => ({ ...x, [k]: v }));

  const persist = async (next: Settings) => {
    await api.saveSettings(next);
    setHealth(await api.health());
  };

  // Fill in whatever Slippi Launcher already knows.
  useEffect(() => {
    api.detectPaths().then(async (d) => {
      const next = {
        ...settings,
        replayDir: d.replayDir ?? settings.replayDir,
        dolphinPath: d.dolphinPath ?? settings.dolphinPath,
        isoPath: d.isoPath ?? settings.isoPath,
      };
      setS(next);
      await persist(next);
    }).catch(() => api.health().then(setHealth));
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  useEffect(() => {
    if (step !== "test") return;
    setSeen(false);
    const un = api.onWatch((e) => {
      if (e.kind === "marked") setSeen(true);
    });
    return () => { un.then((f) => f()); };
  }, [step]);

  const pick = async (k: "replayDir" | "dolphinPath" | "isoPath", dir: boolean, ext?: string[]) => {
    const p = await open({ directory: dir, multiple: false, defaultPath: s[k] || undefined, filters: ext ? [{ name: ext.join(", "), extensions: ext }] : undefined });
    if (typeof p === "string") {
      const next = { ...s, [k]: p };
      setS(next);
      await persist(next);
    }
  };

  const i = STEPS.indexOf(step);
  const next = async () => {
    try { await persist(s); } catch (e) { toast(errText(e), "error"); return; }
    if (i < STEPS.length - 1) setStep(STEPS[i + 1]);
  };
  const finish = async () => {
    const done = { ...s, setupDone: true };
    try { await api.saveSettings(done); onDone(done); } catch (e) { toast(errText(e), "error"); }
  };

  return (
    <div className="setup">
      <div className="setup-card">
        <div className="setup-top">
          <span className="muted small">Setup · {i + 1} of {STEPS.length}</span>
          <button className="btn ghost small" onClick={finish}>Skip setup</button>
        </div>

        {step === "slippi" && (
          <>
            <h1>Find your Slippi files</h1>
            <p className="muted">Melee Clipper reads the replays Slippi saves, and uses Slippi's playback Dolphin to turn them into video. These were filled in from Slippi Launcher where possible.</p>
            <div className="setup-paths">
              <PathCheck label="Replay folder" ok={health?.replayDir} value={s.replayDir} onPick={() => pick("replayDir", true)} />
              <PathCheck label="Playback Dolphin" ok={health?.dolphin} value={s.dolphinPath} onPick={() => pick("dolphinPath", false, ["exe", "AppImage", "app"])} />
              <PathCheck label="Melee ISO (NTSC 1.02)" ok={health?.iso} value={s.isoPath} onPick={() => pick("isoPath", false, ["iso", "gcm", "ciso", "rvz"])} />
            </div>
            {health && (!health.dolphin || !health.iso) && (
              <p className="muted small">Missing one? Install Slippi Launcher and open it once, or point to the files yourself. You can still clip without them, but you can't export videos until they're set.</p>
            )}
          </>
        )}

        {step === "ffmpeg" && (
          <>
            <h1>Video tools</h1>
            <p className="muted">ffmpeg turns the recorded frames into MP4s you can share. It's free, about 80 MB, and only downloaded once.</p>
            {health?.ffmpeg ? (
              <p className="setup-ok"><Icon name="check" size={16} /> Found ffmpeg</p>
            ) : (
              <div className="setup-action">
                <button className="btn primary" disabled={downloading} onClick={async () => {
                  setDownloading(true);
                  try { await api.downloadFfmpeg(); setHealth(await api.health()); } catch (e) { toast(errText(e), "error"); }
                  setDownloading(false);
                }}><Icon name="download" size={14} /> {downloading ? "Downloading…" : "Download ffmpeg"}</button>
                {downloading && job?.id === "ffmpeg" && <div className="bar"><span style={{ width: `${Math.round(job.progress * 100)}%` }} /></div>}
              </div>
            )}
          </>
        )}

        {step === "controller" && (
          <>
            <h1>Your clip button</h1>
            <p className="muted">Hold these buttons together during a game to save the last {s.secondsBefore} seconds. Pick something you won't press by accident. Combo and conversion buttons can be added later in Settings.</p>
            <ButtonPicker mask={s.comboButtons} onChange={(m) => set("comboButtons", m)} />
            <label className="setup-field">
              <span>Your connect code <small className="muted">so only your controller makes clips</small></span>
              <input className="field" placeholder="ABCD#123" value={s.myConnectCode} onChange={(e) => set("myConnectCode", e.target.value.toUpperCase())} />
            </label>
          </>
        )}

        {step === "test" && (
          <>
            <h1>Try it</h1>
            <p className="muted">Start any game in Slippi (a match against a CPU is fine) and hold <Combo mask={s.comboButtons} /> for a moment.</p>
            <div className={`setup-test ${seen ? "seen" : ""}`}>
              {seen ? (
                <><Icon name="check" size={22} /><div><strong>Got it.</strong><div className="muted small">The clip saves when the game ends and shows up in Clips.</div></div></>
              ) : (
                <><span className="pulse" /><div><strong>Waiting for the button</strong><div className="muted small">{watching ? "Watching your replay folder." : "Not watching yet. Check the replay folder in step 1."}</div></div></>
              )}
            </div>
          </>
        )}

        <div className="setup-foot">
          {i > 0 ? <button className="btn ghost" onClick={() => setStep(STEPS[i - 1])}><Icon name="back" size={14} /> Back</button> : <span />}
          {step === "test"
            ? <button className="btn primary" onClick={finish}>{seen ? "Done" : "Finish without testing"}</button>
            : <button className="btn primary" onClick={next}>Continue</button>}
        </div>
      </div>
    </div>
  );
}

function PathCheck({ label, ok, value, onPick }: { label: string; ok?: boolean; value: string; onPick: () => void }) {
  return (
    <div className={`path-check ${ok ? "ok" : "missing"}`}>
      <span className="path-icon"><Icon name={ok ? "check" : "alert"} size={14} /></span>
      <div className="path-text">
        <div>{label}</div>
        <div className="muted small path-value" title={value}>{ok ? value : value ? `Not found: ${value}` : "Not found"}</div>
      </div>
      <button className="btn small" onClick={onPick}>{ok ? "Change" : "Browse"}</button>
    </div>
  );
}
