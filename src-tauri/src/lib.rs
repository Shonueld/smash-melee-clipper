mod applog;
mod chime;
mod combo;
mod dolphin;
mod hidden;
mod library;
mod media;
mod settings;
mod share;
mod slp;
mod update;
mod watcher;

use std::path::{Path, PathBuf};
use std::sync::Arc;

use parking_lot::{Mutex, RwLock};
use serde::{Deserialize, Serialize};
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_notification::NotificationExt;

use crate::dolphin::{Look, Segment};
use crate::library::{Clip, ClipSource, GameSummary, Library, LibraryData};
use crate::settings::Settings;
use crate::slp::{SlpReader, FIRST_FRAME};
use crate::watcher::{ReplayWatcher, WatchEvent};

struct AppState {
    app_data: PathBuf,
    settings: Arc<RwLock<Settings>>,
    library: Arc<Mutex<Library>>,
    watcher: Mutex<Option<ReplayWatcher>>,
    /// Only one Dolphin dump at a time.
    render_lock: Mutex<()>,
    /// A Slippi game is being played right now.
    in_game: Arc<std::sync::atomic::AtomicBool>,
    /// When each clip was last edited, so background renders wait for edits to settle.
    edited: Mutex<std::collections::HashMap<String, std::time::Instant>>,
    /// Clips whose background render failed, with the render key that failed.
    failed: Mutex<std::collections::HashMap<String, String>>,
    /// The clip open in the editor. It isn't auto-rendered while the user trims it.
    editing: Mutex<Option<String>>,
}

use std::sync::atomic::Ordering;

fn look_key(s: &Settings) -> String {
    format!("{}{}{}{}", Look::from_settings(s, false).key(), s.resolution, s.video_backend, s.quality)
}

fn render_key_for(clip: &Clip, s: &Settings) -> String {
    clip.render_key(&look_key(s))
}

fn render_ready(clip: &Clip, s: &Settings) -> bool {
    matches!((&clip.video, &clip.video_key), (Some(v), Some(k)) if *k == render_key_for(clip, s) && Path::new(v).exists())
}

/// The clip's full render, if it can still be used with the current settings.
fn usable_master<'a>(clip: &'a Clip, s: &Settings) -> Option<&'a library::Master> {
    // Any earlier render of the range works; settings changes apply to the next Dolphin render.
    let _ = s;
    clip.master.as_ref().filter(|m| m.mute_music == clip.mute_music && Path::new(&m.path).exists())
}

/// The trim fits inside the full render, so it can be cut instead of rendered.
fn covered(clip: &Clip, s: &Settings) -> bool {
    usable_master(clip, s).is_some_and(|m| m.start_frame <= clip.start_frame && clip.end_frame <= m.end_frame)
}

/// Marks what the UI needs to know about the full render.
fn for_ui(mut c: Clip, s: &Settings) -> Clip {
    let ok = usable_master(&c, s).is_some();
    let look = look_key(s);
    if let Some(m) = c.master.as_mut() {
        m.current = ok;
        m.outdated = m.look != look;
    }
    c
}

/// When the trim is exactly the full render, that file is the clip's video.
fn adopt_master(clip: &mut Clip, s: &Settings) {
    let key = render_key_for(clip, s);
    if let Some(m) = usable_master(clip, s) {
        if m.start_frame == clip.start_frame && m.end_frame == clip.end_frame && clip.video.as_deref() != Some(m.path.as_str()) {
            let path = m.path.clone();
            if let Some(old) = clip.video.replace(path.clone()) {
                if old != path {
                    let _ = std::fs::remove_file(old);
                }
            }
            clip.video_key = Some(key);
        }
    }
}

/// Makes the library card still from the clip's video (about 30 KB, a fraction of a second).
fn make_thumb(state: &AppState, ffmpeg: &Path, id: &str) {
    let (video, mid, old, dir) = {
        let lib = state.library.lock();
        let Some(c) = lib.get(id) else { return };
        let (video, from) = match (&c.master, &c.video) {
            (Some(m), _) if Path::new(&m.path).exists() && m.start_frame <= c.start_frame && c.end_frame <= m.end_frame => (m.path.clone(), (c.start_frame - m.start_frame) as f64 / 60.0),
            (_, Some(v)) if Path::new(v).exists() => (v.clone(), 0.0),
            _ => return,
        };
        // The last hit of the combo is the best still; otherwise a second in.
        let at = match &c.highlight {
            Some(h) if h.peak_frame > c.start_frame && h.peak_frame < c.end_frame => (h.peak_frame - c.start_frame) as f64 / 60.0,
            _ => ((c.end_frame - c.start_frame) as f64 / 60.0 / 2.0).min(1.0),
        };
        (video, from + at, c.thumb.clone(), lib.dir.clone())
    };
    let out = dir.join("exports").join("thumbs").join(format!("{}-{}.jpg", &id[..8.min(id.len())], short_hash(&format!("{video}{mid}"))));
    if old.as_deref() == Some(out.to_string_lossy().as_ref()) && out.exists() {
        return;
    }
    if media::thumbnail(ffmpeg, Path::new(&video), mid, &out).is_err() {
        return;
    }
    let mut lib = state.library.lock();
    if let Some(c) = lib.get_mut(id) {
        if let Some(o) = c.thumb.replace(out.display().to_string()) {
            if Path::new(&o) != out {
                let _ = std::fs::remove_file(o);
            }
        }
    }
    let _ = lib.save();
}

/// Clips rendered before v0.5.1 have only a video: it becomes the full render.
fn migrate_masters(lib: &mut Library, s: &Settings) {
    let mut changed = false;
    for c in lib.data.clips.iter_mut().filter(|c| c.master.is_none()) {
        if render_ready(c, s) {
            c.master = Some(library::Master {
                path: c.video.clone().unwrap(),
                start_frame: c.start_frame,
                end_frame: c.end_frame,
                mute_music: c.mute_music,
                look: look_key(s),
                current: false,
                outdated: false,
            });
            changed = true;
        }
    }
    if changed {
        let _ = lib.save();
    }
}

/// Appends to render.log in the library folder, for troubleshooting exports.
fn render_log(lib_dir: &Path, text: &str) {
    use std::io::Write;
    if text.contains("FAILED") {
        applog::error(&format!("render failed, see render.log in the library folder: {}", text.lines().last().unwrap_or("")));
    }
    let _ = std::fs::create_dir_all(lib_dir);
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(lib_dir.join("render.log")) {
        let _ = writeln!(f, "--- {}\n{}", chrono::Local::now().format("%Y-%m-%d %H:%M:%S"), text.trim_end());
    }
}

