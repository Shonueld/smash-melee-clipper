use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// Physical button bits from the Slippi pre-frame update.
#[allow(dead_code)]
pub mod buttons {
    pub const DPAD_LEFT: u16 = 0x0001;
    pub const DPAD_RIGHT: u16 = 0x0002;
    pub const DPAD_DOWN: u16 = 0x0004;
    pub const DPAD_UP: u16 = 0x0008;
    pub const Z: u16 = 0x0010;
    pub const R: u16 = 0x0020;
    pub const L: u16 = 0x0040;
    pub const A: u16 = 0x0100;
    pub const B: u16 = 0x0200;
    pub const X: u16 = 0x0400;
    pub const Y: u16 = 0x0800;
    pub const START: u16 = 0x1000;
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    /// Bumped when a default changes in a way existing installs should pick up.
    /// Missing in old files, so it reads as 0 there.
    #[serde(default)]
    pub settings_version: u32,
    /// Folder Slippi writes replays into (searched recursively).
    pub replay_dir: String,
    /// Slippi playback Dolphin executable.
    pub dolphin_path: String,
    /// Melee 1.02 ISO.
    pub iso_path: String,
    /// ffmpeg executable; empty = auto.
    pub ffmpeg_path: String,
    /// Where clips, copied replays and exports live.
    pub library_dir: String,

    /// Buttons that must be held together to save a clip.
    pub combo_buttons: u16,
    /// How long (frames, 60 per second) the combo must be held.
    pub hold_frames: u32,
    pub seconds_before: f32,
    pub seconds_after: f32,
    /// Old single-mode switch (before v0.6); read once for migration.
    pub clip_mode: String,
    /// Timed clip button (combo_buttons / hold_frames / seconds_*) is on.
    pub timed_enabled: bool,
    /// Combo clip button: clips the combo or string you just landed.
    pub combo_clip_enabled: bool,
    /// Instead of a button: clip every combo that passes the filters.
    pub combo_clip_auto: bool,
    pub combo_clip_buttons: u16,
    pub combo_clip_hold: u32,
    /// Which combos count.
    pub combo_filter: crate::combo::ComboFilter,
    /// Conversion clip button: clips the whole punish you just landed.
    pub conversion_clip_enabled: bool,
    /// Instead of a button: clip every conversion that passes the filters.
    pub conversion_clip_auto: bool,
    pub conversion_clip_buttons: u16,
    pub conversion_clip_hold: u32,
    /// Which conversions count.
    pub conversion_filter: crate::combo::ComboFilter,
    /// New clips start with the game music removed.
    pub remove_music_default: bool,
    /// Only listen to this connect code (e.g. ABCD#123). Empty = any human port.
    pub my_connect_code: String,
    /// Pressing the combo during the next game's countdown clips the end of the previous game.
    pub end_of_game_grace: bool,
    pub notify_on_clip: bool,
    pub sound_on_clip: bool,
    pub start_minimized: bool,

    // Rendering
    /// Turn new and edited clips into MP4s automatically.
    pub auto_render: bool,
    /// Also render while a game is being played (off: wait so netplay isn't affected).
    pub render_during_games: bool,
    /// How the rendering Dolphin is kept out of sight: "desktop" (invisible
    /// desktop), "hideWindows", or "visible".
    pub render_window: String,
    pub video_backend: String,
    pub resolution: String,
    /// "standard", "high" or "best": dump and encode quality.
    pub quality: String,
    pub widescreen: bool,
    pub hide_hud: bool,
    pub show_player_names: bool,
    pub disable_screen_shake: bool,

    // Sharing
    /// Old single webhook (before v9); moved into discord_webhooks.
    pub discord_webhook: String,
    /// Named webhooks; sharing asks which one.
    pub discord_webhooks: Vec<Webhook>,
    /// Shown as "(From: name)" on Discord posts. Empty: your Slippi name.
    pub share_name: String,

    // App
    /// The first-run setup was finished (or skipped).
    pub setup_done: bool,
    /// Look for new versions on GitHub at startup.
    pub check_updates: bool,
    /// A version the user chose to skip.
    pub skipped_update: String,
    /// After each game, suggest big combos and kills nobody clipped.
    pub suggest_highlights: bool,
    /// The short tour of the app was shown.
    pub tour_done: bool,
}

