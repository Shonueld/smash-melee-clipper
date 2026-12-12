import { useEffect, useMemo, useRef, useState } from "react";
import { ago, api, Clip, coveringMaster, fileUrl, FPS, Highlight, LibraryData, myPlayers, opponentOf, PlayerSummary, seconds, Settings, Suggestion } from "./api";
import { ClipArt, Combo, errText, Icon, Matchup, Meta, useToast } from "./ui";
import { FastPlayer } from "./Player";

const opponentKey = (p: PlayerSummary) => (p.code || p.name).toUpperCase();
const opponentLabel = (p: PlayerSummary) => (p.code && p.name && p.code !== p.name ? `${p.name} (${p.code})` : p.code || p.name);

/** Words a search can match: "4 hits", "62%", "kill", "combo". */
function tagText(h?: Highlight | null) {
  if (!h) return "";
  return `${h.moves} hits ${h.moves}-hit ${Math.round(h.damage)}% ${h.didKill ? "kill" : ""} ${h.kind === "conversion" ? "punish conversion" : "combo"}`;
}

export function HighlightTags({ h }: { h: Highlight }) {
  return (
    <>
      <span>{h.moves} {h.moves === 1 ? "hit" : "hits"}</span>
      <span>{Math.round(h.damage)}%</span>
      {h.didKill && <span className="kill">Kill</span>}
    </>
  );
}

