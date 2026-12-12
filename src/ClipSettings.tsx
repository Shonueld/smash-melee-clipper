import { useState } from "react";
import { BUTTONS, CHARACTERS, codes, ComboFilter, MOVES, Settings } from "./api";
import { Combo, Glyph, Icon, Toggle } from "./ui";

type Set = <K extends keyof Settings>(k: K, v: Settings[K]) => void;

export type Tab = "general" | "timed" | "combo" | "conversion";

const COMBO_HELP = "A combo is a true combo or tight string: it ends once your opponent is out of hitstun for about 3/4 of a second (and isn't teching or lying down). Example: a shine into up-smash.";
const CONVERSION_HELP = "A conversion is the whole punish after you win neutral: it keeps going through juggles, edgeguards and tech chases, and only ends once your opponent is back on the ground and able to act for about 3/4 of a second. Usually longer than a combo, since one conversion can hold several combos.";

/** The Settings page's tab bar: general settings, then one screen per clip button. */
export function SettingsTabs({ s, tab, setTab }: { s: Settings; tab: Tab; setTab: (t: Tab) => void }) {
  const on: [boolean, number][] = [
    [s.timedEnabled, s.comboButtons],
    [s.comboClipEnabled && !s.comboClipAuto, s.comboClipButtons],
    [s.conversionClipEnabled && !s.conversionClipAuto, s.conversionClipButtons],
  ];
  const active = on.filter(([e]) => e);
  const clash = active.some(([, m], i) => active.some(([, m2], j) => j > i && m === m2));
  const tabBtn = (t: Tab, label: string, enabled?: boolean, mask?: number, auto?: boolean) => (
    <button role="tab" aria-selected={tab === t} className={tab === t ? "on" : ""} onClick={() => setTab(t)}>
      {label} {enabled === undefined ? null : !enabled ? <span className="muted small">off</span> : auto ? <span className="auto-tag">Auto</span> : <Combo mask={mask ?? 0} />}
    </button>
  );
  return (
    <>
      <div className="tabs settings-tabs" role="tablist">
        {tabBtn("general", "General")}
        {tabBtn("timed", "Timed clip", s.timedEnabled, s.comboButtons)}
        {tabBtn("combo", "Combo clip", s.comboClipEnabled, s.comboClipButtons, s.comboClipAuto)}
        {tabBtn("conversion", "Conversion clip", s.conversionClipEnabled, s.conversionClipButtons, s.conversionClipAuto)}
      </div>
      {clash && <p className="warn small">Two clip buttons use the same combo, so each press saves two clips. Pick different buttons.</p>}
    </>
  );
}

/** Clip options shared by every button (shown on the General tab). */
export function SharedClipSettings({ s, set }: { s: Settings; set: Set }) {
  return (
    <section>
      <h2>Clips</h2>
      <div className="fields">
        <div className="field-row">
          <span>Your connect codes<small>Add every account you play on. Only your port triggers clips, combo and conversion clips only count what you did, and the Clips filter lists only your characters. Leave empty to listen to every human player.</small></span>
          <CodesInput value={s.myConnectCode} onChange={(v) => set("myConnectCode", v)} />
        </div>
      </div>
      <Toggle checked={s.endOfGameGrace} onChange={(v) => set("endOfGameGrace", v)} label="Clip the end of the last game from the next countdown"
        hint="Slippi stops recording at GAME!, so for a game-ending moment press your button during the next game's 3-2-1-GO." />
      <Toggle checked={s.suggestHighlights} onChange={(v) => set("suggestHighlights", v)} label="Suggest highlights after each game"
        hint="Kills and big combos you didn't clip show up at the top of Clips, to keep or dismiss. Nothing renders until you keep one." />
      <Toggle checked={s.notifyOnClip} onChange={(v) => set("notifyOnClip", v)} label="Show a notification when a clip is marked" />
      <Toggle checked={s.soundOnClip} onChange={(v) => set("soundOnClip", v)} label="Play a short sound when a clip is marked" />
    </section>
  );
}

/** Connect codes as chips. Stored comma separated. */
export function CodesInput({ value, onChange }: { value: string; onChange: (v: string) => void }) {
  const list = codes(value);
  const [draft, setDraft] = useState("");
  const add = () => {
    const more = codes(draft).filter((c) => !list.includes(c));
    if (more.length) onChange([...list, ...more].join(", "));
    setDraft("");
  };
  return (
    <div className="codes">
      {list.map((c) => (
        <span key={c} className="chip on code-chip">{c}
          <button className="chip-x" aria-label={`Remove ${c}`} onClick={() => onChange(list.filter((x) => x !== c).join(", "))}><Icon name="x" size={10} /></button>
        </span>
      ))}
      <div className="code-add">
        <input className="field code-input" placeholder={list.length ? "Another code" : "ABCD#123"} value={draft} aria-label="Connect code"
          onChange={(e) => setDraft(e.target.value.toUpperCase())}
          onKeyDown={(e) => { if (e.key === "Enter" || e.key === ",") { e.preventDefault(); add(); } else if (e.key === "Backspace" && !draft && list.length) onChange(list.slice(0, -1).join(", ")); }}
          onBlur={add} />
        <button className="btn small" disabled={!draft.trim()} onMouseDown={(e) => e.preventDefault()} onClick={add}><Icon name="plus" size={14} /> Add</button>
      </div>
      <span className="muted small codes-hint">{list.length ? "Play on more than one account? Add each code." : "Type your code and press Add. You can add more than one."}</span>
    </div>
  );
}