impl Default for Settings {
    fn default() -> Self {
        let launcher = LauncherSettings::read();
        let docs = dirs::document_dir().unwrap_or_else(|| PathBuf::from("."));
        Self {
            settings_version: CURRENT_VERSION,
            replay_dir: launcher
                .root_slp_path
                .unwrap_or_else(|| docs.join("Slippi").to_string_lossy().into_owned()),
            dolphin_path: default_dolphin_path().unwrap_or_default(),
            iso_path: launcher.iso_path.unwrap_or_default(),
            ffmpeg_path: String::new(),
            library_dir: docs.join("Melee Clipper").to_string_lossy().into_owned(),
            setup_done: false,
            check_updates: true,
            skipped_update: String::new(),
            suggest_highlights: true,
            tour_done: false,
            combo_buttons: buttons::L | buttons::R | buttons::Z,
            hold_frames: 1,
            seconds_before: 20.0,
            seconds_after: 2.0,
            remove_music_default: false,
            clip_mode: "fixed".into(),
            timed_enabled: true,
            combo_clip_enabled: false,
            combo_clip_buttons: buttons::DPAD_LEFT,
            combo_clip_hold: 1,
            combo_filter: Default::default(),
            conversion_clip_enabled: false,
            conversion_clip_buttons: buttons::DPAD_RIGHT,
            conversion_clip_hold: 1,
            conversion_filter: Default::default(),
            my_connect_code: String::new(),
            end_of_game_grace: true,
            notify_on_clip: false,
            sound_on_clip: true,
            start_minimized: false,
            auto_render: true,
            render_during_games: true,
            render_window: "hideWindows".into(),
            video_backend: "OGL".into(),
            resolution: "1080p".into(),
            quality: "high".into(),
            widescreen: false,
            hide_hud: false,
            show_player_names: false,
            disable_screen_shake: false,
            discord_webhook: String::new(),
            discord_webhooks: Vec::new(),
            share_name: String::new(),
            combo_clip_auto: false,
            conversion_clip_auto: false,
        }
    }
}

/// The parts of Slippi Launcher's own settings file we can reuse.
#[derive(Default)]
struct LauncherSettings {
    iso_path: Option<String>,
    root_slp_path: Option<String>,
}

impl LauncherSettings {
    fn read() -> Self {
        let Some(cfg) = dirs::config_dir() else { return Self::default() };
        let path = cfg.join("Slippi Launcher").join("Settings");
        let Ok(text) = std::fs::read_to_string(path) else { return Self::default() };
        let Ok(v) = serde_json::from_str::<serde_json::Value>(&text) else { return Self::default() };
        let s = v.get("settings").unwrap_or(&v);
        let get = |k: &str| s.get(k).and_then(|x| x.as_str()).filter(|x| !x.is_empty()).map(String::from);
        Self { iso_path: get("isoPath"), root_slp_path: get("rootSlpPath") }
    }
}

fn default_dolphin_path() -> Option<String> {
    let cfg = dirs::config_dir()?;
    let base = cfg.join("Slippi Launcher").join("playback");
    let candidates = if cfg!(windows) {
        vec![base.join("Slippi Dolphin.exe"), base.join("Dolphin.exe")]
    } else if cfg!(target_os = "macos") {
        vec![base.join("Slippi Dolphin.app/Contents/MacOS/Slippi Dolphin")]
    } else {
        vec![base.join("Slippi_Playback-x86_64.AppImage")]
    };
    candidates.into_iter().find(|p| p.exists()).map(|p| p.to_string_lossy().into_owned())
}

pub fn config_file(app_data: &Path) -> PathBuf {
    app_data.join("settings.json")
}

const CURRENT_VERSION: u32 = 9;