/** Highlights the app found after your games, to keep or dismiss. */
function Suggestions({ items, onChanged, onOpen }: { items: Suggestion[]; onChanged: () => void; onOpen: (id: string) => void }) {
  const toast = useToast();
  const [open, setOpen] = useState(true);
  const [busy, setBusy] = useState<string | null>(null);
  const [preview, setPreview] = useState<Suggestion | null>(null);
  const dismiss = async (s: Suggestion) => {
    try { await api.dismissSuggestion(s.id); onChanged(); } catch (e) { toast(errText(e), "error"); }
    setPreview(null);
  };
  const keep = async (s: Suggestion) => {
    setBusy(s.id);
    try { const c = await api.keepSuggestion(s.id); onChanged(); toast("Added to your clips", "ok"); setPreview(null); onOpen(c.id); }
    catch (e) { toast(errText(e), "error"); }
    setBusy(null);
  };
  return (
    <section className="suggest">
      <div className="suggest-head">
        <button className="suggest-toggle" onClick={() => setOpen(!open)} aria-expanded={open}>
          <Icon name="bolt" size={14} /> <strong>Suggested</strong>
          <span className="muted">{items.length} {items.length === 1 ? "highlight" : "highlights"} from your recent games you didn't clip</span>
          <Icon name={open ? "up" : "down"} size={12} />
        </button>
        {open && items.length > 1 && (
          <button className="btn ghost small" onClick={async () => { for (const s of items) await api.dismissSuggestion(s.id); onChanged(); }}>Dismiss all</button>
        )}
      </div>
      {open && (
        <div className="suggest-list">
          {items.map((s) => (
            <div key={s.id} className="suggest-item">
              <button className={`suggest-icon ${s.highlight.didKill ? "kill" : ""}`} title="Watch it" aria-label="Watch it" onClick={() => setPreview(s)}>
                <span className="suggest-icon-label">{s.highlight.didKill ? "KO" : `${Math.round(s.highlight.damage)}%`}</span>
                <span className="suggest-icon-play"><Icon name="play" size={14} /></span>
              </button>
              <button className="suggest-text" onClick={() => setPreview(s)}>
                <div className="card-title">{s.title.split(", ")[0]}</div>
                <div className="suggest-tags"><HighlightTags h={s.highlight} /><span className="muted">{s.game.stage}</span><span className="muted">{ago(s.game.playedAt)}</span></div>
              </button>
              <div className="row">
                <button className="btn ghost small" onClick={() => setPreview(s)}><Icon name="play" size={12} /> Watch</button>
                <button className="btn ghost small" disabled={busy === s.id} onClick={() => dismiss(s)}>Dismiss</button>
                <button className="btn primary small" disabled={busy === s.id} onClick={() => keep(s)}><Icon name="plus" size={14} /> Keep</button>
              </div>
            </div>
          ))}
        </div>
      )}
      {preview && (
        <div className="modal-backdrop" onClick={() => setPreview(null)}>
          <div className="modal wide" onClick={(e) => e.stopPropagation()}>
            <div className="modal-head">
              <div>
                <h2>{preview.title.split(", ")[0]}</h2>
                <div className="suggest-tags"><HighlightTags h={preview.highlight} /><span className="muted">{preview.game.stage}</span><span className="muted">{ago(preview.game.playedAt)}</span></div>
              </div>
              <button className="btn ghost icon-btn" aria-label="Close" onClick={() => setPreview(null)}><Icon name="x" /></button>
            </div>
            <div className="stage suggest-stage">
              <FastPlayer replay={preview.game.replay} start={preview.startFrame} end={preview.endFrame}
                onError={(m) => toast(m || "The fast preview couldn't load this replay.", "error")}
                badge={<><Icon name="bolt" size={12} /> Fast preview</>} />
            </div>
            <div className="modal-foot">
              <button className="btn ghost" onClick={() => dismiss(preview)}>Dismiss</button>
              <button className="btn primary" disabled={busy === preview.id} onClick={() => keep(preview)}><Icon name="plus" size={14} /> Keep as a clip</button>
            </div>
          </div>
        </div>
      )}
    </section>
  );
}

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
  const [stage, setStage] = useState("");
  const [opponent, setOpponent] = useState("");
  const [killsOnly, setKillsOnly] = useState(false);
  const [selected, setSelected] = useState<string[]>([]);
  const [building, setBuilding] = useState(false);

  // With a connect code set, the filter lists only the characters you played.
  const code = settings?.myConnectCode;
  const oppOf = (c: Clip) => opponentOf(c.game.players, code, c.highlight);
  const characters = useMemo(
    () => [...new Set(lib.clips.flatMap((c) => myPlayers(c.game.players, code).map((p) => p.character)))].sort(),
    [lib.clips, code],
  );
  const stages = useMemo(() => [...new Set(lib.clips.map((c) => c.game.stage))].sort(), [lib.clips]);
  const opponents = useMemo(() => {
    const m = new Map<string, string>();
    for (const c of lib.clips) {
      const o = oppOf(c);
      if (o && o.name !== "CPU") m.set(opponentKey(o), opponentLabel(o));
    }
    return [...m.entries()].sort((a, b) => a[1].localeCompare(b[1]));
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [lib.clips, code]);
  const filtering = !!(query || favOnly || character || stage || opponent || killsOnly);
  const clips = lib.clips.filter((c) => {
    if (favOnly && !c.favorite) return false;
    if (character && !myPlayers(c.game.players, code).some((p) => p.character === character)) return false;
    if (stage && c.game.stage !== stage) return false;
    if (opponent) { const o = oppOf(c); if (!o || opponentKey(o) !== opponent) return false; }
    if (killsOnly && !c.highlight?.didKill) return false;
    if (query) {
      const hay = `${c.title} ${c.game.stage} ${c.game.players.map((p) => `${p.character} ${p.name} ${p.code}`).join(" ")} ${tagText(c.highlight)}`.toLowerCase();
      if (!query.toLowerCase().split(/\s+/).every((w) => hay.includes(w))) return false;
    }
    return true;
  });
  const clearFilters = () => { setQuery(""); setFavOnly(false); setCharacter(""); setStage(""); setOpponent(""); setKillsOnly(false); };

  const toggle = (id: string) => setSelected((s) => (s.includes(id) ? s.filter((x) => x !== id) : [...s, id]));

  return (
    <div className="page">
      <div className="page-head">
        <div>
          <h1>Clips</h1>
          <ButtonHint settings={settings} />
        </div>
      </div>

      {lib.suggestions.length > 0 && <Suggestions items={lib.suggestions} onChanged={onChanged} onOpen={onOpen} />}

      {lib.clips.length > 0 && (
        <div className="filter-row">
          <input className="search" placeholder="Search names, codes, moves…" value={query} onChange={(e) => setQuery(e.target.value)} />
          <select value={character} onChange={(e) => setCharacter(e.target.value)} aria-label="Character">
            <option value="">{code ? "All my characters" : "All characters"}</option>
            {characters.map((c) => <option key={c}>{c}</option>)}
          </select>
          <select value={stage} onChange={(e) => setStage(e.target.value)} aria-label="Stage">
            <option value="">All stages</option>
            {stages.map((c) => <option key={c}>{c}</option>)}
          </select>
          {opponents.length > 0 && (
            <select value={opponent} onChange={(e) => setOpponent(e.target.value)} aria-label="Opponent">
              <option value="">All opponents</option>
              {opponents.map(([k, label]) => <option key={k} value={k}>{label}</option>)}
            </select>
          )}
          <button className={`chip ${killsOnly ? "on" : ""}`} aria-pressed={killsOnly} onClick={() => setKillsOnly(!killsOnly)}>Kills</button>
          <button className={`chip ${favOnly ? "on" : ""}`} aria-pressed={favOnly} onClick={() => setFavOnly(!favOnly)}><Icon name="star" size={12} fill={favOnly} /> Favorites</button>
          {filtering && <button className="btn ghost small" onClick={clearFilters}>Clear</button>}
          <span className="muted small grow-right">{filtering ? `${clips.length} of ${lib.clips.length}` : `${lib.clips.length} ${lib.clips.length === 1 ? "clip" : "clips"}`}</span>
        </div>
      )}

      {lib.clips.length === 0 ? (
        <Empty settings={settings} />
      ) : clips.length === 0 ? (
        <div className="empty small-empty">
          <p>No clips match these filters.</p>
          <button className="btn" onClick={clearFilters}>Clear filters</button>
        </div>
      ) : (
        <div className="grid" style={{ ["--card-ar" as string]: settings?.widescreen ? "16 / 9" : "4 / 3" }}>
          {clips.map((c) => (
            <ClipCard key={c.id} clip={c} opponent={oppOf(c)} selected={selected.includes(c.id)} selecting={selected.length > 0} onSelect={() => toggle(c.id)} onOpen={() => onOpen(c.id)}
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

function ClipCard({ clip, opponent, selected, selecting, onSelect, onOpen, onFavorite }: {
  clip: Clip; opponent?: PlayerSummary; selected: boolean; selecting: boolean; onSelect: () => void; onOpen: () => void; onFavorite: () => void;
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
        {clip.highlight && <span className="badge tags"><HighlightTags h={clip.highlight} /></span>}
        {clip.muteMusic && <span className="badge mute" title="Music off"><Icon name="musicOff" size={12} /></span>}
        <button className={`check ${selected ? "on" : ""}`} onClick={(e) => { e.stopPropagation(); onSelect(); }} aria-label="Select">
          <Icon name="check" size={13} />
        </button>
      </div>
      <div className="card-body">
        <div className="card-title">{clip.title}</div>
        <div className="card-meta">
          <Meta>
            {opponent && opponent.name !== "CPU" && <span title={opponent.code || undefined}>vs {opponent.name}</span>}
            <span>{clip.game.stage}</span>
            <span>{ago(clip.createdAt)}</span>
          </Meta>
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
  if (s.comboClipEnabled && !s.comboClipAuto) buttons.push([s.comboClipButtons, s.comboClipHold, "your last combo"]);
  if (s.conversionClipEnabled && !s.conversionClipAuto) buttons.push([s.conversionClipButtons, s.conversionClipHold, "your last conversion"]);
  const auto = [s.comboClipEnabled && s.comboClipAuto && "combo", s.conversionClipEnabled && s.conversionClipAuto && "conversion"].filter(Boolean) as string[];
  if (!buttons.length && !auto.length) return <p className="muted">No clip buttons are on. Turn one on in Settings.</p>;
  return (
    <p className="muted button-hint">
      {buttons.map(([mask, hold, what]) => (
        <span key={what}>Hold <Combo mask={mask} /> for {holdText(hold)} to save {what}.</span>
      ))}
      {auto.length > 0 && <span>Every {auto.join(" and ")} that passes your filters is saved when the game ends.</span>}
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
  const mask = settings?.timedEnabled !== false ? settings?.comboButtons : settings?.comboClipEnabled ? settings.comboClipButtons : settings?.conversionClipButtons;
  return (
    <div className="empty">
      <h2>No clips yet</h2>
      <ol className="steps">
        <li><span className="step-n">1</span><div><strong>Play on Slippi</strong><span className="muted">Online, unranked or against a CPU. Keep this app running, it can sit in the tray.</span></div></li>
        <li><span className="step-n">2</span><div><strong>Hold <Combo mask={mask ?? 0} /> after something good</strong><span className="muted">You'll hear a chime. Nothing else happens in game.</span></div></li>
        <li><span className="step-n">3</span><div><strong>Find it here</strong><span className="muted">The clip appears when the game ends, and the MP4 renders in the background.</span></div></li>
      </ol>
      <p className="muted small">Forgot to press it? Big combos you didn't clip show up as suggestions here, and the Games tab lets you clip any moment of today's games.</p>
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
