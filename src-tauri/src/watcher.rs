//! Follows the Slippi replay folder, reads games as they are written and turns
//! button-combo presses into clips.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};

use chrono::Local;
use notify::{RecursiveMode, Watcher as _};
use parking_lot::{Mutex, RwLock};
use serde::Serialize;

use crate::combo::{auto_ranges, last_punish_range, listening_ports, suggestions, ComboDetector, PunishKind, Trigger};
use crate::library::{ClipSource, GameSummary, Library};
use crate::settings::Settings;
use crate::slp::SlpReader;

/// Something the UI should hear about.
#[derive(Debug, Clone, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum WatchEvent {
    #[serde(rename_all = "camelCase")]
    Status { watching: bool, dir: String, error: Option<String>, live: Option<LiveInfo> },
    #[serde(rename_all = "camelCase")]
    Marked { frame: i32, end_of_game: bool },
    #[serde(rename_all = "camelCase")]
    ClipsSaved { count: usize, title: String },
    LibraryChanged,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LiveInfo {
    pub stage: String,
    pub players: Vec<String>,
    pub frame: i32,
    pub marks: usize,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Action {
    /// The last N seconds.
    Timed,
    /// The combo you just landed.
    Combo,
    /// The conversion (whole punish) you just landed.
    Conversion,
}

impl Action {
    fn kind(self) -> Option<PunishKind> {
        match self {
            Action::Timed => None,
            Action::Combo => Some(PunishKind::Combo),
            Action::Conversion => Some(PunishKind::Conversion),
        }
    }
}

struct Live {
    reader: SlpReader,
    detectors: Option<Vec<(Action, ComboDetector)>>,
    triggers: Vec<(Action, Trigger)>,
    last_growth: Instant,
}

struct Finished {
    path: PathBuf,
    game: GameSummary,
    at: Instant,
    clipped_end: bool,
    /// The user's last combo / conversion before the game ended (for those buttons).
    end_combo: Option<(i32, i32)>,
    end_conversion: Option<(i32, i32)>,
    /// The user's ports in that game.
    ports: Vec<usize>,
}

fn filter_for(s: &Settings, k: PunishKind) -> &crate::combo::ComboFilter {
    match k {
        PunishKind::Combo => &s.combo_filter,
        PunishKind::Conversion => &s.conversion_filter,
    }
}

/// "Combo" clip mode only looks this far back (30 s) for the combo.
const COMBO_WINDOW: i32 = 30 * 60;

pub struct ReplayWatcher {
    stop: Arc<AtomicBool>,
}

impl Drop for ReplayWatcher {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
    }
}

/// How long after a game ends the next game's countdown may still clip it.
const GRACE: Duration = Duration::from_secs(180);
/// A file not touched for this long is treated as finished even without a game-end event.
const STALE: Duration = Duration::from_secs(90);

impl ReplayWatcher {
    pub fn start(
        settings: Arc<RwLock<Settings>>,
        library: Arc<Mutex<Library>>,
        emit: impl Fn(WatchEvent) + Send + 'static,
    ) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let stop2 = stop.clone();
        std::thread::Builder::new()
            .name("replay-watcher".into())
            .spawn(move || run(settings, library, emit, stop2))
            .expect("spawn watcher");
        Self { stop }
    }
}

fn is_slp(p: &Path) -> bool {
    p.extension().map_or(false, |e| e.eq_ignore_ascii_case("slp"))
}

fn recently_modified(p: &Path, within: Duration) -> bool {
    std::fs::metadata(p)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| SystemTime::now().duration_since(t).ok())
        .map_or(false, |age| age < within)
}