type Res<T> = Result<T, String>;

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

fn start_watcher(app: &AppHandle, state: &AppState) {
    // Dropping the old watcher stops it.
    *state.watcher.lock() = None;
    let handle = app.clone();
    let w = ReplayWatcher::start(state.settings.clone(), state.library.clone(), move |ev| {
        let st = handle.state::<AppState>();
        if let WatchEvent::Status { live, .. } = &ev {
            st.in_game.store(live.is_some(), Ordering::SeqCst);
        }
        let s = st.settings.read().clone();
        if matches!(ev, WatchEvent::Marked { .. }) && s.sound_on_clip {
            chime::play();
        }
        match &ev {
            WatchEvent::Marked { end_of_game, .. } if s.notify_on_clip => {
                let body = if *end_of_game { "Saved the end of your last game." } else { "Clip marked. It's saved when the game ends." };
                let _ = handle.notification().builder().title("Melee Clipper").body(body).show();
            }
            WatchEvent::ClipsSaved { count, title } if s.notify_on_clip => {
                let body = if *count == 1 { format!("Saved: {title}") } else { format!("Saved {count} clips from {title}") };
                let _ = handle.notification().builder().title("Clip saved").body(body).show();
            }
            _ => {}
        }
        let _ = handle.emit("watch", ev);
    });
    *state.watcher.lock() = Some(w);
}

// ---------- settings ----------

#[tauri::command]
fn get_settings(state: State<AppState>) -> Settings {
    state.settings.read().clone()
}

#[tauri::command]
fn save_settings(app: AppHandle, state: State<AppState>, settings: Settings) -> Res<()> {
    let old = state.settings.read().clone();
    settings::save(&state.app_data, &settings).map_err(err)?;
    *state.settings.write() = settings.clone();
    if old.library_dir != settings.library_dir {
        let mut l = Library::open(&settings.library_dir);
        migrate_masters(&mut l, &settings);
        *state.library.lock() = l;
        let _ = app.emit("watch", WatchEvent::LibraryChanged);
    }
    state.library.lock().mute_default = settings.remove_music_default;
    if old.replay_dir != settings.replay_dir
        || old.combo_buttons != settings.combo_buttons
        || old.hold_frames != settings.hold_frames
        || old.timed_enabled != settings.timed_enabled
        || old.combo_clip_enabled != settings.combo_clip_enabled
        || old.combo_clip_buttons != settings.combo_clip_buttons
        || old.combo_clip_hold != settings.combo_clip_hold
        || old.conversion_clip_enabled != settings.conversion_clip_enabled
        || old.conversion_clip_buttons != settings.conversion_clip_buttons
        || old.conversion_clip_hold != settings.conversion_clip_hold
        || old.combo_clip_auto != settings.combo_clip_auto
        || old.conversion_clip_auto != settings.conversion_clip_auto
        || old.my_connect_code != settings.my_connect_code
    {
        start_watcher(&app, &state);
    }
    Ok(())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Health {
    replay_dir: bool,
    dolphin: bool,
    iso: bool,
    ffmpeg: Option<String>,
}

#[tauri::command]
fn health(state: State<AppState>) -> Health {
    let s = state.settings.read().clone();
    Health {
        replay_dir: Path::new(&s.replay_dir).is_dir(),
        dolphin: Path::new(&s.dolphin_path).is_file(),
        iso: Path::new(&s.iso_path).is_file(),
        ffmpeg: media::find_ffmpeg(&s.ffmpeg_path, &state.app_data).map(|p| p.display().to_string()),
    }
}

#[tauri::command]
async fn download_ffmpeg(app: AppHandle) -> Res<String> {
    let data = app.state::<AppState>().app_data.clone();
    let h = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        media::download_ffmpeg(&data, &|p| {
            let _ = h.emit("job", Job { id: "ffmpeg".into(), label: "Downloading ffmpeg".into(), progress: p, done: false });
        })
    })
    .await
    .map_err(err)?
    .map(|p| p.display().to_string())
    .map_err(err)
}

// ---------- setup, updates, logs ----------

#[tauri::command]
fn detect_paths() -> settings::Detected {
    settings::detect()
}

#[tauri::command]
async fn check_update() -> Res<Option<update::Update>> {
    tauri::async_runtime::spawn_blocking(update::check).await.map_err(err)?.map_err(|e| {
        applog::warn(&format!("update check failed: {e:#}"));
        err(e)
    })
}

#[tauri::command]
async fn install_update(app: AppHandle, update: update::Update) -> Res<()> {
    applog::info(&format!("updating to {}", update.version));
    let dir = std::env::temp_dir().join("melee-clipper-update");
    let h = app.clone();
    let path = tauri::async_runtime::spawn_blocking(move || {
        update::download(&update, &dir, &|p| {
            let _ = h.emit("job", Job { id: "update".into(), label: "Downloading update".into(), progress: p, done: false });
        })
    })
    .await
    .map_err(err)?
    .map_err(|e| {
        applog::error(&format!("update download failed: {e:#}"));
        err(e)
    })?;
    if !cfg!(windows) {
        return Err(format!("Downloaded to {}", path.display()));
    }
    update::run_installer(&path).map_err(err)?;
    app.exit(0);
    Ok(())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct CrashReport {
    path: String,
    text: String,
    log: String,
}

#[tauri::command]
fn pending_crash(state: State<AppState>) -> Option<CrashReport> {
    let (path, text) = applog::pending_crash(&state.app_data)?;
    Some(CrashReport { path: path.display().to_string(), text, log: applog::tail(40) })
}

#[tauri::command]
fn dismiss_crash(path: String) {
    applog::dismiss_crash(Path::new(&path));
}

#[tauri::command]
fn log_file(state: State<AppState>) -> String {
    applog::dir(&state.app_data).join("melee-clipper.log").display().to_string()
}

#[tauri::command]
fn app_version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

#[tauri::command]
fn repo() -> &'static str {
    update::REPO
}

// ---------- library ----------