type Mode = "off" | "button" | "auto";

/** Off, a button that clips your last one, or clip every one automatically. */
function ModePicker({ noun, enabled, auto, onChange }: { noun: string; enabled: boolean; auto: boolean; onChange: (enabled: boolean, auto: boolean) => void }) {
  const mode: Mode = !enabled ? "off" : auto ? "auto" : "button";
  const opts: [Mode, string][] = [["off", "Off"], ["button", "Button"], ["auto", "Auto"]];
  const hint = {
    off: `No ${noun} clips.`,
    button: `Press your button to save your last ${noun}, from a second before the first hit until the stock is taken or a moment after it ends. If no ${noun} matching the filters happened in the last 30 seconds, it saves the timed length instead.`,
    auto: `No button needed: when each game ends, every ${noun} of yours that passes the filters below is saved as its own clip.`,
  }[mode];
  return (
    <div className="field-row">
      <span>{noun[0].toUpperCase() + noun.slice(1)} clips<small>{hint}</small></span>
      <div className="segmented" role="radiogroup">
        {opts.map(([m, label]) => (
          <button key={m} role="radio" aria-checked={mode === m} className={mode === m ? "on" : ""}
            onClick={() => onChange(m !== "off", m === "auto")}>{label}</button>
        ))}
      </div>
    </div>
  );
}

/** Auto mode with the default filters saves every single one. */
function permissive(f: ComboFilter, noun: string) {
  return f.minComboLength <= 1 && f.minComboPercent <= 0 && !f.comboMustKill && !f.sequence.length && !f.characterFilter.length
    ? <p className="warn small">With these filters every {noun} counts, even two hits. Raise the minimum moves or damage, or require a kill, to keep only the good ones.</p>
    : null;
}

/** One clip button's screen. */
export function ClipButtonSettings({ s, set, setMany, tab }: { s: Settings; set: Set; setMany: (p: Partial<Settings>) => void; tab: Exclude<Tab, "general"> }) {
  return (
    <section>
      {tab === "timed" && (
        <div className="tab-body">
          <p className="muted small tab-intro">Saves a fixed amount of time around the press, whatever happened in it.</p>
          <Toggle checked={s.timedEnabled} onChange={(v) => set("timedEnabled", v)} label="Timed clip button" />
          {s.timedEnabled && (
            <>
              <ButtonPicker mask={s.comboButtons} onChange={(m) => set("comboButtons", m)} />
              <div className="fields">
                <HoldRange value={s.holdFrames} onChange={(v) => set("holdFrames", v)} />
                <Range label="Seconds before the press" hint="Default 20 seconds. Combo and conversion clips also fall back to this when nothing matches." value={s.secondsBefore} min={3} max={60} fmt={(v) => `${v}s`} onChange={(v) => set("secondsBefore", v)} />
                <Range label="Seconds after the press" value={s.secondsAfter} min={0} max={15} fmt={(v) => `${v}s`} onChange={(v) => set("secondsAfter", v)} />
              </div>
            </>
          )}
        </div>
      )}

      {tab === "combo" && (
        <div className="tab-body">
          <p className="muted small tab-intro">{COMBO_HELP}</p>
          <ModePicker noun="combo" enabled={s.comboClipEnabled} auto={s.comboClipAuto}
            onChange={(e, a) => setMany({ comboClipEnabled: e, comboClipAuto: a })} />
          {s.comboClipEnabled && (
            <>
              {!s.comboClipAuto && <>
                <ButtonPicker mask={s.comboClipButtons} onChange={(m) => set("comboClipButtons", m)} />
                <div className="fields">
                  <HoldRange value={s.comboClipHold} onChange={(v) => set("comboClipHold", v)} />
                </div>
              </>}
              {s.comboClipAuto && permissive(s.comboFilter, "combo")}
              <Filters noun="combo" auto={s.comboClipAuto} f={s.comboFilter} onChange={(f) => set("comboFilter", f)} />
            </>
          )}
        </div>
      )}

      {tab === "conversion" && (
        <div className="tab-body">
          <p className="muted small tab-intro">{CONVERSION_HELP}</p>
          <ModePicker noun="conversion" enabled={s.conversionClipEnabled} auto={s.conversionClipAuto}
            onChange={(e, a) => setMany({ conversionClipEnabled: e, conversionClipAuto: a })} />
          {s.conversionClipEnabled && (
            <>
              {!s.conversionClipAuto && <>
                <ButtonPicker mask={s.conversionClipButtons} onChange={(m) => set("conversionClipButtons", m)} />
                <div className="fields">
                  <HoldRange value={s.conversionClipHold} onChange={(v) => set("conversionClipHold", v)} />
                </div>
              </>}
              {s.conversionClipAuto && permissive(s.conversionFilter, "conversion")}
              <Filters noun="conversion" auto={s.conversionClipAuto} f={s.conversionFilter} onChange={(f) => set("conversionFilter", f)} />
            </>
          )}
        </div>
      )}
    </section>
  );
}

