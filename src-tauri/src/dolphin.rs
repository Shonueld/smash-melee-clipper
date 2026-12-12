//! Launches Slippi playback Dolphin to watch clips and to dump them to video.

use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};

use serde_json::json;

use crate::settings::Settings;

#[derive(Debug, Clone)]
pub struct Segment {
    pub replay: String,
    pub start_frame: i32,
    pub end_frame: i32,
}

#[derive(Debug, Clone, Default)]
pub struct Look {
    pub mute_music: bool,
    pub widescreen: bool,
    pub hide_hud: bool,
    pub show_player_names: bool,
    pub disable_screen_shake: bool,
}

impl Look {
    pub fn from_settings(s: &Settings, mute_music: bool) -> Self {
        Self {
            mute_music,
            widescreen: s.widescreen,
            hide_hud: s.hide_hud,
            show_player_names: s.show_player_names,
            disable_screen_shake: s.disable_screen_shake,
        }
    }
    pub fn key(&self) -> String {
        format!("{}{}{}{}", self.widescreen as u8, self.hide_hud as u8, self.show_player_names as u8, self.disable_screen_shake as u8)
    }
}

pub fn no_window(cmd: &mut Command) -> &mut Command {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // CREATE_NO_WINDOW | IDLE_PRIORITY_CLASS: helper tools only use spare CPU.
        cmd.creation_flags(0x0800_0000 | 0x0000_0040);
    }
    cmd
}

fn check_paths(s: &Settings) -> anyhow::Result<()> {
    if s.dolphin_path.is_empty() || !Path::new(&s.dolphin_path).exists() {
        anyhow::bail!("Set the Slippi playback Dolphin path in Settings first.");
    }
    if s.iso_path.is_empty() || !Path::new(&s.iso_path).exists() {
        anyhow::bail!("Set the Melee ISO path in Settings first.");
    }
    Ok(())
}

fn write_ini(path: &Path, sections: &[(&str, Vec<(String, Option<String>)>)]) -> anyhow::Result<()> {
    std::fs::create_dir_all(path.parent().unwrap())?;
    let mut out = String::new();
    for (name, entries) in sections {
        out.push_str(&format!("[{name}]\n"));
        for (k, v) in entries {
            match v {
                Some(v) => out.push_str(&format!("{k} = {v}\n")),
                None => out.push_str(&format!("{k}\n")),
            }
        }
        out.push('\n');
    }
    std::fs::write(path, out)?;
    Ok(())
}

fn gecko_sections(look: &Look, rendering: bool) -> Vec<(&'static str, Vec<(String, Option<String>)>)> {
    let codes = [
        ("$Optional: Game Music OFF", look.mute_music),
        ("$Optional: Widescreen 16:9", look.widescreen),
        ("$Optional: Hide HUD", look.hide_hud),
        ("$Optional: Show Player Names", look.show_player_names),
        ("$Optional: Disable Screen Shake", look.disable_screen_shake),
        ("$Optional: Hide Waiting For Game", rendering),
    ];
    let on = codes.iter().filter(|c| c.1).map(|c| (c.0.to_string(), None)).collect();
    let off = codes.iter().filter(|c| !c.1).map(|c| (c.0.to_string(), None)).collect();
    vec![("Gecko", vec![]), ("Gecko_Enabled", on), ("Gecko_Disabled", off)]
}

fn resolution_values(res: &str) -> (&'static str, &'static str) {
    // (Ishiiruka EFBScale, mainline InternalResolution). Always render at or
    // above the output height so ffmpeg only scales down (sharper than
    // upscaling). Measured on a 1440p setup: EFBScale 4 = 1056 px tall, 5 = 1320 px,
    // so each step is half the native 528 px: 6 = 1584, 7 = 2112, 8 = 2640.
    match res {
        "480p" => ("2", "1"),
        "720p" => ("3", "2"),
        "1440p" => ("6", "3"),
        "2160p" => ("8", "5"),
        _ => ("5", "3"),
    }
}

