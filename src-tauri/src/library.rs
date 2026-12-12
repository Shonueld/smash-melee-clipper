//! The clip library: a JSON index plus copies of the replays clips come from.

use std::path::{Path, PathBuf};

use chrono::{DateTime, Local};
use serde::{Deserialize, Serialize};

use crate::combo::{best_in_range, Highlight, PunishKind};
use crate::slp::{self, GameStart, SlpReader, FIRST_FRAME};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlayerSummary {
    pub port: u8,
    pub character: String,
    pub character_id: u8,
    pub costume: u8,
    pub name: String,
    pub code: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GameSummary {
    /// Path of the replay this summary describes.
    pub replay: String,
    pub stage: String,
    pub stage_id: u16,
    pub players: Vec<PlayerSummary>,
    pub last_frame: i32,
    pub played_at: DateTime<Local>,
    /// When it was added to the recent list (imports can be old games).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub added_at: Option<DateTime<Local>>,
}

/// The Games tab lists games from this long ago at most.
pub const RECENT_HOURS: i64 = 24;

impl GameSummary {
    /// Played (or imported) within the last RECENT_HOURS.
    pub fn is_recent(&self, now: DateTime<Local>) -> bool {
        now - self.added_at.unwrap_or(self.played_at).max(self.played_at) < chrono::Duration::hours(RECENT_HOURS)
    }

    pub fn from_reader(r: &SlpReader, played_at: DateTime<Local>) -> Option<Self> {
        let s: &GameStart = r.start.as_ref()?;
        Some(Self {
            replay: r.path.to_string_lossy().into_owned(),
            stage: slp::stage_name(s.stage_id).into(),
            stage_id: s.stage_id,
            players: s
                .players
                .iter()
                .map(|p| PlayerSummary {
                    port: p.port,
                    character: slp::character_name(p.character_id).into(),
                    character_id: p.character_id,
                    costume: p.costume,
                    name: if !p.display_name.is_empty() {
                        p.display_name.clone()
                    } else if !p.nametag.is_empty() {
                        p.nametag.clone()
                    } else if p.player_type == 1 {
                        "CPU".into()
                    } else {
                        format!("Port {}", p.port)
                    },
                    code: p.connect_code.clone(),
                })
                .collect(),
            last_frame: r.last_frame(),
            played_at,
            added_at: None,
        })
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub enum ClipSource {
    /// Button combo pressed during the game.
    Combo,
    /// Button combo pressed during the next game's countdown.
    GameEnd,
    /// Made from the app.
    Manual,
    /// Found by auto mode.
    Auto,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Clip {
    pub id: String,
    pub title: String,
    pub created_at: DateTime<Local>,
    pub source: ClipSource,
    /// Library copy of the replay.
    pub replay: String,
    pub game: GameSummary,
    pub mark_frame: i32,
    pub start_frame: i32,
    pub end_frame: i32,
    pub mute_music: bool,
    #[serde(default)]
    pub favorite: bool,
    /// Last rendered video and the settings it was rendered with.
    #[serde(default)]
    pub video: Option<String>,
    #[serde(default)]
    pub video_key: Option<String>,
    /// The full Dolphin render. Trims inside its range are cut from it
    /// instead of rendering again.
    #[serde(default)]
    pub master: Option<Master>,
    /// Small still for the library card.
    #[serde(default)]
    pub thumb: Option<String>,
    /// The combo or punish this clip shows, if any.
    #[serde(default)]
    pub highlight: Option<Highlight>,
}

/// A combo the app found on its own after a game, waiting for the user to keep or dismiss.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Suggestion {
    pub id: String,
    pub title: String,
    pub game: GameSummary,
    pub start_frame: i32,
    pub end_frame: i32,
    pub highlight: Highlight,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Master {
    pub path: String,
    pub start_frame: i32,
    pub end_frame: i32,
    pub mute_music: bool,
    /// Look, resolution and backend it was rendered with.
    pub look: String,
    /// Filled in for the UI: usable with the current settings.
    #[serde(default, skip_deserializing)]
    pub current: bool,
    /// Filled in for the UI: rendered with different video settings than now.
    #[serde(default, skip_deserializing)]
    pub outdated: bool,
}

impl Clip {
    /// Identifies what the rendered video depends on, so stale renders can be spotted.
    pub fn render_key(&self, extra: &str) -> String {
        format!("{}:{}:{}:{}:{}", self.replay, self.start_frame, self.end_frame, self.mute_music, extra)
    }
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LibraryData {
    pub clips: Vec<Clip>,
    /// Recently finished games, newest first, for clipping from the app.
    #[serde(default)]
    pub recent_games: Vec<GameSummary>,
    /// Highlights found after games ("Suggested" in the library).
    #[serde(default)]
    pub suggestions: Vec<Suggestion>,
}

/// "Falco vs Marth, 4-hit combo, 62%", or "Fox vs Falco on Battlefield".
pub fn clip_title(game: &GameSummary, h: Option<&Highlight>) -> String {
    let chars: Vec<&str> = game.players.iter().map(|p| p.character.as_str()).collect();
    match h {
        Some(h) if game.players.len() == 2 => {
            let by = |i: usize| game.players.iter().find(|p| p.port as usize == i + 1).map(|p| p.character.as_str()).unwrap_or("?");
            format!("{} vs {}, {}", by(h.attacker), by(h.victim), h.describe())
        }
        Some(h) => format!("{} on {}, {}", chars.join(" vs "), game.stage, h.describe()),
        None => format!("{} on {}", chars.join(" vs "), game.stage),
    }
}

/// Finds what a clip shows: the best combo by `attackers` inside it.
pub fn find_highlight(replay: &Path, start: i32, end: i32, attackers: &[usize], kind: PunishKind) -> Option<Highlight> {
    let r = SlpReader::read_all(replay).ok()?;
    let ports: Vec<usize> = if attackers.is_empty() {
        let p = crate::combo::listening_ports(&r, "");
        (0..4).filter(|&i| p[i]).collect()
    } else {
        attackers.to_vec()
    };
    best_in_range(&r, start, end, &ports, kind)
}

pub struct Library {
    pub dir: PathBuf,
    pub data: LibraryData,
    /// New clips start with the music removed (from Settings).
    pub mute_default: bool,
}

const RECENT_LIMIT: usize = 200;

impl Library {
    pub fn open(dir: impl AsRef<Path>) -> Self {
        let dir = dir.as_ref().to_path_buf();
        let data = std::fs::read_to_string(dir.join("library.json"))
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default();
        Self { dir, data, mute_default: false }
    }

    pub fn save(&self) -> anyhow::Result<()> {
        std::fs::create_dir_all(&self.dir)?;
        let tmp = self.dir.join("library.json.tmp");
        std::fs::write(&tmp, serde_json::to_string_pretty(&self.data)?)?;
        std::fs::rename(tmp, self.dir.join("library.json"))?;
        Ok(())
    }

    pub fn replays_dir(&self) -> PathBuf {
        self.dir.join("replays")
    }
    pub fn exports_dir(&self) -> PathBuf {
        self.dir.join("exports")
    }

    /// Copies a finished replay into the library (once) and returns the copy's path.
    pub fn store_replay(&self, src: &Path) -> anyhow::Result<PathBuf> {
        let dir = self.replays_dir();
        std::fs::create_dir_all(&dir)?;
        if src.starts_with(&dir) {
            return Ok(src.to_path_buf());
        }
        let name = src.file_name().ok_or_else(|| anyhow::anyhow!("bad replay path"))?;
        let dest = dir.join(name);
        let same = std::fs::metadata(&dest).ok().map(|m| m.len()) == std::fs::metadata(src).ok().map(|m| m.len());
        if !dest.exists() || !same {
            std::fs::copy(src, &dest)?;
        }
        Ok(dest)
    }

    pub fn push_recent(&mut self, mut g: GameSummary) {
        let now = Local::now();
        g.added_at.get_or_insert(now);
        self.data.recent_games.retain(|x| x.replay != g.replay && x.is_recent(now));
        self.data.recent_games.insert(0, g);
        self.data.recent_games.truncate(RECENT_LIMIT);
    }

    /// Creates a clip around `mark` in a finished replay.
    pub fn add_clip(
        &mut self,
        replay: &Path,
        game: &GameSummary,
        mark: i32,
        before: f32,
        after: f32,
        source: ClipSource,
        who: &[usize],
    ) -> anyhow::Result<Clip> {
        let start = (mark - (before * 60.0) as i32).max(FIRST_FRAME);
        let end = (mark + (after * 60.0) as i32).min(game.last_frame).max(start + 1);
        self.add_clip_range(replay, game, mark, start, end, source, who, PunishKind::Combo)
    }

    /// Creates a clip of exactly `start`..`end`.
    pub fn add_clip_range(
        &mut self,
        replay: &Path,
        game: &GameSummary,
        mark: i32,
        start: i32,
        end: i32,
        source: ClipSource,
        who: &[usize],
        kind: PunishKind,
    ) -> anyhow::Result<Clip> {
        let stored = self.store_replay(replay)?;
        let mut game = game.clone();
        game.replay = stored.to_string_lossy().into_owned();
        let start = start.max(FIRST_FRAME);
        let end = end.min(game.last_frame).max(start + 1);
        let highlight = find_highlight(&stored, start, end, who, kind);
        let clip = Clip {
            id: uuid::Uuid::new_v4().to_string(),
            title: clip_title(&game, highlight.as_ref()),
            created_at: Local::now(),
            source,
            replay: game.replay.clone(),
            game,
            mark_frame: mark,
            start_frame: start,
            end_frame: end,
            mute_music: self.mute_default,
            favorite: false,
            video: None,
            video_key: None,
            master: None,
            thumb: None,
            highlight,
        };
        self.data.clips.insert(0, clip.clone());
        self.save()?;
        Ok(clip)
    }

    /// Remembers highlights from a finished game, skipping ones already clipped.
    pub fn add_suggestions(&mut self, replay: &Path, game: &GameSummary, found: Vec<Highlight>) {
        let name = replay.file_name();
        let now = Local::now();
        self.data.suggestions.retain(|s| s.game.is_recent(now));
        for h in found {
            let clipped = self.data.clips.iter().any(|c| {
                Path::new(&c.replay).file_name() == name && c.start_frame <= h.peak_frame && h.peak_frame <= c.end_frame
            });
            if clipped {
                continue;
            }
            let start = (h.start_frame - 60).max(FIRST_FRAME);
            let end = (if h.did_kill { h.end_frame + 45 } else { h.end_frame + 15 }).min(game.last_frame);
            self.data.suggestions.insert(
                0,
                Suggestion { id: uuid::Uuid::new_v4().to_string(), title: clip_title(game, Some(&h)), game: game.clone(), start_frame: start, end_frame: end, highlight: h },
            );
        }
        self.data.suggestions.truncate(30);
    }

    pub fn get(&self, id: &str) -> Option<&Clip> {
        self.data.clips.iter().find(|c| c.id == id)
    }

    pub fn get_mut(&mut self, id: &str) -> Option<&mut Clip> {
        self.data.clips.iter_mut().find(|c| c.id == id)
    }

    pub fn delete(&mut self, id: &str) -> anyhow::Result<()> {
        let Some(pos) = self.data.clips.iter().position(|c| c.id == id) else { return Ok(()) };
        let clip = self.data.clips.remove(pos);
        if let Some(v) = &clip.video {
            let _ = std::fs::remove_file(v);
        }
        if let Some(m) = &clip.master {
            let _ = std::fs::remove_file(&m.path);
        }
        if let Some(t) = &clip.thumb {
            let _ = std::fs::remove_file(t);
        }
        // Drop the replay copy when no other clip uses it.
        if !self.data.clips.iter().any(|c| c.replay == clip.replay) {
            let p = PathBuf::from(&clip.replay);
            if p.starts_with(self.replays_dir()) {
                let _ = std::fs::remove_file(p);
            }
        }
        self.save()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::slp::tests_support::synth;

    #[test]
    fn clip_window_is_clamped() {
        let dir = std::env::temp_dir().join(format!("lib-test-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let src = dir.join("Game_1.slp");
        std::fs::write(&src, synth(600, |_| 0, true)).unwrap();
        let r = SlpReader::read_all(&src).unwrap();
        let g = GameSummary::from_reader(&r, Local::now()).unwrap();
        let mut lib = Library::open(dir.join("lib"));
        let c = lib.add_clip(&src, &g, 400, 15.0, 2.0, ClipSource::Combo, &[]).unwrap();
        assert_eq!(c.start_frame, FIRST_FRAME);
        assert_eq!(c.end_frame, g.last_frame);
        assert!(Path::new(&c.replay).exists());
        assert_eq!(c.title, "Fox vs Falco on Battlefield");
        let reopened = Library::open(dir.join("lib"));
        assert_eq!(reopened.data.clips.len(), 1);
    }
}
