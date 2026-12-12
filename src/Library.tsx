import { useEffect, useMemo, useRef, useState } from "react";
import { ago, api, Clip, coveringMaster, fileUrl, FPS, LibraryData, myPlayers, seconds, Settings } from "./api";
import { ClipArt, Combo, errText, Icon, Matchup, Meta, useToast } from "./ui";

const SOURCE_LABEL: Record<Clip["source"], string> = { combo: "Combo", gameEnd: "Game end", manual: "Manual" };

export function LibraryView({ lib, settings, onOpen, onChanged, onMadeVideo }: {
  lib: LibraryData;
  settings: Settings | null;
  onOpen: (id: string) => void;
  onChanged: () => void;
  onMadeVideo: () => void;
}) {
  const toast = useToast();
  const [query, setQuery] = useState("");
  const [favOnly, setFavOnly] = useState(false);
  const [character, setCharacter] = useState("");
  const [selected, setSelected] = useState<string[]>([]);
  const [building, setBuilding] = useState(false);

  // With a connect code set, the filter lists only the characters you played.
  const code = settings?.myConnectCode;
  const characters = useMemo(
    () => [...new Set(lib.clips.flatMap((c) => myPlayers(c.game.players, code).map((p) => p.character)))].sort(),
    [lib.clips, code],
  );
  const clips = lib.clips.filter((c) => {
    if (favOnly && !c.favorite) return false;
    if (character && !myPlayers(c.game.players, code).some((p) => p.character === character)) return false;
    if (query) {
      const hay = `${c.title} ${c.game.stage} ${c.game.players.map((p) => `${p.character} ${p.name} ${p.code}`).join(" ")}`.toLowerCase();
      if (!hay.includes(query.toLowerCase())) return false;
    }
    return true;
  });

  const toggle = (id: string) => setSelected((s) => (s.includes(id) ? s.filter((x) => x !== id) : [...s, id]));

  return (
    <div className="page">
      <div className="page-head">
        <div>
          <h1>Clips</h1>
          <ButtonHint settings={settings} />
        </div>
        <div className="head-actions">
          <input className="search" placeholder="Search clips" value={query} onChange={(e) => setQuery(e.target.value)} />
          <select value={character} onChange={(e) => setCharacter(e.target.value)}>
            <option value="">{code ? "All my characters" : "All characters"}</option>
            {characters.map((c) => <option key={c}>{c}</option>)}
          </select>
          <button className={`btn ghost icon-btn ${favOnly ? "pressed" : ""}`} onClick={() => setFavOnly(!favOnly)} title="Favorites only">
            <Icon name="star" fill={favOnly} />
          </button>
        </div>
      </div>

      {lib.clips.length === 0 ? (
        <Empty settings={settings} />
      ) : clips.length === 0 ? (
        <p className="muted pad">No clips match.</p>
      ) : (
        <div className="grid" style={{ ["--card-ar" as string]: settings?.widescreen ? "16 / 9" : "4 / 3" }}>
          {clips.map((c) => (
            <ClipCard key={c.id} clip={c} selected={selected.includes(c.id)} selecting={selected.length > 0} onSelect={() => toggle(c.id)} onOpen={() => onOpen(c.id)}
              onFavorite={async () => { await api.updateClip(c.id, { favorite: !c.favorite }); onChanged(); }} />
          ))}
        </div>
      )}

      {selected.length > 0 && !building && (
        <div className="select-bar">
          <span>{selected.length} selected</span>
          <button className="btn ghost small" onClick={() => setSelected([])}>Clear</button>
          <button className="btn ghost small" onClick={() => api.watch(selected).catch((e) => toast(errText(e), "error"))}>
            <Icon name="play" size={14} /> Watch in Dolphin
          </button>
          <button className="btn primary small" onClick={() => setBuilding(true)}>
            <Icon name="film" size={14} /> Make combo video
          </button>
          <button className="btn ghost small danger" onClick={async () => {
            for (const id of selected) await api.deleteClip(id);
            setSelected([]); onChanged(); toast("Deleted");
          }}><Icon name="trash" size={14} /></button>
        </div>
      )}

      {building && (
        <ComboBuilder
          clips={selected.map((id) => lib.clips.find((c) => c.id === id)!).filter(Boolean)}
          onClose={() => setBuilding(false)}
          onDone={() => { setBuilding(false); setSelected([]); onMadeVideo(); }}
        />
      )}
    </div>
  );
}