/// Final video size for a resolution setting, 4:3 or 16:9.
pub fn output_size(res: &str, widescreen: bool) -> (u32, u32) {
    let h: u32 = match res {
        "480p" => 480,
        "720p" => 720,
        "1440p" => 1440,
        "2160p" => 2160,
        _ => 1080,
    };
    let w = if widescreen { h * 16 / 9 } else { h * 4 / 3 };
    (w / 2 * 2, h)
}

/// Builds a throwaway Dolphin user folder with our settings and Gecko codes.
/// The player's own playback config is copied first so controls/graphics carry over.
fn make_user_dir(s: &Settings, look: &Look, dump: bool, realtime: bool) -> anyhow::Result<PathBuf> {
    let dir = std::env::temp_dir().join(format!("melee-clipper-dolphin-{}", uuid::Uuid::new_v4()));
    let config = dir.join("Config");
    std::fs::create_dir_all(&config)?;
    if !dump {
        if let Some(exe_dir) = Path::new(&s.dolphin_path).parent() {
            let own = exe_dir.join("User").join("Config");
            for name in ["GFX.ini", "Dolphin.ini"] {
                let _ = std::fs::copy(own.join(name), config.join(name));
            }
        }
    }
    if dump {
        // Settings that proved reliable in an earlier prototype: no audio
        // output, no on-screen messages, fixed small window (it starts hidden).
        let (efb, internal) = resolution_values(&s.resolution);
        let kv = |k: &str, v: &str| (k.to_string(), Some(v.to_string()));
        let mut core = vec![
            kv("CPUThread", "True"),
            kv("DSPHLE", "True"),
            // Unlimited speed renders faster than real time. While the player is
            // in a game, cap at real time so the render stays light on the GPU.
            kv("EmulationSpeed", if realtime { "1.0" } else { "0.0" }),
            kv("EnableCheats", "True"),
            kv("SlippiSaveReplays", "False"),
            kv("SlippiJukeboxEnabled", "False"),
        ];
        for i in 0..4 {
            core.push(kv(&format!("AdapterRumble{i}"), "False"));
        }
        write_ini(
            &config.join("Dolphin.ini"),
            &[
                ("Core", core),
                ("Interface", vec![kv("ConfirmStop", "False"), kv("OnScreenDisplayMessages", "False"), kv("PauseOnFocusLost", "False"), kv("ShowSplashScreen", "False")]),
                ("Movie", vec![kv("DumpFrames", "True"), kv("DumpFramesSilent", "True")]),
                ("DSP", vec![kv("DumpAudio", "True"), kv("DumpAudioSilent", "True"), kv("Backend", "No audio output")]),
                (
                    "Display",
                    vec![
                        kv("Fullscreen", "False"),
                        kv("RenderToMain", "True"),
                        kv("RenderWindowAutoSize", "False"),
                        kv("RenderWindowWidth", "640"),
                        kv("RenderWindowHeight", "480"),
                        kv("KeepWindowOnTop", "False"),
                    ],
                ),
            ],
        )?;
        write_ini(
            &config.join("GFX.ini"),
            &[
                ("Hardware", vec![kv("VSync", "False")]),
                (
                    "Settings",
                    vec![
                        kv("AspectRatio", if look.widescreen { "1" } else { "2" }),
                        kv("InternalResolutionFrameDumps", "True"),
                        kv("EFBScale", efb),
                        kv("InternalResolution", internal),
                        kv("DumpFormat", "avi"),
                        // "best" dumps lossless (FFV1); otherwise a high-bitrate dump.
                        kv("UseFFV1", if s.quality == "best" { "True" } else { "False" }),
                        kv("BitrateKbps", if s.quality == "standard" { "40000" } else { "150000" }),
                        kv("ShowFPS", "False"),
                        kv("HiresTextures", "False"),
                        kv("MSAA", "1"),
                        kv("SSAA", "False"),
                    ],
                ),
            ],
        )?;
        write_ini(&dir.join("GameSettings").join("GAL.ini"), &[("Video_Settings", vec![kv("EFBScale", efb)])])?;
        write_ini(&config.join("Hotkeys.ini"), &[("Hotkeys1", vec![kv("Device", "/0/")])])?;
    }
    write_ini(&dir.join("GameSettings").join("GALE01.ini"), &gecko_sections(look, dump))?;
    Ok(dir)
}