pub fn load(app_data: &Path) -> Settings {
    let mut s: Settings = std::fs::read_to_string(config_file(app_data))
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default();
    if s.settings_version < 2 {
        // v2: clips render during games (at low priority) so they're ready when you stop playing.
        s.render_during_games = true;
    }
    if s.settings_version < 3 {
        // v3: OpenGL plus a hidden start window is what reliably renders out of sight.
        if s.video_backend == "D3D" {
            s.video_backend = "OGL".into();
        }
        s.render_window = "hideWindows".into();
    }
    if s.settings_version < 4 && s.seconds_before == 15.0 {
        // v4: clips default to the last 20 seconds.
        s.seconds_before = 20.0;
    }
    if s.settings_version < 5 {
        // v5: sharper renders by default; "desktop" render mode was removed.
        if s.clip_mode.is_empty() {
            s.clip_mode = "fixed".into();
        }
        if s.quality.is_empty() {
            s.quality = "high".into();
        }
        if s.render_window == "desktop" {
            s.render_window = "hideWindows".into();
        }
    }
    if s.settings_version < 6 && s.clip_mode == "combo" {
        // v6: "My last combo" became its own button; keep the user's buttons for it.
        s.combo_clip_enabled = true;
        s.combo_clip_buttons = s.combo_buttons;
        s.combo_clip_hold = s.hold_frames;
        s.timed_enabled = false;
    }
    if s.settings_version < 7 {
        // v7: first-run setup and update checks. People upgrading are already set up.
        s.setup_done = true;
        s.check_updates = true;
    }
    if s.settings_version < 8 {
        // v8: highlight suggestions are on for everyone.
        s.suggest_highlights = true;
    }
    if s.settings_version < 9 {
        // v9: notifications off and a one-frame hold by default; named webhooks.
        s.notify_on_clip = false;
        for h in [&mut s.hold_frames, &mut s.combo_clip_hold, &mut s.conversion_clip_hold] {
            if *h == 20 {
                *h = 1;
            }
        }
        if !s.discord_webhook.trim().is_empty() && s.discord_webhooks.is_empty() {
            s.discord_webhooks.push(Webhook { name: "Discord".into(), url: s.discord_webhook.trim().into() });
            s.discord_webhook.clear();
        }
        // Who did it now comes from your connect codes, not per-filter ports or names.
        for f in [&mut s.combo_filter, &mut s.conversion_filter] {
            f.port_filter = vec![1, 2, 3, 4];
            f.name_tags.clear();
        }
    }
    s.settings_version = CURRENT_VERSION;
    s
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Webhook {
    pub name: String,
    pub url: String,
}

/// The connect codes in `my_connect_code` (comma separated, for alt accounts).
pub fn codes(list: &str) -> Vec<String> {
    list.split([',', ' ', ';']).map(|c| c.trim().to_uppercase().replace('＃', "#")).filter(|c| !c.is_empty()).collect()
}

/// Paths found on this PC, for the first-run setup.
#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Detected {
    pub replay_dir: Option<String>,
    pub dolphin_path: Option<String>,
    pub iso_path: Option<String>,
}

pub fn detect() -> Detected {
    let launcher = LauncherSettings::read();
    let docs = dirs::document_dir().map(|d| d.join("Slippi"));
    let replay_dir = launcher
        .root_slp_path
        .filter(|p| Path::new(p).is_dir())
        .or_else(|| docs.filter(|d| d.is_dir()).map(|d| d.to_string_lossy().into_owned()));
    Detected {
        replay_dir,
        dolphin_path: default_dolphin_path(),
        iso_path: launcher.iso_path.filter(|p| Path::new(p).is_file()),
    }
}

pub fn save(app_data: &Path, s: &Settings) -> anyhow::Result<()> {
    std::fs::create_dir_all(app_data)?;
    std::fs::write(config_file(app_data), serde_json::to_string_pretty(s)?)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn combo_mode_becomes_combo_button() {
        let dir = std::env::temp_dir().join(format!("settings-test-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(config_file(&dir), r#"{"settingsVersion": 5, "clipMode": "combo", "comboButtons": 112, "holdFrames": 30}"#).unwrap();
        let s = load(&dir);
        assert!(s.combo_clip_enabled && !s.timed_enabled);
        assert_eq!((s.combo_clip_buttons, s.combo_clip_hold), (112, 30));
        assert_eq!(s.combo_filter, crate::combo::ComboFilter::default());
    }

    #[test]
    fn old_settings_turn_on_rendering_during_games() {
        let dir = std::env::temp_dir().join(format!("settings-test-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(config_file(&dir), r#"{"renderDuringGames": false, "comboButtons": 112}"#).unwrap();
        let s = load(&dir);
        assert!(s.render_during_games);
        assert_eq!(s.combo_buttons, 112);
        assert_eq!(s.seconds_before, 20.0);
        assert!(s.timed_enabled && !s.combo_clip_enabled);
        assert_eq!(s.settings_version, CURRENT_VERSION);
        // A choice made after the upgrade sticks.
        let mut s2 = s.clone();
        s2.render_during_games = false;
        save(&dir, &s2).unwrap();
        assert!(!load(&dir).render_during_games);
    }
}