function ClipCard({ clip, selected, selecting, onSelect, onOpen, onFavorite }: {
  clip: Clip; selected: boolean; selecting: boolean; onSelect: () => void; onOpen: () => void; onFavorite: () => void;
}) {
  const len = clip.endFrame - clip.startFrame;
  const [hover, setHover] = useState(false);
  // Play the clip's own range: from its full render if that covers the trim, else its last video.
  const m = coveringMaster(clip);
  const media = m ? { src: m.path, from: (clip.startFrame - m.startFrame) / FPS, to: (clip.endFrame - m.startFrame) / FPS } : clip.video ? { src: clip.video, from: 0, to: 0 } : null;
  return (
    <div className={`card ${selected ? "selected" : ""}`} onClick={() => (selecting ? onSelect() : onOpen())}
      onMouseEnter={() => setHover(true)} onMouseLeave={() => setHover(false)}>
      <div className="card-media">
        {clip.thumb ? (
          <>
            <img src={fileUrl(clip.thumb)} alt="" loading="lazy" decoding="async" />
            {/* The video only exists while hovered, so a big library costs no video memory. */}
            {hover && media && <HoverVideo src={fileUrl(media.src)} from={media.from} to={media.to} playing />}
          </>
        ) : media ? (
          <HoverVideo src={fileUrl(media.src)} from={media.from} to={media.to} playing={hover} />
        ) : (
          <ClipArt players={clip.game.players} />
        )}
        <span className="badge len">{seconds(len)}</span>
        {clip.muteMusic && <span className="badge mute" title="Music off"><Icon name="musicOff" size={12} /></span>}
        <button className={`check ${selected ? "on" : ""}`} onClick={(e) => { e.stopPropagation(); onSelect(); }} aria-label="Select">
          <Icon name="check" size={13} />
        </button>
      </div>
      <div className="card-body">
        <div className="card-title">{clip.title}</div>
        <div className="card-meta">
          <Meta><span>{clip.game.stage}</span><span>{ago(clip.createdAt)}</span><span>{SOURCE_LABEL[clip.source]}</span></Meta>
          <button className={`fav ${clip.favorite ? "on" : ""}`} onClick={(e) => { e.stopPropagation(); onFavorite(); }} aria-label="Favorite">
            <Icon name="star" size={14} fill={clip.favorite} />
          </button>
        </div>
      </div>
    </div>
  );
}

/** What each enabled clip button does, under the page title. */
function ButtonHint({ settings: s }: { settings: Settings | null }) {
  if (!s) return null;
  const buttons: [number, number, string][] = [];
  if (s.timedEnabled) buttons.push([s.comboButtons, s.holdFrames, `the last ${s.secondsBefore} seconds`]);
  if (s.comboClipEnabled) buttons.push([s.comboClipButtons, s.comboClipHold, "your last combo"]);
  if (s.conversionClipEnabled) buttons.push([s.conversionClipButtons, s.conversionClipHold, "your last conversion"]);
  if (!buttons.length) return <p className="muted">No clip buttons are on. Turn one on in Settings.</p>;
  return (
    <p className="muted button-hint">
      {buttons.map(([mask, hold, what]) => (
        <span key={what}>Hold <Combo mask={mask} /> for {holdText(hold)} to save {what}.</span>
      ))}
    </p>
  );
}

function holdText(frames: number) {
  return frames < 6 ? `${frames} ${frames === 1 ? "frame" : "frames"}` : `${(frames / 60).toFixed(2).replace(/0$/, "")}s`;
}