fn comm_file(segments: &[Segment]) -> anyhow::Result<PathBuf> {
    let path = std::env::temp_dir().join(format!("melee-clipper-comm-{}.json", uuid::Uuid::new_v4()));
    let queue: Vec<_> = segments
        .iter()
        .map(|s| json!({ "path": s.replay, "startFrame": s.start_frame, "endFrame": s.end_frame }))
        .collect();
    let body = json!({
        "mode": "queue",
        "replay": "",
        "isRealTimeMode": false,
        "outputOverlayFiles": false,
        "commandId": uuid::Uuid::new_v4().to_string(),
        "queue": queue,
    });
    std::fs::write(&path, serde_json::to_string_pretty(&body)?)?;
    Ok(path)
}

/// Opens playback Dolphin on the given segments, for watching.
pub fn watch(s: &Settings, segments: &[Segment], look: &Look) -> anyhow::Result<Child> {
    check_paths(s)?;
    let user = make_user_dir(s, look, false, true)?;
    let comm = comm_file(segments)?;
    let child = Command::new(&s.dolphin_path)
        .arg("-i")
        .arg(&comm)
        .arg("-u")
        .arg(&user)
        .arg("-b")
        .arg("-e")
        .arg(&s.iso_path)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    Ok(child)
}

pub struct Dump {
    /// Video dump files in order (Dolphin starts a new file when the size changes).
    pub videos: Vec<PathBuf>,
    pub audio: PathBuf,
    pub dir: PathBuf,
    /// Dolphin's console output, for the render log.
    pub log: String,
}

#[derive(Debug)]
pub struct Aborted;
impl std::fmt::Display for Aborted {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "render paused")
    }
}
impl std::error::Error for Aborted {}

