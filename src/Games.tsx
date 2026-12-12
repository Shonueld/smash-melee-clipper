import { useEffect, useState } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import { ago, api, clock, FIRST_FRAME, FPS, GameSummary, LibraryData, seconds, Settings, Timeline } from "./api";
import { errText, Icon, Matchup, Meta, useToast } from "./ui";
import { FastPlayer } from "./Player";
import { TimelineView } from "./TimelineView";

export function GamesView({ lib, settings, onOpen, onChanged }: {
  lib: LibraryData; settings: Settings | null; onOpen: (id: string) => void; onChanged: () => void;
}) {
  const toast = useToast();
  const [picking, setPicking] = useState<GameSummary | null>(null);
  const clipEnd = async (replay: string) => {
    try {
      const c = await api.clipGame(replay);
      onChanged();
      onOpen(c.id);
    } catch (e) {
      toast(errText(e), "error");
    }
  };
  const importFile = async () => {
    const picked = await open({ multiple: true, filters: [{ name: "Slippi replay", extensions: ["slp"] }], defaultPath: settings?.replayDir });
    const files = Array.isArray(picked) ? picked : picked ? [picked] : [];
    for (const f of files) {
      try { await api.importReplay(f); } catch (e) { toast(`${f}: ${errText(e)}`, "error"); }
    }
    if (files.length) onChanged();
  };

  if (picking) {
    return <GamePicker game={picking} settings={settings} onBack={() => setPicking(null)}
      onSaved={(id) => { setPicking(null); onChanged(); onOpen(id); }} />;
  }

  return (
    <div className="page">
      <div className="page-head">
        <div>
          <h1>Games</h1>
          <p className="muted">Games from the last 24 hours. Missed the clip button? Clip any moment here, or open an older replay.</p>
        </div>
        <div className="head-actions">
          <button className="btn" onClick={importFile}><Icon name="plus" size={14} /> Open replay</button>
        </div>
      </div>
      {lib.recentGames.length === 0 ? (
        <div className="empty">
          <h2>No games today</h2>
          <p>Games you play show up here as soon as they end, for 24 hours. Pick any of them to clip a moment you forgot to save.</p>
          <p className="muted small">Want an older game? Use <strong>Open replay</strong> above.</p>
        </div>
      ) : (
        <div className="list">
          {lib.recentGames.map((g) => {
            const clips = lib.clips.filter((c) => c.game.replay.endsWith(g.replay.split(/[\\/]/).pop() ?? "#")).length;
            return (
              <div className="list-row" key={g.replay}>
                <div className="list-main" onDoubleClick={() => setPicking(g)}>
                  <Matchup players={g.players} />
                  <Meta className="muted small"><span>{g.stage}</span><span>{clock(g.lastFrame)}</span><span>{ago(g.playedAt)}</span>{clips > 0 && <span>{clips} {clips > 1 ? "clips" : "clip"}</span>}</Meta>
                </div>
                <button className="btn small" onClick={() => setPicking(g)} title="Scrub through the game and clip any moment">
                  <Icon name="play" size={14} /> Pick a moment
                </button>
                <button className="btn ghost small" onClick={() => clipEnd(g.replay)}>
                  <Icon name="scissors" size={14} /> Clip last {settings?.secondsBefore ?? 20}s
                </button>
              </div>
            );
          })}
        </div>
      )}
    </div>
  );
}

/** Scrub a whole game in the fast preview and clip any range of it. */
function GamePicker({ game, settings, onBack, onSaved }: {
  game: GameSummary; settings: Settings | null; onBack: () => void; onSaved: (id: string) => void;
}) {
  const toast = useToast();
  const before = Math.round((settings?.secondsBefore ?? 20) * FPS);
  const [range, setRange] = useState<[number, number]>([Math.max(FIRST_FRAME, game.lastFrame - before), game.lastFrame]);
  const [timeline, setTimeline] = useState<Timeline | null>(null);
  const [playhead, setPlayhead] = useState<number | null>(null);
  const [seek, setSeek] = useState<{ frame: number; n: number } | null>(null);
  const [saving, setSaving] = useState(false);
  const [failed, setFailed] = useState(false);
  useEffect(() => { api.gameTimeline(game.replay).then(setTimeline).catch(() => {}); }, [game.replay]);
  const jump = (frame: number) => setSeek((s) => ({ frame, n: (s?.n ?? 0) + 1 }));
  const here = playhead ?? range[0];
  const save = async () => {
    setSaving(true);
    try { const c = await api.clipRange(game.replay, range[0], range[1]); toast("Clip saved", "ok"); onSaved(c.id); }
    catch (e) { toast(errText(e), "error"); }
    setSaving(false);
  };

  return (
    <div className="page editor">
      <div className="editor-head">
        <button className="btn ghost icon-btn" onClick={onBack} aria-label="Back"><Icon name="back" /></button>
        <h1 className="picker-title">Pick a moment</h1>
      </div>
      <div className="editor-sub muted">
        <Meta><Matchup players={game.players} /><span>{game.stage}</span><span>{clock(game.lastFrame)}</span><span>{ago(game.playedAt)}</span></Meta>
      </div>
      <div className="stage">
        {failed ? (
          <div className="stage-empty"><p className="muted">The fast preview doesn't support this stage. Use the timeline below to pick the range.</p></div>
        ) : (
          <FastPlayer replay={game.replay} start={FIRST_FRAME} end={game.lastFrame} seek={seek} onFrame={setPlayhead} autoPlay={false}
            onError={() => setFailed(true)} badge={<><Icon name="bolt" size={12} /> Fast preview · whole game</>}>
            <button className="pb-btn text" onClick={() => setRange([Math.min(here, range[1] - 30), range[1]])} title="Start the clip at the playhead">Start here</button>
            <button className="pb-btn text" onClick={() => setRange([range[0], Math.max(here, range[0] + 30)])} title="End the clip at the playhead">End here</button>
          </FastPlayer>
        )}
      </div>
      <div className="panel">
        <div className="panel-row">
          <div className="trim-info">
            <span className="label">Clip</span>
            <span className="num">{clock(range[0])} to {clock(range[1])}</span>
            <span className="muted">{seconds(range[1] - range[0])}</span>
          </div>
          <div className="row">
            <button className="btn ghost small" onClick={() => jump(range[0])}>Go to start</button>
            <button className="btn primary" disabled={saving} onClick={save}><Icon name="scissors" size={14} /> {saving ? "Saving…" : "Save clip"}</button>
          </div>
        </div>
        <TimelineView start={range[0]} end={range[1]} lastFrame={game.lastFrame} timeline={timeline} whole playhead={playhead}
          onPreview={(s, e, edge) => { setRange([s, e]); jump(edge === "end" ? e : s); }}
          onCommit={(s, e) => { setRange([s, e]); jump(s); }} />
        <p className="muted small">Play or scrub the game above, then use Start here and End here, or drag the green range on the timeline.</p>
      </div>
    </div>
  );
}