fn run(
    settings: Arc<RwLock<Settings>>,
    library: Arc<Mutex<Library>>,
    emit: impl Fn(WatchEvent),
    stop: Arc<AtomicBool>,
) {
    let dir = PathBuf::from(settings.read().replay_dir.clone());
    let (tx, rx) = mpsc::channel::<PathBuf>();
    let watcher = notify::recommended_watcher(move |res: notify::Result<notify::Event>| {
        if let Ok(ev) = res {
            // Our own reads show up as access events on some platforms; only writes matter.
            if !matches!(ev.kind, notify::EventKind::Create(_) | notify::EventKind::Modify(_)) {
                return;
            }
            for p in ev.paths {
                if is_slp(&p) {
                    let _ = tx.send(p);
                }
            }
        }
    });
    let mut watcher = match watcher {
        Ok(w) => w,
        Err(e) => {
            crate::applog::error(&format!("can't watch {}: {e}", dir.display()));
            emit(WatchEvent::Status { watching: false, dir: dir.display().to_string(), error: Some(e.to_string()), live: None });
            return;
        }
    };
    if let Err(e) = watcher.watch(&dir, RecursiveMode::Recursive) {
        emit(WatchEvent::Status {
            watching: false,
            dir: dir.display().to_string(),
            error: Some(format!("Can't watch this folder: {e}")),
            live: None,
        });
        return;
    }
    emit(WatchEvent::Status { watching: true, dir: dir.display().to_string(), error: None, live: None });

    let mut live: HashMap<PathBuf, Live> = HashMap::new();
    // Games already handled, so late writes (metadata) don't process them twice.
    let mut finished: std::collections::HashSet<PathBuf> = std::collections::HashSet::new();
    let mut last_finished: Option<Finished> = None;
    let mut last_status = Instant::now();

    while !stop.load(Ordering::SeqCst) {
        // Collect file events (new replays, growth).
        match rx.recv_timeout(Duration::from_millis(250)) {
            Ok(p) => {
                let mut paths = vec![p];
                paths.extend(rx.try_iter());
                for p in paths {
                    if !live.contains_key(&p) && !finished.contains(&p) && p.exists() && recently_modified(&p, Duration::from_secs(10)) {
                        live.insert(p.clone(), Live { reader: SlpReader::new(&p), detectors: None, triggers: vec![], last_growth: Instant::now() });
                    }
                }
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }

        let s = settings.read().clone();
        let mut done = Vec::new();
        for (path, g) in live.iter_mut() {
            match g.reader.poll() {
                Ok(true) => g.last_growth = Instant::now(),
                Ok(false) => {}
                Err(_) => {
                    // Not a replay we can read (yet); drop it once it goes stale.
                    if g.last_growth.elapsed() > STALE {
                        done.push((path.clone(), false));
                    }
                    continue;
                }
            }
            if g.detectors.is_none() && g.reader.start.is_some() {
                let ports = listening_ports(&g.reader, &s.my_connect_code);
                let mut ds = Vec::new();
                if s.timed_enabled {
                    ds.push((Action::Timed, ComboDetector::new(s.combo_buttons, s.hold_frames, ports)));
                }
                if s.combo_clip_enabled && !s.combo_clip_auto {
                    ds.push((Action::Combo, ComboDetector::new(s.combo_clip_buttons, s.combo_clip_hold, ports)));
                }
                if s.conversion_clip_enabled && !s.conversion_clip_auto {
                    ds.push((Action::Conversion, ComboDetector::new(s.conversion_clip_buttons, s.conversion_clip_hold, ports)));
                }
                g.detectors = Some(ds);
            }
            let found: Vec<(Action, Trigger)> = g
                .detectors
                .as_mut()
                .map(|ds| ds.iter_mut().flat_map(|(a, d)| d.scan(&g.reader).into_iter().map(move |t| (*a, t)).collect::<Vec<_>>()).collect())
                .unwrap_or_default();
            {
                for (action, t) in found {
                    // Pressed during the countdown: clip the end of the previous game.
                    let prev = last_finished.as_mut().filter(|f| f.at.elapsed() < GRACE && !f.clipped_end);
                    if t.fire_frame < 0 && s.end_of_game_grace {
                        if let Some(prev) = prev {
                            prev.clipped_end = true;
                            let mut lib = library.lock();
                            let range = match action {
                                Action::Combo => prev.end_combo,
                                Action::Conversion => prev.end_conversion,
                                Action::Timed => None,
                            };
                            let r = match range {
                                Some((a, b)) => lib.add_clip_range(&prev.path, &prev.game, prev.game.last_frame, a, b, ClipSource::GameEnd, &prev.ports, action.kind().unwrap_or(PunishKind::Combo)),
                                _ => lib.add_clip(&prev.path, &prev.game, prev.game.last_frame, s.seconds_before, 0.0, ClipSource::GameEnd, &prev.ports),
                            };
                            drop(lib);
                            emit(WatchEvent::Marked { frame: prev.game.last_frame, end_of_game: true });
                            if let Ok(c) = r {
                                emit(WatchEvent::ClipsSaved { count: 1, title: c.title });
                            }
                            emit(WatchEvent::LibraryChanged);
                            continue;
                        }
                    }
                    g.triggers.push((action, t));
                    emit(WatchEvent::Marked { frame: t.press_frame, end_of_game: false });
                }
            }
            if g.reader.is_done() || g.last_growth.elapsed() > STALE {
                done.push((path.clone(), true));
            }
        }

        for (path, ok) in done {
            let Some(g) = live.remove(&path) else { continue };
            finished.insert(path.clone());
            if !ok {
                continue;
            }
            let Some(game) = GameSummary::from_reader(&g.reader, Local::now()) else { continue };
            // Ignore stray files that never really started (e.g. quit on the countdown).
            if g.reader.last_frame() < 0 && g.triggers.is_empty() {
                continue;
            }
            let mut lib = library.lock();
            lib.push_recent(game.clone());
            let mut saved = Vec::new();
            for (action, t) in &g.triggers {
                let combo = action.kind().and_then(|k| last_punish_range(&g.reader, t.port as usize, t.press_frame, COMBO_WINDOW, filter_for(&s, k), k));
                let r = match combo {
                    Some((a, b)) => lib.add_clip_range(&path, &game, t.press_frame, a, b, ClipSource::Combo, &[t.port as usize], action.kind().unwrap_or(PunishKind::Combo)),
                    None => lib.add_clip(&path, &game, t.press_frame, s.seconds_before, s.seconds_after, ClipSource::Combo, &[t.port as usize]),
                };
                if let Ok(c) = r {
                    saved.push(c);
                }
            }
            // Auto mode: every combo / conversion that passes the filters.
            let mine = listening_ports(&g.reader, &s.my_connect_code);
            let mine: Vec<usize> = (0..4).filter(|&p| mine[p]).collect();
            for (on, kind) in [(s.combo_clip_enabled && s.combo_clip_auto, PunishKind::Combo), (s.conversion_clip_enabled && s.conversion_clip_auto, PunishKind::Conversion)] {
                if !on {
                    continue;
                }
                for (a, b) in auto_ranges(&g.reader, &mine, filter_for(&s, kind), kind) {
                    let name = path.file_name();
                    let dup = lib.data.clips.iter().any(|c| Path::new(&c.replay).file_name() == name && c.start_frame < b && a < c.end_frame && (c.end_frame.min(b) - c.start_frame.max(a)) * 2 > (b - a));
                    if dup {
                        continue;
                    }
                    if let Ok(c) = lib.add_clip_range(&path, &game, a, a, b, ClipSource::Auto, &mine, kind) {
                        saved.push(c);
                    }
                }
            }
            let _ = lib.save();
            drop(lib);
            if let Some(c) = saved.first() {
                emit(WatchEvent::ClipsSaved { count: saved.len(), title: c.title.clone() });
            }
            emit(WatchEvent::LibraryChanged);
            let ports = listening_ports(&g.reader, &s.my_connect_code);
            let end_range = |k: PunishKind| {
                (0..4)
                    .filter(|&p| ports[p])
                    .filter_map(|p| last_punish_range(&g.reader, p, g.reader.last_frame(), COMBO_WINDOW, filter_for(&s, k), k))
                    .max_by_key(|r| r.1)
            };
            let end_combo = s.combo_clip_enabled.then(|| end_range(PunishKind::Combo)).flatten();
            let end_conversion = s.conversion_clip_enabled.then(|| end_range(PunishKind::Conversion)).flatten();
            let my_ports: Vec<usize> = (0..4).filter(|&p| ports[p]).collect();
            // Highlights nobody clipped, for the "Suggested" row in the library.
            if s.suggest_highlights && g.reader.last_frame() > 60 * 20 {
                let found = suggestions(&g.reader, &my_ports);
                if !found.is_empty() {
                    let mut lib = library.lock();
                    lib.add_suggestions(&path, &game, found);
                    let _ = lib.save();
                    drop(lib);
                    emit(WatchEvent::LibraryChanged);
                }
            }
            last_finished = Some(Finished { path, game, at: Instant::now(), clipped_end: false, end_combo, end_conversion, ports: my_ports });
        }

        if last_status.elapsed() > Duration::from_millis(1000) {
            last_status = Instant::now();
            let info = live.values().filter_map(|g| {
                let st = g.reader.start.as_ref()?;
                Some(LiveInfo {
                    stage: crate::slp::stage_name(st.stage_id).into(),
                    players: st.players.iter().map(|p| crate::slp::character_name(p.character_id).to_string()).collect(),
                    frame: g.reader.last_frame(),
                    marks: g.triggers.len(),
                })
            }).next();
            emit(WatchEvent::Status { watching: true, dir: dir.display().to_string(), error: None, live: info });
        }
    }
    drop(watcher);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::buttons::DPAD_DOWN;
    use crate::slp::tests_support::synth;

    fn setup() -> (PathBuf, Arc<RwLock<Settings>>, Arc<Mutex<Library>>, Arc<Mutex<Vec<WatchEvent>>>, ReplayWatcher) {
        let root = std::env::temp_dir().join(format!("watch-test-{}", uuid::Uuid::new_v4()));
        let replays = root.join("Slippi").join("2026-12");
        std::fs::create_dir_all(&replays).unwrap();
        let mut s = Settings::default();
        s.replay_dir = root.join("Slippi").display().to_string();
        s.library_dir = root.join("lib").display().to_string();
        s.combo_buttons = DPAD_DOWN;
        s.hold_frames = 20;
        let settings = Arc::new(RwLock::new(s));
        let library = Arc::new(Mutex::new(Library::open(root.join("lib"))));
        let events = Arc::new(Mutex::new(Vec::new()));
        let ev2 = events.clone();
        let w = ReplayWatcher::start(settings.clone(), library.clone(), move |e| ev2.lock().push(e));
        std::thread::sleep(Duration::from_millis(400));
        (replays, settings, library, events, w)
    }

    /// Writes a replay the way Dolphin does: a growing file, then the final one.
    fn play(path: &Path, frames: i32, press: impl Fn(i32) -> u16 + Copy) {
        let live = synth(frames, press, false);
        for frac in [4, 2] {
            std::fs::write(path, &live[..live.len() / frac]).unwrap();
            std::thread::sleep(Duration::from_millis(500));
        }
        std::fs::write(path, synth(frames, press, true)).unwrap();
        std::thread::sleep(Duration::from_millis(900));
    }

    #[test]
    fn saves_clip_for_combo_and_for_next_countdown() {
        let (dir, _s, lib, events, _w) = setup();
        // Game 1: combo held around frame 2000.
        play(&dir.join("Game_1.slp"), 3000, |f| if (2000..2040).contains(&f) { DPAD_DOWN } else { 0 });
        {
            let l = lib.lock();
            assert_eq!(l.data.clips.len(), 1, "events: {:?}", events.lock());
            let c = &l.data.clips[0];
            assert_eq!(c.mark_frame, 2000);
            assert_eq!(c.start_frame, 2000 - 20 * 60);
            assert_eq!(c.source, ClipSource::Combo);
            assert_eq!(l.data.recent_games.len(), 1);
            assert!(Path::new(&c.replay).starts_with(l.replays_dir()));
        }
        // Game 2: combo held during the countdown clips the end of game 1.
        play(&dir.join("Game_2.slp"), 400, |f| if (-100..-60).contains(&f) { DPAD_DOWN } else { 0 });
        let l = lib.lock();
        assert_eq!(l.data.clips.len(), 2);
        let c = &l.data.clips[0];
        assert_eq!(c.source, ClipSource::GameEnd);
        assert!(c.replay.ends_with("Game_1.slp"));
        assert_eq!(c.end_frame, c.game.last_frame);
    }
}