/// Plays one segment in Dolphin with frame and audio dumping enabled, and
/// waits for playback to finish. `progress` gets 0..1; `abort` is polled and
/// stops the render early (returns `Aborted`).
pub fn dump(
    s: &Settings,
    seg: &Segment,
    look: &Look,
    mode: crate::hidden::HideMode,
    progress: &dyn Fn(f32),
    abort: &dyn Fn() -> bool,
    in_game: &dyn Fn() -> bool,
) -> anyhow::Result<Dump> {
    use std::sync::mpsc;
    use std::time::{Duration, Instant};

    check_paths(s)?;
    let user = make_user_dir(s, look, true, in_game())?;
    let out = user.join("Dump");
    std::fs::create_dir_all(&out)?;
    // Normal mode with a seek: Dolphin dumps from the seek point, so the dump
    // starts at the clip. This playback build shows the image two frames after
    // the seek boundary (measured in the SlippiClips prototype).
    let comm = std::env::temp_dir().join(format!("melee-clipper-comm-{}.json", uuid::Uuid::new_v4()));
    std::fs::write(
        &comm,
        serde_json::to_string(&json!({
            "mode": "normal",
            "replay": seg.replay,
            "startFrame": seg.start_frame - 2,
            "endFrame": seg.end_frame + 1,
            "isRealTimeMode": false,
            "rollbackDisplayMethod": "off",
            "commandId": uuid::Uuid::new_v4().to_string(),
        }))?,
    )?;
    let args: Vec<std::ffi::OsString> = vec![
        "--exec".into(),
        s.iso_path.clone().into(),
        "--batch".into(),
        "--video_backend".into(),
        s.video_backend.clone().into(),
        "--slippi-input".into(),
        comm.clone().into(),
        "--hide-seekbar".into(),
        "--output-directory".into(),
        out.clone().into(),
        "--user".into(),
        user.clone().into(),
        "--cout".into(),
    ];
    let (mut child, stdout) = crate::hidden::spawn(Path::new(&s.dolphin_path), &args, mode)?;
    let (tx, rx) = mpsc::channel::<String>();
    std::thread::spawn(move || {
        for line in BufReader::new(stdout).lines() {
            let Ok(line) = line else { break };
            if tx.send(line).is_err() {
                break;
            }
        }
    });

    let total = (seg.end_frame - seg.start_frame).max(1) as f32;
    let started = Instant::now();
    let mut log = String::new();
    let mut last_frame: Option<i32> = None;
    let mut reached_end: Option<Instant> = None;
    let mut game_end: Option<i32> = None;
    let mut aborted = false;
    let max_time = Duration::from_secs(120) + Duration::from_secs_f32(total / 60.0 * 4.0);
    let mut idle = in_game();
    child.set_idle(idle);
    loop {
        if abort() {
            aborted = true;
            break;
        }
        let now_in_game = in_game();
        if now_in_game != idle {
            idle = now_in_game;
            child.set_idle(idle);
        }
        if started.elapsed() > max_time || reached_end.map_or(false, |t| t.elapsed() > Duration::from_millis(600)) {
            break;
        }
        match rx.recv_timeout(Duration::from_millis(200)) {
            Ok(line) => {
                let line = line.trim().to_string();
                if !line.starts_with("[CURRENT_FRAME]") {
                    log.push_str(&line);
                    log.push('\n');
                }
                // [NO_GAME] can also show up before playback starts; only trust it after frames.
                if line.starts_with("[NO_GAME]") && last_frame.is_some() {
                    break;
                }
                if let Some(n) = line.strip_prefix("[GAME_END_FRAME] ") {
                    if let Ok(f) = n.trim().parse::<i32>() {
                        game_end = Some(f);
                    }
                }
                if let Some(n) = line.strip_prefix("[CURRENT_FRAME] ") {
                    if let Ok(f) = n.trim().parse::<i32>() {
                        last_frame = Some(f);
                        progress(((f - seg.start_frame) as f32 / total).clamp(0.0, 1.0));
                        let stop_at = game_end.map_or(seg.end_frame + 1, |g| g.min(seg.end_frame + 1));
                        if f >= stop_at && reached_end.is_none() {
                            reached_end = Some(Instant::now());
                        }
                    }
                }
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {
                if child.exited() {
                    break;
                }
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }
    }
    child.kill();
    let _ = std::fs::remove_file(comm);
    log.push_str(&format!("window mode {mode:?}; last frame seen: {last_frame:?}, wanted {}..{}\n", seg.start_frame, seg.end_frame));
    if aborted {
        let _ = std::fs::remove_dir_all(&user);
        return Err(Aborted.into());
    }

    // Dolphin writes into <output>/ or <user>/Dump/{Frames,Audio}/ depending on version.
    let bases = [out.clone(), out.join("Frames"), out.join("Audio"), user.join("Dump").join("Frames"), user.join("Dump").join("Audio")];
    let mut videos = Vec::new();
    for i in 0..64 {
        for ext in ["avi", "mp4"] {
            if let Some(p) = bases.iter().map(|b| b.join(format!("framedump{i}.{ext}"))).find(|p| p.exists()) {
                videos.push(p);
            }
        }
    }
    let audio = bases.iter().map(|b| b.join("dspdump.wav")).find(|p| p.exists());
    if videos.is_empty() {
        anyhow::bail!("Dolphin didn't produce a video dump. Check the Dolphin path and video backend in Settings.\n{log}");
    }
    let audio = audio.ok_or_else(|| anyhow::anyhow!("Dolphin didn't produce an audio dump.\n{log}"))?;
    Ok(Dump { videos, audio, dir: user, log })
}