#[tauri::command]
fn get_library(state: State<AppState>) -> LibraryData {
    let s = state.settings.read().clone();
    let lib = state.library.lock();
    let now = chrono::Local::now();
    LibraryData {
        clips: lib.data.clips.iter().cloned().map(|c| for_ui(c, &s)).collect(),
        recent_games: lib.data.recent_games.iter().filter(|g| g.is_recent(now)).cloned().collect(),
        suggestions: lib.data.suggestions.iter().filter(|x| x.game.is_recent(now)).cloned().collect(),
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ClipPatch {
    title: Option<String>,
    start_frame: Option<i32>,
    end_frame: Option<i32>,
    mute_music: Option<bool>,
    favorite: Option<bool>,
}

#[tauri::command]
fn update_clip(state: State<AppState>, id: String, patch: ClipPatch) -> Res<Clip> {
    state.edited.lock().insert(id.clone(), std::time::Instant::now());
    let mut lib = state.library.lock();
    let c = lib.get_mut(&id).ok_or("Clip not found")?;
    if let Some(t) = patch.title {
        c.title = t.trim().to_string();
    }
    if let Some(s) = patch.start_frame {
        c.start_frame = s.clamp(FIRST_FRAME, c.game.last_frame - 30);
    }
    if let Some(e) = patch.end_frame {
        c.end_frame = e.clamp(c.start_frame + 30, c.game.last_frame);
    }
    if c.end_frame <= c.start_frame {
        c.end_frame = (c.start_frame + 30).min(c.game.last_frame);
    }
    if let Some(m) = patch.mute_music {
        c.mute_music = m;
    }
    if let Some(f) = patch.favorite {
        c.favorite = f;
    }
    let s = state.settings.read().clone();
    adopt_master(c, &s);
    let out = for_ui(c.clone(), &s);
    lib.save().map_err(err)?;
    Ok(out)
}

#[tauri::command]
fn delete_clip(state: State<AppState>, id: String) -> Res<()> {
    state.library.lock().delete(&id).map_err(err)
}

/// Keeps a suggested highlight as a real clip (it then renders like any new clip).
#[tauri::command]
fn keep_suggestion(state: State<AppState>, id: String) -> Res<Clip> {
    let mut lib = state.library.lock();
    let pos = lib.data.suggestions.iter().position(|x| x.id == id).ok_or("That suggestion is gone")?;
    let sug = lib.data.suggestions.remove(pos);
    let h = &sug.highlight;
    let clip = lib
        .add_clip_range(Path::new(&sug.game.replay), &sug.game, h.peak_frame, sug.start_frame, sug.end_frame, ClipSource::Manual, &[h.attacker], combo::PunishKind::Conversion)
        .map_err(err)?;
    Ok(clip)
}

#[tauri::command]
fn dismiss_suggestion(state: State<AppState>, id: String) -> Res<()> {
    let mut lib = state.library.lock();
    lib.data.suggestions.retain(|x| x.id != id);
    lib.save().map_err(err)
}

#[tauri::command]
fn duplicate_clip(state: State<AppState>, id: String) -> Res<Clip> {
    let mut lib = state.library.lock();
    let mut c = lib.get(&id).ok_or("Clip not found")?.clone();
    c.id = uuid::Uuid::new_v4().to_string();
    c.title = format!("{} (copy)", c.title);
    c.created_at = chrono::Local::now();
    c.video = None;
    c.video_key = None;
    c.master = None;
    c.thumb = None;
    lib.data.clips.insert(0, c.clone());
    lib.save().map_err(err)?;
    Ok(c)
}

/// Clip a game from the app: by default the last N seconds.
#[tauri::command]
fn clip_game(state: State<AppState>, replay: String, mark_frame: Option<i32>) -> Res<Clip> {
    let s = state.settings.read().clone();
    let r = SlpReader::read_all(&replay).map_err(err)?;
    let played_at = std::fs::metadata(&replay)
        .and_then(|m| m.modified())
        .map(chrono::DateTime::<chrono::Local>::from)
        .unwrap_or_else(|_| chrono::Local::now());
    let game = GameSummary::from_reader(&r, played_at).ok_or("Couldn't read that replay")?;
    let mark = mark_frame.unwrap_or(game.last_frame);
    let after = if mark_frame.is_some() { s.seconds_after } else { 0.0 };
    let ports = combo::listening_ports(&r, &s.my_connect_code);
    let who: Vec<usize> = (0..4).filter(|&p| ports[p]).collect();
    let mut lib = state.library.lock();
    lib.add_clip(Path::new(&replay), &game, mark, s.seconds_before, after, ClipSource::Manual, &who).map_err(err)
}

/// Clip an exact range of a game, picked in the fast preview.
#[tauri::command]
fn clip_range(state: State<AppState>, replay: String, start_frame: i32, end_frame: i32) -> Res<Clip> {
    let r = SlpReader::read_all(&replay).map_err(err)?;
    let played_at = std::fs::metadata(&replay)
        .and_then(|m| m.modified())
        .map(chrono::DateTime::<chrono::Local>::from)
        .unwrap_or_else(|_| chrono::Local::now());
    let game = GameSummary::from_reader(&r, played_at).ok_or("Couldn't read that replay")?;
    let start = start_frame.clamp(FIRST_FRAME, game.last_frame - 30);
    let end = end_frame.clamp(start + 30, game.last_frame);
    let ports = combo::listening_ports(&r, &state.settings.read().my_connect_code);
    let who: Vec<usize> = (0..4).filter(|&p| ports[p]).collect();
    let mut lib = state.library.lock();
    let mut c = lib.add_clip(Path::new(&replay), &game, end, (end - start) as f32 / 60.0, 0.0, ClipSource::Manual, &who).map_err(err)?;
    if c.start_frame != start {
        if let Some(stored) = lib.get_mut(&c.id) {
            stored.start_frame = start;
            c = stored.clone();
        }
        lib.save().map_err(err)?;
    }
    Ok(c)
}

/// The raw replay file, for the fast preview.
#[tauri::command]
fn replay_bytes(path: String) -> Res<tauri::ipc::Response> {
    if !path.to_lowercase().ends_with(".slp") {
        return Err("Not a replay".into());
    }
    Ok(tauri::ipc::Response::new(std::fs::read(&path).map_err(err)?))
}

/// The editor tells us which clip is open so it isn't re-rendered mid-trim.
#[tauri::command]
fn set_editing(state: State<AppState>, id: Option<String>) {
    *state.editing.lock() = id;
}

/// A small image shown under the cursor when a video is dragged out of the app.
#[tauri::command]
fn drag_icon(state: State<AppState>) -> Res<String> {
    let p = state.app_data.join("drag-icon.png");
    if !p.exists() {
        std::fs::create_dir_all(&state.app_data).map_err(err)?;
        std::fs::write(&p, include_bytes!("../icons/128x128.png")).map_err(err)?;
    }
    Ok(p.display().to_string())
}

/// Turns music off (or on) for every clip.
#[tauri::command]
fn set_all_music(state: State<AppState>, mute: bool) -> Res<usize> {
    let mut lib = state.library.lock();
    let mut n = 0;
    for c in lib.data.clips.iter_mut().filter(|c| c.mute_music != mute) {
        c.mute_music = mute;
        n += 1;
    }
    lib.save().map_err(err)?;
    Ok(n)
}

/// Lets the user add an older replay from disk.
#[tauri::command]
fn import_replay(state: State<AppState>, path: String) -> Res<GameSummary> {
    let r = SlpReader::read_all(&path).map_err(err)?;
    let played_at = std::fs::metadata(&path)
        .and_then(|m| m.modified())
        .map(chrono::DateTime::<chrono::Local>::from)
        .unwrap_or_else(|_| chrono::Local::now());
    let g = GameSummary::from_reader(&r, played_at).ok_or("Couldn't read that replay")?;
    let mut lib = state.library.lock();
    lib.push_recent(g.clone());
    lib.save().map_err(err)?;
    Ok(g)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct TimelinePlayer {
    port: u8,
    character: String,
    percent: Vec<f32>,
    stock_lost: Vec<i32>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Timeline {
    first_frame: i32,
    last_frame: i32,
    step: i32,
    players: Vec<TimelinePlayer>,
}

/// Percent curves and stock losses for drawing the editor timeline.
#[tauri::command]
fn clip_timeline(state: State<AppState>, id: String) -> Res<Timeline> {
    let replay = state.library.lock().get(&id).ok_or("Clip not found")?.replay.clone();
    timeline_for(&replay)
}

#[tauri::command]
fn game_timeline(replay: String) -> Res<Timeline> {
    timeline_for(&replay)
}

fn timeline_for(replay: &str) -> Res<Timeline> {
    let r = SlpReader::read_all(replay).map_err(err)?;
    let start = r.start.as_ref().ok_or("Bad replay")?;
    let step = 4;
    let mut players = Vec::new();
    for p in &start.players {
        let i = (p.port - 1) as usize;
        let mut percent = Vec::new();
        let mut stock_lost = Vec::new();
        let mut prev_stocks = None;
        let mut f = FIRST_FRAME;
        while f <= r.last_frame() {
            if let Some(fr) = r.frame(f) {
                let pf = fr.players[i];
                if (f - FIRST_FRAME) % step == 0 {
                    percent.push(pf.percent);
                }
                if let Some(ps) = prev_stocks {
                    if pf.stocks < ps && pf.present {
                        stock_lost.push(f);
                    }
                }
                if pf.present {
                    prev_stocks = Some(pf.stocks);
                }
            }
            f += 1;
        }
        players.push(TimelinePlayer { port: p.port, character: slp::character_name(p.character_id).into(), percent, stock_lost });
    }
    Ok(Timeline { first_frame: FIRST_FRAME, last_frame: r.last_frame(), step, players })
}

// ---------- playback & export ----------

#[tauri::command]
fn watch_clips(state: State<AppState>, ids: Vec<String>) -> Res<()> {
    let s = state.settings.read().clone();
    let lib = state.library.lock();
    let clips: Vec<&Clip> = ids.iter().filter_map(|id| lib.get(id)).collect();
    if clips.is_empty() {
        return Err("Nothing to play".into());
    }
    let segs: Vec<Segment> = clips.iter().map(|c| Segment { replay: c.replay.clone(), start_frame: c.start_frame, end_frame: c.end_frame }).collect();
    let mute = clips.iter().all(|c| c.mute_music);
    dolphin::watch(&s, &segs, &Look::from_settings(&s, mute)).map_err(err)?;
    Ok(())
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct Job {
    id: String,
    label: String,
    progress: f32,
    done: bool,
}

fn short_hash(s: &str) -> String {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    s.hash(&mut h);
    format!("{:06x}", h.finish() & 0xff_ffff)
}

fn safe_name(s: &str) -> String {
    let cleaned: String = s.chars().map(|c| if c.is_alphanumeric() || " -_&.()".contains(c) { c } else { '_' }).collect();
    cleaned.trim().chars().take(80).collect()
}

/// Renders one clip to MP4 (cached by its trim/music/look), returning the path.
/// `abort` stops the render early (used to get out of the way when a game starts).
fn render_clip(app: &AppHandle, id: &str, job: &str, part: (usize, usize), abort: &dyn Fn() -> bool) -> anyhow::Result<PathBuf> {
    render_clip_with(app, id, job, part, abort, false)
}

/// `rerender` ignores earlier renders and renders again with the current settings.
fn render_clip_with(app: &AppHandle, id: &str, job: &str, part: (usize, usize), abort: &dyn Fn() -> bool, rerender: bool) -> anyhow::Result<PathBuf> {
    let state = app.state::<AppState>();
    let _guard = state.render_lock.lock();
    let s = state.settings.read().clone();
    let clip = state.library.lock().get(id).cloned().ok_or_else(|| anyhow::anyhow!("Clip not found"))?;
    let key = render_key_for(&clip, &s);
    if !rerender && render_ready(&clip, &s) {
        return Ok(clip.video.clone().unwrap().into());
    }
    let look = Look::from_settings(&s, clip.mute_music);
    let ffmpeg = media::find_ffmpeg(&s.ffmpeg_path, &state.app_data)
        .ok_or_else(|| anyhow::anyhow!("ffmpeg is needed to export. Get it in Settings."))?;
    let lib_dir = state.library.lock().dir.clone();
    let out = lib_dir.join("exports").join("clips").join(format!("{} {} {}.mp4", safe_name(&clip.title), &clip.id[..8], short_hash(&key)));
    if !rerender && covered(&clip, &s) {
        // The trim is inside the full render: cut it out, no Dolphin needed.
        let m = usable_master(&clip, &s).unwrap().clone();
        let mut lib = state.library.lock();
        let Some(c) = lib.get_mut(id) else { anyhow::bail!("Clip not found") };
        adopt_master(c, &s);
        if render_ready(c, &s) {
            let v = c.video.clone().unwrap();
            lib.save()?;
            return Ok(v.into());
        }
        drop(lib);
        let _ = app.emit("job", Job { id: job.into(), label: format!("Trimming {}", clip.title), progress: (part.0 as f32 + 0.5) / part.1 as f32, done: false });
        media::cut(&ffmpeg, Path::new(&m.path), (clip.start_frame - m.start_frame) as u64, (clip.end_frame - clip.start_frame) as u64, media::Encode::for_quality(&s.quality), &out)?;
        let mut lib = state.library.lock();
        if let Some(c) = lib.get_mut(id) {
            if let Some(old) = c.video.replace(out.display().to_string()) {
                if Path::new(&old) != out && old != m.path {
                    let _ = std::fs::remove_file(old);
                }
            }
            c.video_key = Some(key);
        }
        lib.save()?;
        drop(lib);
        make_thumb(&state, &ffmpeg, id);
        return Ok(out);
    }
    let label = if part.1 > 1 { format!("Rendering clip {} of {}", part.0 + 1, part.1) } else { format!("Rendering {}", clip.title) };
    let emit = |p: f32| {
        let overall = (part.0 as f32 + p * 0.85) / part.1 as f32;
        let _ = app.emit("job", Job { id: job.into(), label: label.clone(), progress: overall, done: false });
    };
    emit(0.0);
    let seg = Segment { replay: clip.replay.clone(), start_frame: clip.start_frame, end_frame: clip.end_frame };
    // A new file name per version, so the player never shows a half-written or cached old file.
    let seconds = (clip.end_frame - clip.start_frame) as f64 / 60.0;
    let size = dolphin::output_size(&s.resolution, s.widescreen);
    let modes = [hidden::HideMode::parse(&s.render_window)];
    let mut last_err = None;
    for mode in modes {
        let in_game = state.in_game.clone();
        let busy = move || in_game.load(Ordering::SeqCst);
        let dump = match dolphin::dump(&s, &seg, &look, mode, &emit, abort, &busy) {
            Ok(d) => d,
            Err(e) => {
                if e.downcast_ref::<dolphin::Aborted>().is_some() {
                    return Err(e);
                }
                render_log(&lib_dir, &format!("{} ({id})\nDolphin step failed ({mode:?}): {e:#}", clip.title));
                last_err = Some(e);
                continue;
            }
        };
        let _ = app.emit("job", Job { id: job.into(), label: "Encoding".into(), progress: (part.0 as f32 + 0.9) / part.1 as f32, done: false });
        let r = media::finish_clip(&ffmpeg, &dump.videos, &dump.audio, seconds, size, media::Encode::for_quality(&s.quality), &out);
        let files: Vec<String> = dump.videos.iter().map(|v| format!("{} ({} bytes)", v.display(), std::fs::metadata(v).map(|m| m.len()).unwrap_or(0))).collect();
        let _ = std::fs::remove_dir_all(&dump.dir);
        match r {
            Ok(diag) => {
                render_log(&lib_dir, &format!("{} ({id}) OK\n{}{}", clip.title, diag, dump.log));
                last_err = None;
                break;
            }
            Err(e) => {
                render_log(&lib_dir, &format!("{} ({id}) FAILED\nvideo dumps: {files:?}\n{e:#}\n{}", clip.title, dump.log));
                last_err = Some(e);
            }
        }
    }
    if let Some(e) = last_err {
        return Err(anyhow::anyhow!("{e:#}\n\nDetails were written to render.log in your library folder."));
    }
    let mut lib = state.library.lock();
    if let Some(c) = lib.get_mut(id) {
        let path = out.display().to_string();
        // This render becomes the clip's full render; older files go.
        if let Some(old) = c.video.replace(path.clone()) {
            if old != path {
                let _ = std::fs::remove_file(old);
            }
        }
        if let Some(old) = c.master.take() {
            if old.path != path {
                let _ = std::fs::remove_file(old.path);
            }
        }
        c.master = Some(library::Master {
            path,
            start_frame: clip.start_frame,
            end_frame: clip.end_frame,
            mute_music: clip.mute_music,
            look: look_key(&s),
            current: false,
            outdated: false,
        });
        c.video_key = Some(key);
    }
    lib.save()?;
    drop(lib);
    make_thumb(&state, &ffmpeg, id);
    Ok(out)
}

/// Renders new and edited clips in the background, one at a time. By default it
/// waits while a game is being played so it never competes with netplay.
/// Older clips get their highlight (for tags and thumbnails), and the plain
/// "X vs Y on Stage" titles get the descriptive ones. Custom titles are kept.
fn backfill_highlights(app: AppHandle) {
    std::thread::spawn(move || {
        let state = app.state::<AppState>();
        let code = state.settings.read().my_connect_code.clone();
        let todo: Vec<(String, String, i32, i32)> = state
            .library
            .lock()
            .data
            .clips
            .iter()
            .filter(|c| c.highlight.is_none())
            .map(|c| (c.id.clone(), c.replay.clone(), c.start_frame, c.end_frame))
            .collect();
        let mut changed = false;
        for (id, replay, start, end) in todo {
            let Ok(r) = SlpReader::read_all(&replay) else { continue };
            let ports = combo::listening_ports(&r, &code);
            let who: Vec<usize> = (0..4).filter(|&p| ports[p]).collect();
            let Some(h) = combo::best_in_range(&r, start, end, &who, combo::PunishKind::Combo) else { continue };
            let mut lib = state.library.lock();
            if let Some(c) = lib.get_mut(&id) {
                if c.title == library::clip_title(&c.game, None) {
                    c.title = library::clip_title(&c.game, Some(&h));
                }
                c.highlight = Some(h);
                // Retake the still at the best moment.
                if let Some(t) = c.thumb.take() {
                    let _ = std::fs::remove_file(t);
                }
                changed = true;
            }
        }
        if changed {
            let _ = state.library.lock().save();
            let _ = app.emit("watch", WatchEvent::LibraryChanged);
        }
    });
}

fn start_render_worker(app: AppHandle) {
    std::thread::Builder::new()
        .name("render-worker".into())
        .spawn(move || loop {
            std::thread::sleep(std::time::Duration::from_secs(2));
            let state = app.state::<AppState>();
            let s = state.settings.read().clone();
            if !s.auto_render {
                continue;
            }
            let in_game = state.in_game.clone();
            let pause_in_game = !s.render_during_games;
            if pause_in_game && in_game.load(Ordering::SeqCst) {
                continue;
            }
            if !Path::new(&s.dolphin_path).is_file() || !Path::new(&s.iso_path).is_file() || media::find_ffmpeg(&s.ffmpeg_path, &state.app_data).is_none() {
                continue;
            }
            let next = {
                let lib = state.library.lock();
                let edited = state.edited.lock();
                let failed = state.failed.lock();
                let editing = state.editing.lock().clone();
                lib.data
                    .clips
                    .iter()
                    .find(|c| {
                        // Only brand-new clips render on their own; edits wait for Export.
                        c.master.is_none()
                            && c.video.is_none()
                            && !render_ready(c, &s)
                            && editing.as_deref() != Some(c.id.as_str())
                            && failed.get(&c.id) != Some(&render_key_for(c, &s))
                            && edited.get(&c.id).map_or(true, |t| t.elapsed().as_secs() >= 4)
                    })
                    .map(|c| (c.id.clone(), render_key_for(c, &s), c.title.clone()))
            };
            let Some((id, key, title)) = next else {
                // Nothing to render: fill in missing card stills, one at a time.
                let missing = state.library.lock().data.clips.iter().find(|c| c.thumb.as_ref().map_or(true, |t| !Path::new(t).exists()) && (c.video.is_some() || c.master.is_some()) && !state.failed.lock().contains_key(&format!("thumb:{}", c.id))).map(|c| c.id.clone());
                if let (Some(id), Some(ff)) = (missing, media::find_ffmpeg(&s.ffmpeg_path, &state.app_data)) {
                    make_thumb(&state, &ff, &id);
                    let has = state.library.lock().get(&id).and_then(|c| c.thumb.clone()).is_some_and(|t| Path::new(&t).exists());
                    if has {
                        let _ = app.emit("watch", WatchEvent::LibraryChanged);
                    } else {
                        state.failed.lock().insert(format!("thumb:{id}"), String::new());
                    }
                }
                continue;
            };
            let abort = move || pause_in_game && in_game.load(Ordering::SeqCst);
            let r = render_clip(&app, &id, &id, (0, 1), &abort);
            let _ = app.emit("job", Job { id: "done".into(), label: String::new(), progress: 1.0, done: true });
            match r {
                Ok(_) => {
                    let _ = app.emit("watch", WatchEvent::LibraryChanged);
                }
                Err(e) if e.downcast_ref::<dolphin::Aborted>().is_some() => {}
                Err(e) => {
                    state.failed.lock().insert(id.clone(), key);
                    let _ = app.emit("render-failed", serde_json::json!({ "id": id, "title": title, "error": format!("{e:#}") }));
                }
            }
        })
        .expect("spawn render worker");
}

#[tauri::command]
async fn export_clip(app: AppHandle, id: String, rerender: Option<bool>) -> Res<String> {
    let h = app.clone();
    let job = id.clone();
    let res = tauri::async_runtime::spawn_blocking(move || {
        h.state::<AppState>().failed.lock().remove(&id);
        render_clip_with(&h, &id, &job, (0, 1), &|| false, rerender.unwrap_or(false))
    })
    .await
    .map_err(err)?;
    let _ = app.emit("job", Job { id: "done".into(), label: String::new(), progress: 1.0, done: true });
    let _ = app.emit("watch", WatchEvent::LibraryChanged);
    res.map(|p| p.display().to_string()).map_err(err)
}

/// Exports the clip, then re-encodes it for a site (see media::preset).
#[tauri::command]
async fn export_preset(app: AppHandle, id: String, preset: String) -> Res<String> {
    let h = app.clone();
    let res = tauri::async_runtime::spawn_blocking(move || -> anyhow::Result<PathBuf> {
        let src = render_clip_with(&h, &id, &id, (0, 1), &|| false, false)?;
        let state = h.state::<AppState>();
        let s = state.settings.read().clone();
        let ffmpeg = media::find_ffmpeg(&s.ffmpeg_path, &state.app_data).ok_or_else(|| anyhow::anyhow!("ffmpeg is needed. Get it in Settings."))?;
        let label = match preset.as_str() {
            "x" => "X",
            "discord" => "Discord",
            "shorts" => "Shorts",
            _ => "export",
        };
        let _ = h.emit("job", Job { id: id.clone(), label: format!("Making the {label} version"), progress: 0.5, done: false });
        let stem = src.file_stem().unwrap_or_default().to_string_lossy().into_owned();
        let out = src.with_file_name(format!("{stem} ({label}).mp4"));
        media::preset(&ffmpeg, &src, &preset, &out)?;
        applog::info(&format!("exported {} for {label}", out.display()));
        Ok(out)
    })
    .await
    .map_err(err)?;
    let _ = app.emit("job", Job { id: "done".into(), label: String::new(), progress: 1.0, done: true });
    let _ = app.emit("watch", WatchEvent::LibraryChanged);
    res.map(|p| p.display().to_string()).map_err(err)
}

#[tauri::command]
async fn make_combo_video(app: AppHandle, ids: Vec<String>, title: String) -> Res<String> {
    let h = app.clone();
    let res = tauri::async_runtime::spawn_blocking(move || -> anyhow::Result<PathBuf> {
        let n = ids.len();
        let mut parts = Vec::new();
        for (i, id) in ids.iter().enumerate() {
            parts.push(render_clip(&h, id, "montage", (i, n), &|| false)?);
        }
        let state = h.state::<AppState>();
        let s = state.settings.read().clone();
        let ffmpeg = media::find_ffmpeg(&s.ffmpeg_path, &state.app_data).ok_or_else(|| anyhow::anyhow!("ffmpeg is needed"))?;
        let _ = h.emit("job", Job { id: "montage".into(), label: "Joining clips".into(), progress: 0.95, done: false });
        let dir = state.library.lock().exports_dir().join("combo videos");
        std::fs::create_dir_all(&dir)?;
        let name = if title.trim().is_empty() { format!("Combo video {}", chrono::Local::now().format("%Y-%m-%d %H%M")) } else { safe_name(&title) };
        let out = dir.join(format!("{name}.mp4"));
        media::concat(&ffmpeg, &parts, &out)?;
        Ok(out)
    })
    .await
    .map_err(err)?;
    let _ = app.emit("job", Job { id: "done".into(), label: String::new(), progress: 1.0, done: true });
    let _ = app.emit("watch", WatchEvent::LibraryChanged);
    res.map(|p| p.display().to_string()).map_err(err)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct VideoFile {
    path: String,
    name: String,
    size: u64,
    modified: chrono::DateTime<chrono::Local>,
}

#[tauri::command]
fn list_combo_videos(state: State<AppState>) -> Vec<VideoFile> {
    let dir = state.library.lock().exports_dir().join("combo videos");
    let mut out: Vec<VideoFile> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().extension().map_or(false, |x| x == "mp4"))
        .filter_map(|e| {
            let m = e.metadata().ok()?;
            Some(VideoFile {
                path: e.path().display().to_string(),
                name: e.path().file_stem()?.to_string_lossy().into_owned(),
                size: m.len(),
                modified: m.modified().ok()?.into(),
            })
        })
        .collect();
    out.sort_by(|a, b| b.modified.cmp(&a.modified));
    out
}

#[tauri::command]
fn delete_video(state: State<AppState>, path: String) -> Res<()> {
    let base = state.library.lock().exports_dir();
    let p = PathBuf::from(&path);
    if !p.starts_with(&base) {
        return Err("Only exported videos can be deleted here.".into());
    }
    std::fs::remove_file(p).map_err(err)
}

// ---------- sharing ----------

/// Your Slippi display name from the newest clip with one of your codes, else the code itself.
fn my_slippi_name(state: &AppState, code: &str) -> String {
    let codes = settings::codes(code);
    let lib = state.library.lock();
    for c in &lib.data.clips {
        if let Some(p) = c.game.players.iter().find(|p| codes.contains(&p.code.to_uppercase())) {
            if !p.name.is_empty() && !p.name.starts_with("Port ") {
                return p.name.clone();
            }
        }
    }
    codes.first().cloned().unwrap_or_default()
}

#[tauri::command]
fn my_name(state: State<AppState>) -> String {
    let code = state.settings.read().my_connect_code.clone();
    my_slippi_name(&state, &code)
}

#[tauri::command]
async fn share_discord(app: AppHandle, path: String, message: String, webhook: usize) -> Res<()> {
    let state = app.state::<AppState>();
    let s = state.settings.read().clone();
    // The index counts only webhooks with a URL, as the share dialog lists them.
    let Some(hook) = s.discord_webhooks.iter().filter(|w| !w.url.trim().is_empty()).nth(webhook).cloned() else {
        return Err("Add a Discord webhook in Settings first.".into());
    };
    // "(From: name)" so the channel knows whose clip it is.
    let from = if !s.share_name.trim().is_empty() { s.share_name.trim().to_string() } else { my_slippi_name(&state, &s.my_connect_code) };
    let message = match (message.trim(), from.is_empty()) {
        (m, true) => m.to_string(),
        ("", false) => format!("(From: {from})"),
        (m, false) => format!("{m}\n(From: {from})"),
    };
    let data = state.app_data.clone();
    let h = app.clone();
    tauri::async_runtime::spawn_blocking(move || -> anyhow::Result<()> {
        let mut file = PathBuf::from(&path);
        let size = std::fs::metadata(&file)?.len();
        let mut tmp = None;
        if size > share::DISCORD_LIMIT {
            let ffmpeg = media::find_ffmpeg(&s.ffmpeg_path, &data).ok_or_else(|| anyhow::anyhow!("ffmpeg is needed"))?;
            let _ = h.emit("job", Job { id: "discord".into(), label: "Compressing for Discord".into(), progress: 0.3, done: false });
            let small = std::env::temp_dir().join(format!("{}.mp4", file.file_stem().unwrap_or_default().to_string_lossy()));
            media::shrink(&ffmpeg, &file, share::DISCORD_LIMIT - 300_000, &small)?;
            file = small.clone();
            tmp = Some(small);
        }
        let _ = h.emit("job", Job { id: "discord".into(), label: "Uploading to Discord".into(), progress: 0.7, done: false });
        let r = share::discord_webhook(hook.url.trim(), &file, &message);
        if let Some(t) = tmp {
            let _ = std::fs::remove_file(t);
        }
        r
    })
    .await
    .map_err(err)?
    .map_err(err)?;
    let _ = app.emit("job", Job { id: "done".into(), label: String::new(), progress: 1.0, done: true });
    Ok(())
}

#[tauri::command]
fn copy_video(path: String) -> Res<()> {
    share::copy_file_to_clipboard(Path::new(&path)).map_err(err)
}

// ---------- app ----------

/// Opens the window, creating it if it was closed to the tray.
fn show_main(app: &AppHandle) {
    let w = match app.get_webview_window("main") {
        Some(w) => w,
        None => {
            let Some(cfg) = app.config().app.windows.iter().find(|w| w.label == "main").cloned() else { return };
            match tauri::WebviewWindowBuilder::from_config(app, &cfg).and_then(|b| b.build()) {
                Ok(w) => w,
                Err(_) => return,
            }
        }
    };
    let _ = w.show();
    let _ = w.unminimize();
    let _ = w.set_focus();
}

/// Closing to the tray destroys the window and its web view, so the app uses
/// almost no memory while you play. Clips are still captured by the core.
#[tauri::command]
fn close_to_tray(app: AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.destroy();
    }
}

/// `melee-clipper.exe --render-test <replay.slp> <startFrame> <endFrame> <out.mp4> <log.txt> [desktop|hideWindows|visible]`
/// renders one segment with the saved settings and writes a report, without the UI.
/// Used to check rendering on a real Windows + Slippi setup.
pub fn render_test(args: &[String]) -> i32 {
    let report = |text: &str| {
        if let Some(p) = args.get(6) {
            let _ = std::fs::write(p, text);
        }
        println!("{text}");
    };
    let (Some(replay), Some(start), Some(end), Some(out)) = (args.get(2), args.get(3), args.get(4), args.get(5)) else {
        report("usage: --render-test <replay.slp> <startFrame> <endFrame> <out.mp4> <log.txt>");
        return 2;
    };
    let app_data = dirs::config_dir().unwrap_or_default().join("gg.meleeclipper.app");
    let s = settings::load(&app_data);
    let Some(ffmpeg) = media::find_ffmpeg(&s.ffmpeg_path, &app_data) else {
        report("ffmpeg not found");
        return 1;
    };
    let seg = Segment { replay: replay.clone(), start_frame: start.parse().unwrap_or(0), end_frame: end.parse().unwrap_or(600) };
    let look = Look::from_settings(&s, true);
    let mode = hidden::HideMode::parse(args.get(7).map(String::as_str).unwrap_or(&s.render_window));
    let t0 = std::time::Instant::now();
    let mut text = format!("dolphin: {}\niso: {}\nbackend: {}\nmode: {mode:?}\n", s.dolphin_path, s.iso_path, s.video_backend);
    match dolphin::dump(&s, &seg, &look, mode, &|_| {}, &|| false, &|| false) {
        Ok(d) => {
            text.push_str(&format!("dump took {:.1}s, files {:?}\n{}\n", t0.elapsed().as_secs_f32(), d.videos, d.log));
            let secs = (seg.end_frame - seg.start_frame) as f64 / 60.0;
            match media::finish_clip(&ffmpeg, &d.videos, &d.audio, secs, dolphin::output_size(&s.resolution, s.widescreen), media::Encode::for_quality(&s.quality), Path::new(out)) {
                Ok(diag) => text.push_str(&format!("OK\n{diag}")),
                Err(e) => text.push_str(&format!("ENCODE FAILED: {e:#}")),
            }
            let _ = std::fs::remove_dir_all(&d.dir);
        }
        Err(e) => text.push_str(&format!("DUMP FAILED: {e:#}")),
    }
    report(&text);
    0
}

/// Character animations for the fast preview. Downloaded once per character
/// (about 4 MB each) from the open-source viewer they come from, then cached.
const VIEWER_ZIPS: &str = "https://raw.githubusercontent.com/gcpreston/slippi-viewer/38d054fccd1d8fd417e9f203bf38f10545f8c912/public/zips/";

fn viewer_asset(app_data: &Path, path: &str) -> anyhow::Result<Vec<u8>> {
    let name = path.trim_start_matches('/').strip_prefix("zips/").unwrap_or("");
    anyhow::ensure!(
        name.ends_with(".zip") && name.len() < 40 && name[..name.len() - 4].chars().all(|c| c.is_ascii_alphabetic()),
        "Not found"
    );
    let dir = app_data.join("preview-assets");
    let file = dir.join(name);
    if let Ok(b) = std::fs::read(&file) {
        return Ok(b);
    }
    static DOWNLOAD: Mutex<()> = Mutex::new(());
    let _one_at_a_time = DOWNLOAD.lock();
    if let Ok(b) = std::fs::read(&file) {
        return Ok(b);
    }
    let mut bytes = Vec::new();
    use std::io::Read;
    media::http()?.get(&format!("{VIEWER_ZIPS}{name}")).call()?.into_reader().take(64 << 20).read_to_end(&mut bytes)?;
    anyhow::ensure!(bytes.starts_with(b"PK"), "Preview assets download failed");
    std::fs::create_dir_all(&dir)?;
    let tmp = dir.join(format!("{name}.part"));
    std::fs::write(&tmp, &bytes)?;
    std::fs::rename(&tmp, &file)?;
    Ok(bytes)
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        // Keep running in the tray when the window is closed.
        .on_window_event(|w, e| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = e {
                api.prevent_close();
                let _ = w.app_handle().get_webview_window(w.label()).map(|w| w.destroy());
            }
        })
        .plugin(tauri_plugin_single_instance::init(|app, _, _| show_main(app)))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_drag::init())
        .register_asynchronous_uri_scheme_protocol("mcasset", |ctx, request, responder| {
            let app_data = ctx.app_handle().path().app_data_dir().unwrap_or_default();
            let path = request.uri().path().to_string();
            std::thread::spawn(move || {
                let resp = match viewer_asset(&app_data, &path) {
                    Ok(bytes) => tauri::http::Response::builder()
                        .header("Content-Type", "application/zip")
                        .header("Access-Control-Allow-Origin", "*")
                        .body(bytes),
                    Err(e) => tauri::http::Response::builder()
                        .status(404)
                        .header("Access-Control-Allow-Origin", "*")
                        .body(e.to_string().into_bytes()),
                };
                responder.respond(resp.unwrap());
            });
        })
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_autostart::init(tauri_plugin_autostart::MacosLauncher::LaunchAgent, Some(vec!["--minimized"])))
        .setup(|app| {
            let app_data = app.path().app_data_dir()?;
            applog::init(&app_data);
            let s = settings::load(&app_data);
            let _ = settings::save(&app_data, &s);
            let mut library = Library::open(&s.library_dir);
            library.mute_default = s.remove_music_default;
            migrate_masters(&mut library, &s);
            let minimized = s.start_minimized || std::env::args().any(|a| a == "--minimized");
            app.manage(AppState {
                app_data,
                settings: Arc::new(RwLock::new(s)),
                library: Arc::new(Mutex::new(library)),
                watcher: Mutex::new(None),
                render_lock: Mutex::new(()),
                in_game: Arc::new(std::sync::atomic::AtomicBool::new(false)),
                edited: Mutex::new(Default::default()),
                failed: Mutex::new(Default::default()),
                editing: Mutex::new(None),
            });
            start_render_worker(app.handle().clone());
            backfill_highlights(app.handle().clone());
            start_watcher(app.handle(), &app.state::<AppState>());

            let open = MenuItem::with_id(app, "open", "Open Melee Clipper", true, None::<&str>)?;
            let quit = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&open, &quit])?;
            TrayIconBuilder::with_id("tray")
                .icon(app.default_window_icon().unwrap().clone())
                .tooltip("Melee Clipper: listening for your clip combo")
                .menu(&menu)
                .show_menu_on_left_click(false)
                .on_menu_event(|app, e| match e.id.as_ref() {
                    "open" => show_main(app),
                    "quit" => app.exit(0),
                    _ => {}
                })
                .on_tray_icon_event(|tray, e| {
                    if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = e {
                        show_main(tray.app_handle());
                    }
                })
                .build(app)?;
            if !minimized {
                show_main(app.handle());
            }
            // CI check: start fully (window, webview, watcher), then quit cleanly.
            if std::env::args().any(|a| a == "--smoke-test") {
                let h = app.handle().clone();
                std::thread::spawn(move || {
                    std::thread::sleep(std::time::Duration::from_secs(10));
                    applog::info("smoke test finished");
                    h.exit(0);
                });
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_settings,
            save_settings,
            health,
            download_ffmpeg,
            get_library,
            update_clip,
            delete_clip,
            duplicate_clip,
            clip_game,
            import_replay,
            clip_timeline,
            game_timeline,
            clip_range,
            replay_bytes,
            set_editing,
            set_all_music,
            drag_icon,
            close_to_tray,
            watch_clips,
            export_clip,
            make_combo_video,
            list_combo_videos,
            delete_video,
            share_discord,
            copy_video,
            detect_paths,
            keep_suggestion,
            my_name,
            export_preset,
            dismiss_suggestion,
            check_update,
            install_update,
            pending_crash,
            dismiss_crash,
            log_file,
            app_version,
            repo,
        ])
        .build(tauri::generate_context!())
        .expect("error while running Melee Clipper")
        .run(|_app, event| {
            // With the window closed the app keeps listening in the tray; only Quit exits.
            if let tauri::RunEvent::ExitRequested { api, code, .. } = event {
                if code.is_none() {
                    api.prevent_exit();
                }
            }
        });
}