export function ButtonPicker({ mask, onChange }: { mask: number; onChange: (m: number) => void }) {
  return (
    <>
      <div className="pad-buttons">
        {BUTTONS.map((b) => (
          <button key={b.bit} className={`pad-btn ${mask & b.bit ? "on" : ""}`} title={b.label} aria-label={b.label}
            aria-pressed={(mask & b.bit) !== 0} onClick={() => onChange(mask ^ b.bit)}><Glyph bit={b.bit} off={!(mask & b.bit)} /></button>
        ))}
      </div>
      {(mask & 0x1000) !== 0 && <p className="warn small">Start pauses the game in offline matches. A D-pad combo is safer.</p>}
      {(mask & 0x0008) !== 0 && <p className="warn small">D-pad Up is the taunt button.</p>}
    </>
  );
}

function HoldRange({ value, onChange }: { value: number; onChange: (v: number) => void }) {
  return <Range label="Hold for" hint="How long the buttons must be held. Longer avoids accidental clips." value={value} min={1} max={120}
    fmt={(v) => `${(v / 60).toFixed(2)}s · ${v} ${v === 1 ? "frame" : "frames"}`} onChange={onChange} />;
}

export function Range({ label, hint, value, min, max, step = 1, fmt, onChange }: { label: string; hint?: string; value: number; min: number; max: number; step?: number; fmt: (v: number) => string; onChange: (v: number) => void }) {
  return (
    <label className="field-row">
      <span>{label}{hint && <small>{hint}</small>}</span>
      <span className="range">
        <input type="range" min={min} max={max} step={step} value={value} onChange={(e) => onChange(Number(e.target.value))} />
        <span className="num">{fmt(value)}</span>
      </span>
    </label>
  );
}

function Chips<T extends number>({ options, value, onChange }: { options: [T, string][]; value: T[]; onChange: (v: T[]) => void }) {
  return (
    <div className="chips">
      {options.map(([id, name]) => (
        <button key={id} className={`chip ${value.includes(id) ? "on" : ""}`} aria-pressed={value.includes(id)}
          onClick={() => onChange(value.includes(id) ? value.filter((x) => x !== id) : [...value, id])}>{name}</button>
      ))}
    </div>
  );
}

const CHAR_OPTIONS: [number, string][] = CHARACTERS.map((n, i) => [i, n] as [number, string]).sort((a, b) => a[1].localeCompare(b[1]));
const pct = (v: number) => `${Math.round(v * 100)}%`;

