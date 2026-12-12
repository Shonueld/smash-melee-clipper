import { useEffect, useRef, useState } from "react";
import { revealItemInDir } from "@tauri-apps/plugin-opener";
import { api, Clip, clock, coveringMaster, ExportPreset, fileUrl, FPS, Health, Job, LibraryData, PRESETS, seconds, Timeline } from "./api";
import { HighlightTags } from "./Library";
import { errText, Icon, Matchup, Meta, Toggle, useToast } from "./ui";
import { ShareMenu } from "./Share";
import { FastPlayer, VideoPlayer } from "./Player";
import { TimelineView } from "./TimelineView";

export function Editor({ id, lib, health, job, onBack, onChanged }: {
  id: string; lib: LibraryData; health: Health | null; job: Job | null; onBack: () => void; onChanged: () => void;
}) {
  const toast = useToast();
  const stored = lib.clips.find((c) => c.id === id);
  const [clip, setClip] = useState<Clip | undefined>(stored);
  const [timeline, setTimeline] = useState<Timeline | null>(null);
  const [whole, setWhole] = useState(false);
  const [busy, setBusy] = useState(false);
  const [seek, setSeek] = useState<{ frame: number; n: number } | null>(null);
  const [playhead, setPlayhead] = useState<number | null>(null);
  const [fastFailed, setFastFailed] = useState<string | null>(null);
  const [forceFast, setForceFast] = useState(false);
  const [presetOut, setPresetOut] = useState<string | null>(null);
  const [presetOpen, setPresetOpen] = useState(false);
  const [presetBusy, setPresetBusy] = useState<ExportPreset | null>(null);

  useEffect(() => { if (stored) setClip((c) => (c && c.id === stored.id && c.video === stored.video ? { ...stored, startFrame: c.startFrame, endFrame: c.endFrame } : stored)); }, [stored]);
  useEffect(() => { api.timeline(id).then(setTimeline).catch((e) => toast(errText(e), "error")); }, [id, toast]);
  // While a clip is open it isn't re-rendered behind your back; changes render when you export or leave.
  // Leaving with a trim the MP4 doesn't cover (and not exported) puts the trim back, so nothing re-renders.
  const latest = useRef<Clip | undefined>(clip);
  latest.current = clip;
  useEffect(() => {
    api.setEditing(id).catch(() => {});
    return () => {
      const c = latest.current;
      const m = c?.master;
      const revert = c && m && m.current && m.muteMusic === c.muteMusic && !coveringMaster(c);
      (revert ? api.updateClip(c.id, { startFrame: m.startFrame, endFrame: m.endFrame }).then(onChanged) : Promise.resolve())
        .catch(() => {})
        .finally(() => api.setEditing(null).catch(() => {}));
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [id]);

  const keys = useRef({ setIn: () => {}, setOut: () => {} });
  useEffect(() => {
    const on = (e: KeyboardEvent) => {
      const t = e.target as HTMLElement;
      if (t.closest("input, textarea, select") || e.ctrlKey || e.metaKey || e.altKey) return;
      if (e.key === "i" || e.key === "I") keys.current.setIn();
      else if (e.key === "o" || e.key === "O") keys.current.setOut();
      else if (e.key === "Escape") onBack();
    };
    window.addEventListener("keydown", on);
    return () => window.removeEventListener("keydown", on);
  }, [onBack]);

  if (!clip) return <div className="page"><button className="btn ghost" onClick={onBack}><Icon name="back" /> Back</button><p className="muted">This clip was deleted.</p></div>;

  const save = async (patch: Parameters<typeof api.updateClip>[1]) => {
    try { setClip(await api.updateClip(clip.id, patch)); onChanged(); } catch (e) { toast(errText(e), "error"); }
  };
  const jump = (frame: number) => setSeek((s) => ({ frame, n: (s?.n ?? 0) + 1 }));
  const setIn = () => {
    if (playhead == null) return;
    if (playhead >= clip.endFrame - 30) { toast("The start has to be before the end."); return; }
    save({ startFrame: playhead });
  };
  const setOut = () => {
    if (playhead == null) return;
    if (playhead <= clip.startFrame + 30) { toast("The end has to be after the start."); return; }
    save({ endFrame: playhead });
  };
  const exportFor = async (p: ExportPreset) => {
    setPresetOpen(false); setPresetBusy(p); setPresetOut(null);
    try { setPresetOut(await api.exportPreset(clip.id, p)); onChanged(); } catch (e) { toast(errText(e), "error"); }
    setPresetBusy(null);
  };

  keys.current = { setIn, setOut };
  const fresh = !!clip.video && !!clip.videoKey?.startsWith(`${clip.replay}:${clip.startFrame}:${clip.endFrame}:${clip.muteMusic}:`);
  const length = clip.endFrame - clip.startFrame;
  const canPlay = health?.dolphin && health?.iso;
  const rendering = job && job.id === clip.id ? job : null;
  // Play the MP4 whenever it covers the trim; only switch to the fast preview outside it.
  const master = coveringMaster(clip);
  const playable = !!master || fresh;
  const showVideo = playable && !forceFast;

  const exportNow = async () => {
    setBusy(true);
    try { await api.exportClip(clip.id); toast("Exported", "ok"); onChanged(); } catch (e) { toast(errText(e), "error"); }
    setBusy(false);
  };

  return (
    <div className="page editor">
      <div className="editor-head">
        <button className="btn ghost icon-btn" onClick={onBack} aria-label="Back"><Icon name="back" /></button>
        <input className="title-input" defaultValue={clip.title} key={clip.id}
          onBlur={(e) => e.target.value.trim() && e.target.value !== clip.title && save({ title: e.target.value })}
          onKeyDown={(e) => e.key === "Enter" && (e.target as HTMLInputElement).blur()} />
        <div className="head-actions">
          <button className="btn ghost icon-btn" title="Favorite" onClick={() => save({ favorite: !clip.favorite })}><Icon name="star" fill={clip.favorite} /></button>
          <button className="btn ghost icon-btn" title="Duplicate" onClick={async () => { await api.duplicateClip(clip.id); onChanged(); toast("Duplicated"); }}><Icon name="dup" /></button>
          <button className="btn ghost icon-btn danger" title="Delete" onClick={async () => { await api.deleteClip(clip.id); onChanged(); onBack(); }}><Icon name="trash" /></button>
        </div>
      </div>
      <div className="editor-sub muted">
        <Meta>
          <Matchup players={clip.game.players} />
          <span>{clip.game.stage}</span>
          <span>{new Date(clip.game.playedAt).toLocaleString()}</span>
          {clip.highlight && <span className="editor-tags"><HighlightTags h={clip.highlight} /></span>}
        </Meta>
      </div>

      <div className="stage">
        {showVideo ? (
          master
            ? <VideoPlayer src={fileUrl(master.path)} from={(clip.startFrame - master.startFrame) / FPS} to={(clip.endFrame - master.startFrame) / FPS} baseFrame={master.startFrame} onFrame={setPlayhead} />
            : <VideoPlayer src={fileUrl(clip.video!)} baseFrame={clip.startFrame} onFrame={setPlayhead} />
        ) : !fastFailed ? (
          <FastPlayer replay={clip.replay} start={clip.startFrame} end={clip.endFrame} seek={seek} onFrame={setPlayhead}
            onError={(m) => setFastFailed(m || "The fast preview couldn't load this replay.")}
            badge={<><Icon name="bolt" size={12} /> Fast preview{rendering ? ` · rendering MP4 ${Math.round(rendering.progress * 100)}%` : playable ? "" : " · outside the MP4, export to render it"}</>}>
            {playable && <button className="pb-btn text" onClick={() => setForceFast(false)}>Show MP4</button>}
          </FastPlayer>
        ) : (
          <div className="stage-empty">
            <div className="stage-len">{seconds(length)}</div>
            {rendering ? (
              <div className="stage-progress">
                <Meta className="muted small"><span>{rendering.label.startsWith("Encoding") ? "Encoding" : "Rendering"}</span><span>{Math.round(rendering.progress * 100)}%</span></Meta>
                <div className="bar"><span style={{ width: `${Math.round(rendering.progress * 100)}%` }} /></div>
              </div>
            ) : (
              <p className="muted">{fastFailed} Export the MP4 or watch it in Dolphin.</p>
            )}
          </div>
        )}
      </div>

      <div className="panel">
        <div className="panel-row">
          <div className="trim-info">
            <span className="label">Trim</span>
            <span className="num">{clock(clip.startFrame)} – {clock(clip.endFrame)}</span>
            <span className="muted">{seconds(length)}</span>
          </div>
          <div className="nudges">
            <button className="btn small" disabled={playhead == null} onClick={setIn} title="Start the clip at the playhead (I)">Set start here <kbd>I</kbd></button>
            <button className="btn small" disabled={playhead == null} onClick={setOut} title="End the clip at the playhead (O)">Set end here <kbd>O</kbd></button>
            <Nudge label="Start" onMinus={() => { save({ startFrame: clip.startFrame - FPS }); jump(clip.startFrame - FPS); }} onPlus={() => { save({ startFrame: clip.startFrame + FPS }); jump(clip.startFrame + FPS); }} />
            <Nudge label="End" onMinus={() => { save({ endFrame: clip.endFrame - FPS }); jump(clip.endFrame - FPS - 90); }} onPlus={() => { save({ endFrame: clip.endFrame + FPS }); jump(clip.endFrame + FPS - 90); }} />
            <button className={`btn ghost small ${whole ? "pressed" : ""}`} onClick={() => setWhole(!whole)} title="Show the whole game on the timeline to move the clip further">{whole ? "Zoom to clip" : "Whole game"}</button>
          </div>
        </div>
        <TimelineView start={clip.startFrame} end={clip.endFrame} mark={clip.markFrame} lastFrame={clip.game.lastFrame} timeline={timeline} whole={whole}
          playhead={playhead}
          onPreview={(s, e, edge) => { setClip({ ...clip, startFrame: s, endFrame: e }); jump(edge === "end" ? e : s); }}
          onCommit={(s, e) => save({ startFrame: s, endFrame: e })} />
        <div className="shortcuts muted small">
          <span>Drag the edges to trim</span>
          <span><kbd>Space</kbd> play</span>
          <span><kbd>←</kbd><kbd>→</kbd> frame</span>
          <span><kbd>Shift</kbd>+<kbd>←</kbd><kbd>→</kbd> second</span>
          <span><kbd>I</kbd><kbd>O</kbd> set start / end</span>
          <span><kbd>Esc</kbd> back</span>
        </div>
        <div className="panel-row bottom">
          <div className="toggles">
            <Toggle checked={clip.muteMusic} onChange={(v) => save({ muteMusic: v })} label={<><Icon name="musicOff" size={14} /> Remove music</>} hint="Keeps sound effects and announcer" />
          </div>
          <div className="row">
            {clip.master?.outdated && !rendering && (
              <button className="btn ghost" disabled={busy || !canPlay} title="Your video settings changed since this MP4 was made"
                onClick={async () => { setBusy(true); try { await api.exportClip(clip.id, true); toast("Re-rendered", "ok"); onChanged(); } catch (e) { toast(errText(e), "error"); } setBusy(false); }}>
                Re-render at current quality
              </button>
            )}
            {showVideo && <button className="btn ghost" onClick={() => setForceFast(true)} title="Simplified preview that loads instantly"><Icon name="bolt" size={14} /> Fast preview</button>}
            <button className="btn ghost" disabled={!canPlay} onClick={() => api.watch([clip.id]).catch((e) => toast(errText(e), "error"))} title="Watch this range in Slippi's playback Dolphin"><Icon name="play" size={14} /> Dolphin</button>
            <div className="menu-wrap">
              <button className="btn" disabled={!!presetBusy || (!master && !fresh && !canPlay)} onClick={() => setPresetOpen(!presetOpen)} aria-expanded={presetOpen}>
                {presetBusy ? `Making ${PRESETS.find((p) => p.id === presetBusy)?.label}…` : "Export for…"} <Icon name="down" size={12} />
              </button>
              {presetOpen && (
                <div className="menu" role="menu" onMouseLeave={() => setPresetOpen(false)}>
                  {PRESETS.map((p) => (
                    <button key={p.id} role="menuitem" onClick={() => exportFor(p.id)}>
                      <span>{p.label}</span><small>{p.hint}</small>
                    </button>
                  ))}
                </div>
              )}
            </div>
            {fresh ? (
              <ShareMenu path={clip.video!} title={clip.title} />
            ) : master ? (
              <>
                <button className="btn primary" disabled={busy} onClick={exportNow} title="Cuts this trim from the existing MP4, no re-render"><Icon name="download" size={14} /> {busy ? "Exporting…" : "Export MP4"}</button>
                <ShareMenu path={null} title={clip.title} prepare={async () => { const p = await api.exportClip(clip.id); onChanged(); return p; }} />
              </>
            ) : (
              <button className="btn primary" disabled={busy || !canPlay || !!rendering} onClick={exportNow} title={canPlay ? "" : "Set the playback Dolphin and ISO in Settings"}>
                <Icon name="download" size={14} /> {busy || rendering ? `Rendering ${rendering ? Math.round(rendering.progress * 100) + "%" : "…"}` : clip.video ? "Export new MP4" : "Export MP4"}
              </button>
            )}
          </div>
        </div>
        {presetOut && (
          <div className="preset-done">
            <Icon name="check" size={14} /> Saved {presetOut.split(/[\\/]/).pop()}
            <button className="btn ghost small" onClick={() => revealItemInDir(presetOut)}><Icon name="folder" size={14} /> Show in folder</button>
            <button className="btn ghost icon-btn small" aria-label="Dismiss" onClick={() => setPresetOut(null)}><Icon name="x" size={12} /></button>
          </div>
        )}
      </div>
    </div>
  );
}

function Nudge({ label, onMinus, onPlus }: { label: string; onMinus: () => void; onPlus: () => void }) {
  return (
    <span className="nudge">
      <button onClick={onMinus} title={`${label} 1s earlier`}>−1s</button>
      <span>{label}</span>
      <button onClick={onPlus} title={`${label} 1s later`}>+1s</button>
    </span>
  );
}