/** Shows a still of the clip, and plays it (muted, looping) while hovered. */
function HoverVideo({ src, from, to, playing }: { src: string; from: number; to: number; playing: boolean }) {
  const ref = useRef<HTMLVideoElement>(null);
  const still = from + Math.min(1, to > from ? (to - from) / 2 : 1);
  useEffect(() => {
    const v = ref.current;
    if (!v) return;
    if (playing) {
      v.currentTime = from;
      v.play().catch(() => {});
      let raf = 0;
      const tick = () => {
        if (to > from && v.currentTime >= to) v.currentTime = from;
        raf = requestAnimationFrame(tick);
      };
      raf = requestAnimationFrame(tick);
      return () => cancelAnimationFrame(raf);
    }
    v.pause();
    if (v.readyState >= 1) v.currentTime = still;
  }, [playing, from, to, still]);
  useEffect(() => () => { const v = ref.current; if (v) { v.removeAttribute("src"); v.load(); } }, []);
  return <video ref={ref} src={`${src}#t=${still.toFixed(2)}`} preload="metadata" muted playsInline loop={!(to > from)} />;
}

function Empty({ settings }: { settings: Settings | null }) {
  return (
    <div className="empty">
            <h2>No clips yet</h2>
      <p>
        Play a game on Slippi and hold <Combo mask={settings?.comboButtons ?? 0} /> on your controller right after a combo.
        The clip is saved here when the game ends.
      </p>
      <p className="muted small">
        Combo happened right as the game ended? Hold the same buttons during the next game's countdown, or clip it from the Games tab.
      </p>
    </div>
  );
}

function ComboBuilder({ clips: initial, onClose, onDone }: { clips: Clip[]; onClose: () => void; onDone: () => void }) {
  const toast = useToast();
  const [clips, setClips] = useState(initial);
  const [title, setTitle] = useState("");
  const [busy, setBusy] = useState(false);
  const total = clips.reduce((n, c) => n + c.endFrame - c.startFrame, 0);
  const move = (i: number, d: number) => {
    const j = i + d;
    if (j < 0 || j >= clips.length) return;
    const next = [...clips];
    [next[i], next[j]] = [next[j], next[i]];
    setClips(next);
  };
  const render = async () => {
    setBusy(true);
    try {
      await api.comboVideo(clips.map((c) => c.id), title);
      toast("Combo video ready", "ok");
      onDone();
    } catch (e) {
      toast(errText(e), "error");
      setBusy(false);
    }
  };
  return (
    <div className="modal-backdrop" onClick={busy ? undefined : onClose}>
      <div className="modal" onClick={(e) => e.stopPropagation()}>
        <div className="modal-head">
          <h2>New combo video</h2>
          <button className="btn ghost icon-btn" onClick={onClose} disabled={busy}><Icon name="x" /></button>
        </div>
        <input className="field" placeholder="Title (optional)" value={title} onChange={(e) => setTitle(e.target.value)} />
        <ol className="order">
          {clips.map((c, i) => (
            <li key={c.id}>
              <span className="order-n">{i + 1}</span>
              <span className="order-title">
                <span className="order-name">{c.title}</span>
                <small><Meta><Matchup players={c.game.players} compact /><span>{c.game.stage}</span><span>{seconds(c.endFrame - c.startFrame)}</span>{c.muteMusic && <span>Music off</span>}</Meta></small>
              </span>
              <button className="btn ghost icon-btn" onClick={() => move(i, -1)} disabled={i === 0}><Icon name="up" size={14} /></button>
              <button className="btn ghost icon-btn" onClick={() => move(i, 1)} disabled={i === clips.length - 1}><Icon name="down" size={14} /></button>
              <button className="btn ghost icon-btn" onClick={() => setClips(clips.filter((x) => x.id !== c.id))}><Icon name="x" size={14} /></button>
            </li>
          ))}
        </ol>
        <p className="muted small">
          {clips.length} {clips.length === 1 ? "clip" : "clips"}, {seconds(total)} total. Each clip keeps its own trim and music setting. Clips you already exported are reused, so only new ones are rendered.
        </p>
        <div className="modal-foot">
          <button className="btn ghost" onClick={() => api.watch(clips.map((c) => c.id)).catch((e) => toast(errText(e), "error"))}>
            <Icon name="play" size={14} /> Preview in Dolphin
          </button>
          <button className="btn primary" onClick={render} disabled={busy || clips.length === 0}>
            {busy ? "Rendering…" : "Render video"}
          </button>
        </div>
      </div>
    </div>
  );
}