/** Which combos or conversions count. The defaults keep every one. */
function Filters({ noun, auto, f, onChange }: { noun: "combo" | "conversion"; auto: boolean; f: ComboFilter; onChange: (f: ComboFilter) => void }) {
  const Noun = noun[0].toUpperCase() + noun.slice(1);
  const up = <K extends keyof ComboFilter>(k: K, v: ComboFilter[K]) => onChange({ ...f, [k]: v });
  const [addChar, setAddChar] = useState(15);
  return (
    <div className="filters">
      <h3>{Noun} filters</h3>
      <p className="muted small">{auto ? `Every ${noun} of yours that passes all of these is clipped.` : `The button saves your most recent ${noun} that passes all of these.`} Only {noun}s you did count: the player using one of your connect codes from General.</p>

      <div className="fields">
        <Range label="Minimum moves" value={f.minComboLength} min={1} max={10} fmt={(v) => `${v}`} onChange={(v) => up("minComboLength", v)} />
        <Range label="Minimum damage" hint={`Percent dealt during the ${noun} (1v1 games).`} value={f.minComboPercent} min={0} max={150} step={5} fmt={(v) => (v ? `${v}%` : "Any")} onChange={(v) => up("minComboPercent", v)} />
      </div>
      <Toggle checked={f.comboMustKill} onChange={(v) => up("comboMustKill", v)} label={`${Noun} must take a stock`} />
      <Toggle checked={f.excludeCpus} onChange={(v) => up("excludeCpus", v)} label="Ignore games with CPUs" />
      <Toggle checked={f.oneVsOneOnly} onChange={(v) => up("oneVsOneOnly", v)} label="1v1 games only" />
      <Toggle checked={f.excludeLargeHits} onChange={(v) => up("excludeLargeHits", v)} label={`Ignore ${noun}s that are mostly one big hit`} />
      {f.excludeLargeHits && <div className="fields"><Range label="One hit may do at most" value={f.largeHitThreshold} min={0.3} max={1} step={0.05} fmt={pct} onChange={(v) => up("largeHitThreshold", v)} /></div>}
      <Toggle checked={f.excludeChainGrabs} onChange={(v) => up("excludeChainGrabs", v)} label="Ignore chain grabs" hint={`${Noun}s that are mostly up-throws and pummels by the characters below.`} />
      {f.excludeChainGrabs && (
        <div className="sub">
          <Chips options={CHAR_OPTIONS} value={f.chainGrabbers} onChange={(v) => up("chainGrabbers", v)} />
          <div className="fields"><Range label="Counts as a chain grab at" value={f.chainGrabThreshold} min={0.3} max={1} step={0.05} fmt={pct} onChange={(v) => up("chainGrabThreshold", v)} /></div>
        </div>
      )}
      <Toggle checked={f.excludeWobbles} onChange={(v) => up("excludeWobbles", v)} label="Ignore wobbles" hint={`Ice Climbers ${noun}s with long pummel strings.`} />
      {f.excludeWobbles && <div className="fields"><Range label="Pummels in a row that count as a wobble" value={f.wobbleThreshold} min={2} max={20} fmt={(v) => `more than ${v}`} onChange={(v) => up("wobbleThreshold", v)} /></div>}

      <h4>Your character</h4>
      <div className="field-row column">
        <span>Only when I'm playing as<small>Only count {noun}s done while you're playing these characters. None selected means any character.</small></span>
        <Chips options={CHAR_OPTIONS} value={f.characterFilter} onChange={(v) => up("characterFilter", v)} />
      </div>
      <div className="field-row column">
        <span>Minimum damage when I'm playing as<small>A different minimum damage for {noun}s done while you play a character, replacing the one above. For example, set Jigglypuff to 85% so only rest kills and big punishes count when you play Puff. This is the damage you deal, not damage dealt to that character.</small></span>
        {f.perCharacterMinPercent.map((p, i) => (
          <div className="row" key={i}>
            <span className="grow">{CHARACTERS[p.character]}</span>
            <input className="field small-num" type="number" min={0} max={300} value={p.percent}
              onChange={(e) => up("perCharacterMinPercent", f.perCharacterMinPercent.map((x, j) => (j === i ? { ...x, percent: Number(e.target.value) } : x)))} />
            <span className="muted">%</span>
            <button className="btn ghost icon-btn" aria-label="Remove" onClick={() => up("perCharacterMinPercent", f.perCharacterMinPercent.filter((_, j) => j !== i))}><Icon name="x" size={14} /></button>
          </div>
        ))}
        <div className="row">
          <select value={addChar} onChange={(e) => setAddChar(Number(e.target.value))}>
            {CHAR_OPTIONS.map(([id, n]) => <option key={id} value={id}>{n}</option>)}
          </select>
          <button className="btn small" onClick={() => up("perCharacterMinPercent", [...f.perCharacterMinPercent.filter((x) => x.character !== addChar), { character: addChar, percent: 85 }])}>
            <Icon name="plus" size={14} /> Add
          </button>
        </div>
      </div>

      <h4>Moves</h4>
      <div className="field-row column">
        <span>Move sequence<small>Click moves in order. The {noun} must contain them, as set below. Empty means any moves.</small></span>
        <div className="seq">
          {f.sequence.length ? f.sequence.map((id, i) => (
            <button key={i} className="chip on" title="Remove" onClick={() => up("sequence", f.sequence.filter((_, j) => j !== i))}>
              {MOVES.find((m) => m[0] === id)?.[1] ?? id} <Icon name="x" size={10} />
            </button>
          )) : <span className="muted small">Any moves</span>}
        </div>
        <div className="chips">
          {MOVES.map(([id, n]) => <button key={id} className="chip" onClick={() => up("sequence", [...f.sequence, id])}>{n}</button>)}
        </div>
      </div>
      <label className="field-row">
        <span>Sequence must appear</span>
        <select value={f.sequenceMode} onChange={(e) => up("sequenceMode", e.target.value)}>
          <option value="include">Anywhere in the {noun}</option>
          <option value="start">At the start</option>
          <option value="end">At the end</option>
          <option value="exact">As the whole {noun}</option>
        </select>
      </label>
    </div>
  );
}
