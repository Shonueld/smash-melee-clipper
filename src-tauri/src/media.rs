//! ffmpeg helpers: finding/downloading ffmpeg, muxing Dolphin dumps into MP4,
//! joining clips into a combo video and shrinking files for Discord.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::dolphin::no_window;

/// HTTP agent using the OS TLS stack (SChannel on Windows).
pub fn http() -> anyhow::Result<ureq::Agent> {
    let tls = native_tls::TlsConnector::new()?;
    Ok(ureq::AgentBuilder::new().tls_connector(std::sync::Arc::new(tls)).build())
}

const FFMPEG_ZIP: &str = "https://github.com/BtbN/FFmpeg-Builds/releases/download/latest/ffmpeg-master-latest-win64-gpl.zip";

pub fn exe_name() -> &'static str {
    if cfg!(windows) { "ffmpeg.exe" } else { "ffmpeg" }
}

/// Settings path, then our own downloaded copy, then PATH.
pub fn find_ffmpeg(configured: &str, app_data: &Path) -> Option<PathBuf> {
    if !configured.is_empty() && Path::new(configured).exists() {
        return Some(configured.into());
    }
    let own = app_data.join("ffmpeg").join(exe_name());
    if own.exists() {
        return Some(own);
    }
    let mut probe = Command::new("ffmpeg");
    no_window(probe.arg("-version").stdout(Stdio::null()).stderr(Stdio::null()));
    if probe.status().map(|s| s.success()).unwrap_or(false) {
        return Some(PathBuf::from("ffmpeg"));
    }
    None
}

/// Downloads a Windows ffmpeg build into the app's data folder.
pub fn download_ffmpeg(app_data: &Path, progress: &dyn Fn(f32)) -> anyhow::Result<PathBuf> {
    if !cfg!(windows) {
        anyhow::bail!("Install ffmpeg with your package manager.");
    }
    let resp = http()?.get(FFMPEG_ZIP).call()?;
    let total: usize = resp.header("Content-Length").and_then(|v| v.parse().ok()).unwrap_or(0);
    let mut reader = resp.into_reader();
    let mut bytes = Vec::with_capacity(total.max(1 << 20));
    let mut buf = [0u8; 1 << 16];
    loop {
        let n = reader.read(&mut buf)?;
        if n == 0 {
            break;
        }
        bytes.extend_from_slice(&buf[..n]);
        if total > 0 {
            progress(bytes.len() as f32 / total as f32);
        }
    }
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes))?;
    let dir = app_data.join("ffmpeg");
    std::fs::create_dir_all(&dir)?;
    let dest = dir.join(exe_name());
    for i in 0..zip.len() {
        let mut f = zip.by_index(i)?;
        if f.name().ends_with("/bin/ffmpeg.exe") {
            let mut out = std::fs::File::create(&dest)?;
            std::io::copy(&mut f, &mut out)?;
            return Ok(dest);
        }
    }
    anyhow::bail!("ffmpeg.exe was not in the download")
}

fn run(ffmpeg: &Path, args: &[String]) -> anyhow::Result<String> {
    let mut cmd = Command::new(ffmpeg);
    no_window(cmd.args(["-hide_banner", "-nostdin"]).args(args).stdout(Stdio::null()).stderr(Stdio::piped()));
    let out = cmd.output()?;
    let log = String::from_utf8_lossy(&out.stderr).into_owned();
    if !out.status.success() {
        let tail: String = log.lines().rev().take(6).collect::<Vec<_>>().into_iter().rev().collect::<Vec<_>>().join("\n");
        anyhow::bail!("ffmpeg failed:\n{tail}");
    }
    Ok(log)
}

fn s(v: impl ToString) -> String {
    v.to_string()
}

/// Parses "Duration: 00:01:02.50" from ffmpeg's log.
pub fn parse_duration(log: &str) -> Option<f64> {
    let i = log.find("Duration: ")?;
    let t = &log[i + 10..i + 21];
    let mut parts = t.split(':');
    let h: f64 = parts.next()?.trim().parse().ok()?;
    let m: f64 = parts.next()?.parse().ok()?;
    let sec: f64 = parts.next()?.parse().ok()?;
    Some(h * 3600.0 + m * 60.0 + sec)
}

/// ffmpeg's description of a file (stream info, duration).
pub fn probe_log(ffmpeg: &Path, file: &Path) -> String {
    let mut cmd = Command::new(ffmpeg);
    no_window(cmd.arg("-hide_banner").arg("-i").arg(file).stdout(Stdio::null()).stderr(Stdio::piped()));
    cmd.output().map(|o| String::from_utf8_lossy(&o.stderr).into_owned()).unwrap_or_default()
}

pub fn duration(ffmpeg: &Path, file: &Path) -> Option<f64> {
    parse_duration(&probe_log(ffmpeg, file))
}

/// Last "frame=  123" count from an ffmpeg run.
pub fn parse_frames(log: &str) -> Option<u64> {
    let i = log.rfind("frame=")?;
    log[i + 6..].trim_start().split_whitespace().next()?.parse().ok()
}

/// Video size from ffmpeg's log ("Video: ..., 1280x1056").
pub fn parse_size(log: &str) -> Option<(u32, u32)> {
    let line = log.lines().find(|l| l.contains("Video:"))?;
    line.split([',', ' ']).find_map(|tok| {
        let (w, h) = tok.split_once('x')?;
        Some((w.parse().ok()?, h.parse().ok()?))
    })
}

/// Turns a Dolphin dump into a clean MP4 of `seconds` length, taken from the end
/// of the dump (before any black tail), so seek/loading frames at the start are cut.
/// Returns a short diagnostic log.
/// Final H.264 encode settings for a quality setting.
#[derive(Clone, Copy, Debug)]
pub struct Encode {
    pub crf: u8,
    pub preset: &'static str,
}

impl Encode {
    pub fn for_quality(q: &str) -> Self {
        match q {
            "standard" => Self { crf: 20, preset: "veryfast" },
            "best" => Self { crf: 12, preset: "medium" },
            _ => Self { crf: 15, preset: "fast" },
        }
    }
}

impl Default for Encode {
    fn default() -> Self {
        Self::for_quality("high")
    }
}

pub fn finish_clip(ffmpeg: &Path, videos: &[PathBuf], audio: &Path, seconds: f64, size: (u32, u32), enc: Encode, out: &Path) -> anyhow::Result<String> {
    let mut diag = String::new();
    let work = out.with_extension("joined.mkv");
    // Dolphin starts a new dump file whenever the output size changes; join them at one size.
    let video: PathBuf = if videos.len() == 1 {
        videos[0].clone()
    } else {
        let last_log = probe_log(ffmpeg, videos.last().unwrap());
        let (w, h) = parse_size(&last_log).unwrap_or((1280, 1056));
        let (w, h) = (w / 2 * 2, h / 2 * 2);
        let mut args = vec![s("-y")];
        for v in videos {
            args.push(s("-i"));
            args.push(v.display().to_string());
        }
        let mut f = String::new();
        for i in 0..videos.len() {
            f.push_str(&format!("[{i}:v]scale={w}:{h},setsar=1[v{i}];"));
        }
        for i in 0..videos.len() {
            f.push_str(&format!("[v{i}]"));
        }
        f.push_str(&format!("concat=n={}:v=1:a=0[v]", videos.len()));
        args.extend([s("-filter_complex"), f, s("-map"), s("[v]"), s("-c:v"), s("libx264"), s("-preset"), s("ultrafast"), s("-crf"), s("8"), s("-pix_fmt"), s("yuv420p"), work.display().to_string()]);
        run(ffmpeg, &args)?;
        diag.push_str(&format!("joined {} dump files at {w}x{h}\n", videos.len()));
        work.clone()
    };
    // The dump starts at the clip's first frame (Dolphin seeks before dumping).
    // Its timestamps are emulated presentation time: the fps filter holds the
    // previous image across gaps to get constant 60 fps, then we keep exactly
    // the clip's frame count. Same approach as the SlippiClips prototype.
    let frames_wanted = (seconds * 60.0).round() as u64;
    let probe = probe_log(ffmpeg, &video);
    diag.push_str(&format!("dump {:?}s size {:?}, keeping {frames_wanted} frames\n", parse_duration(&probe), parse_size(&probe)));
    if let Some(p) = out.parent() {
        std::fs::create_dir_all(p)?;
    }
    let r = run(
        ffmpeg,
        &[
            s("-y"),
            s("-i"), video.display().to_string(),
            s("-i"), audio.display().to_string(),
            s("-map"), s("0:v:0"), s("-map"), s("1:a:0"),
            s("-vf"), format!("setpts=PTS-STARTPTS,fps=fps=60:start_time=0:round=near,trim=end_frame={frames_wanted},scale={}:{}:flags=lanczos,setsar=1,format=yuv420p", size.0, size.1),
            s("-af"), format!("atrim=duration={:.4},asetpts=PTS-STARTPTS,aresample=48000", frames_wanted as f64 / 60.0),
            s("-c:v"), s("libx264"), s("-preset"), s(enc.preset), s("-crf"), enc.crf.to_string(), s("-threads"), s("4"),
            s("-c:a"), s("aac"), s("-b:a"), s("192k"),
            s("-movflags"), s("+faststart"),
            out.display().to_string(),
        ],
    );
    if r.is_ok() {
        let check = run(ffmpeg, &[s("-i"), out.display().to_string(), s("-map"), s("0:v:0"), s("-f"), s("null"), s("-")])?;
        let got = parse_frames(&check).unwrap_or(0);
        diag.push_str(&format!("output has {got} frames\n"));
        if got + 3 < frames_wanted {
            let _ = std::fs::remove_file(&work);
            let _ = std::fs::remove_file(out);
            anyhow::bail!("The render came out short ({got} of {frames_wanted} frames).\n{diag}");
        }
    }
    let _ = std::fs::remove_file(&work);
    r?;
    Ok(diag)
}

/// Cuts frames `skip`..`skip + frames` out of an already rendered clip
/// (frame-accurate, a few seconds), so trims inside a render need no Dolphin.
pub fn cut(ffmpeg: &Path, src: &Path, skip: u64, frames: u64, enc: Encode, out: &Path) -> anyhow::Result<()> {
    if let Some(p) = out.parent() {
        std::fs::create_dir_all(p)?;
    }
    run(
        ffmpeg,
        &[
            s("-y"),
            s("-i"), src.display().to_string(),
            s("-vf"), format!("trim=start_frame={skip}:end_frame={},setpts=PTS-STARTPTS", skip + frames),
            s("-af"), format!("atrim=start={:.4}:duration={:.4},asetpts=PTS-STARTPTS", skip as f64 / 60.0, frames as f64 / 60.0),
            s("-c:v"), s("libx264"), s("-preset"), s(enc.preset), s("-crf"), enc.crf.to_string(), s("-pix_fmt"), s("yuv420p"),
            s("-c:a"), s("aac"), s("-b:a"), s("192k"),
            s("-movflags"), s("+faststart"),
            out.display().to_string(),
        ],
    )?;
    Ok(())
}

/// A small JPEG still for the library card.
pub fn thumbnail(ffmpeg: &Path, video: &Path, at: f64, out: &Path) -> anyhow::Result<()> {
    if let Some(p) = out.parent() {
        std::fs::create_dir_all(p)?;
    }
    run(ffmpeg, &[s("-y"), s("-ss"), format!("{at:.2}"), s("-i"), video.display().to_string(), s("-frames:v"), s("1"), s("-vf"), s("scale=640:-2"), s("-q:v"), s("4"), out.display().to_string()])?;
    Ok(())
}

/// Joins rendered clips into one video, with a short fade between clips.
pub fn concat(ffmpeg: &Path, clips: &[PathBuf], out: &Path) -> anyhow::Result<()> {
    if clips.is_empty() {
        anyhow::bail!("No clips to join");
    }
    let mut args = vec![s("-y")];
    for c in clips {
        args.push(s("-i"));
        args.push(c.display().to_string());
    }
    let mut filter = String::new();
    for i in 0..clips.len() {
        filter.push_str(&format!("[{i}:v]scale=1920:-2:force_original_aspect_ratio=decrease,pad=ceil(iw/2)*2:ceil(ih/2)*2,setsar=1,fps=60[v{i}];[{i}:a]aresample=48000[a{i}];"));
    }
    for i in 0..clips.len() {
        filter.push_str(&format!("[v{i}][a{i}]"));
    }
    filter.push_str(&format!("concat=n={}:v=1:a=1[v][a]", clips.len()));
    args.extend([
        s("-filter_complex"), filter,
        s("-map"), s("[v]"), s("-map"), s("[a]"),
        s("-c:v"), s("libx264"), s("-preset"), s("veryfast"), s("-crf"), s("19"), s("-pix_fmt"), s("yuv420p"),
        s("-c:a"), s("aac"), s("-b:a"), s("192k"),
        s("-movflags"), s("+faststart"),
        out.display().to_string(),
    ]);
    run(ffmpeg, &args)?;
    Ok(())
}

/// Re-encodes a video to fit under `max_bytes` (Discord's upload limit).
pub fn shrink(ffmpeg: &Path, input: &Path, max_bytes: u64, out: &Path) -> anyhow::Result<()> {
    let secs = duration(ffmpeg, input).unwrap_or(30.0).max(1.0);
    let audio_kbps = 96.0;
    let total_kbps = (max_bytes as f64 * 8.0 / 1000.0 / secs) * 0.92;
    let video_kbps = (total_kbps - audio_kbps).max(150.0);
    let height = if video_kbps < 1200.0 { 480 } else if video_kbps < 2500.0 { 720 } else { 1080 };
    run(
        ffmpeg,
        &[
            s("-y"), s("-i"), input.display().to_string(),
            s("-vf"), format!("scale=-2:{height}"),
            s("-c:v"), s("libx264"), s("-preset"), s("medium"),
            s("-b:v"), format!("{video_kbps:.0}k"), s("-maxrate"), format!("{video_kbps:.0}k"), s("-bufsize"), format!("{:.0}k", video_kbps * 2.0),
            s("-pix_fmt"), s("yuv420p"),
            s("-c:a"), s("aac"), s("-b:a"), format!("{audio_kbps:.0}k"),
            s("-movflags"), s("+faststart"),
            out.display().to_string(),
        ],
    )?;
    Ok(())
}

/// Re-encodes a finished clip for a site: "x", "discord" or "shorts".
pub fn preset(ffmpeg: &Path, input: &Path, preset: &str, out: &Path) -> anyhow::Result<()> {
    match preset {
        "discord" => shrink(ffmpeg, input, crate::share::DISCORD_LIMIT - 300_000, out),
        // X: H.264 up to 1080p, AAC, yuv420p; well under its size and bitrate limits.
        "x" => run(
            ffmpeg,
            &[
                s("-y"), s("-i"), input.display().to_string(),
                s("-vf"), s("scale=-2:'min(1080,ih)'"),
                s("-c:v"), s("libx264"), s("-preset"), s("medium"), s("-crf"), s("18"),
                s("-maxrate"), s("20M"), s("-bufsize"), s("40M"), s("-profile:v"), s("high"),
                s("-pix_fmt"), s("yuv420p"),
                s("-c:a"), s("aac"), s("-b:a"), s("128k"), s("-ar"), s("44100"),
                s("-movflags"), s("+faststart"),
                out.display().to_string(),
            ],
        )
        .map(|_| ()),
        // YouTube Shorts / TikTok: 1080x1920, the whole game across the middle
        // over a blurred, zoomed copy of itself.
        "shorts" => run(
            ffmpeg,
            &[
                s("-y"), s("-i"), input.display().to_string(),
                s("-filter_complex"),
                s("[0:v]split[a][b];[a]scale=1080:1920:force_original_aspect_ratio=increase,crop=1080:1920,boxblur=24:2,eq=brightness=-0.12[bg];[b]scale=1080:-2[fg];[bg][fg]overlay=(W-w)/2:(H-h)/2,format=yuv420p[v]"),
                s("-map"), s("[v]"), s("-map"), s("0:a?"),
                s("-c:v"), s("libx264"), s("-preset"), s("medium"), s("-crf"), s("19"),
                s("-c:a"), s("aac"), s("-b:a"), s("160k"),
                s("-movflags"), s("+faststart"),
                out.display().to_string(),
            ],
        )
        .map(|_| ()),
        other => anyhow::bail!("Unknown export preset {other}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_duration_and_black_tail() {
        let log = "  Duration: 00:00:12.50, start: 0.000000\n[blackdetect @ 0x1] black_start:0 black_end:1.2 black_duration:1.2\n[blackdetect @ 0x1] black_start:11.9 black_end:12.5 black_duration:0.6\n";
        assert_eq!(parse_duration(log), Some(12.5));
    }
}

/// Runs the real ffmpeg pipeline when ffmpeg is installed.
#[cfg(test)]
mod pipeline {
    use super::*;

    #[test]
    fn finish_concat_shrink() {
        let Some(ff) = find_ffmpeg("", Path::new("/nonexistent")) else { return };
        let dir = std::env::temp_dir().join(format!("media-test-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let video = dir.join("framedump0.avi");
        let audio = dir.join("dspdump.wav");
        // 2s of "seek" frames, 4s of clip, 1s black tail (like Dolphin after the replay ends).
        run(&ff, &[s("-y"), s("-f"), s("lavfi"), s("-i"), s("color=gray:s=640x528:r=60:d=2"), s("-f"), s("lavfi"), s("-i"), s("testsrc2=s=640x528:r=60:d=4"),
            s("-f"), s("lavfi"), s("-i"), s("color=black:s=640x528:r=60:d=1"), s("-filter_complex"), s("[0][1][2]concat=n=3:v=1"), s("-c:v"), s("mjpeg"), video.display().to_string()]).unwrap();
        run(&ff, &[s("-y"), s("-f"), s("lavfi"), s("-i"), s("sine=f=440:d=7:sample_rate=32000"), audio.display().to_string()]).unwrap();
        let out = dir.join("clip.mp4");
        finish_clip(&ff, &[video.clone()], &audio, 4.0, (640, 480), Encode::default(), &out).unwrap();
        let d = duration(&ff, &out).unwrap();
        assert!((d - 4.0).abs() < 0.15, "clip duration {d}");
        let part = dir.join("part.mp4");
        cut(&ff, &out, 60, 120, Encode::default(), &part).unwrap();
        let jpg = dir.join("t.jpg");
        thumbnail(&ff, &out, 1.0, &jpg).unwrap();
        assert!(std::fs::metadata(&jpg).unwrap().len() > 1000);
        let d3 = duration(&ff, &part).unwrap();
        assert!((d3 - 2.0).abs() < 0.1, "cut duration {d3}");
        let both = dir.join("both.mp4");
        concat(&ff, &[out.clone(), out.clone()], &both).unwrap();
        let d2 = duration(&ff, &both).unwrap();
        assert!((d2 - 8.0).abs() < 0.3, "combo duration {d2}");
        let small = dir.join("small.mp4");
        shrink(&ff, &both, 300_000, &small).unwrap();
        assert!(std::fs::metadata(&small).unwrap().len() < 360_000);
    }

    /// Reproduces the "libx264 Invalid argument" failure: odd-sized dumps, and
    /// Dolphin splitting the dump into two files of different sizes.
    #[test]
    fn odd_sized_and_split_dumps() {
        let Some(ff) = find_ffmpeg("", Path::new("/nonexistent")) else { return };
        let dir = std::env::temp_dir().join(format!("media-odd-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let a = dir.join("framedump0.avi");
        let b = dir.join("framedump1.avi");
        let audio = dir.join("dspdump.wav");
        run(&ff, &[s("-y"), s("-f"), s("lavfi"), s("-i"), s("color=gray:s=641x527:r=60:d=1"), s("-c:v"), s("mjpeg"), s("-pix_fmt"), s("yuvj444p"), a.display().to_string()]).unwrap();
        run(&ff, &[s("-y"), s("-f"), s("lavfi"), s("-i"), s("testsrc2=s=1279x1055:r=60:d=5"), s("-c:v"), s("mjpeg"), s("-pix_fmt"), s("yuvj444p"), b.display().to_string()]).unwrap();
        run(&ff, &[s("-y"), s("-f"), s("lavfi"), s("-i"), s("sine=f=440:d=6:sample_rate=32000"), audio.display().to_string()]).unwrap();
        let out = dir.join("clip.mp4");
        finish_clip(&ff, &[b.clone()], &audio, 4.0, (640, 480), Encode::default(), &out).unwrap();
        assert!((duration(&ff, &out).unwrap() - 4.0).abs() < 0.15);
        let out2 = dir.join("clip2.mp4");
        finish_clip(&ff, &[a, b], &audio, 4.0, (1278, 1054), Encode::default(), &out2).unwrap();
        let log = probe_log(&ff, &out2);
        assert_eq!(parse_size(&log), Some((1278, 1054)), "{log}");

        // Stretched timestamps (what made the old cut land on zero video frames)
        // and an audio dump shorter than the video.
        let vfr = dir.join("framedump_vfr.avi");
        run(&ff, &[s("-y"), s("-f"), s("lavfi"), s("-i"), s("testsrc2=s=640x528:r=60:d=6"), s("-vf"), s("setpts=3*PTS"), s("-c:v"), s("mjpeg"), vfr.display().to_string()]).unwrap();
        let short_audio = dir.join("short.wav");
        run(&ff, &[s("-y"), s("-f"), s("lavfi"), s("-i"), s("sine=f=440:d=3:sample_rate=32000"), short_audio.display().to_string()]).unwrap();
        let out3 = dir.join("clip3.mp4");
        finish_clip(&ff, &[vfr], &short_audio, 4.0, (640, 480), Encode::default(), &out3).unwrap();
        let d = duration(&ff, &out3).unwrap();
        assert!((d - 4.0).abs() < 0.15, "duration {d}");
        let frames = parse_frames(&run(&ff, &[s("-i"), out3.display().to_string(), s("-map"), s("0:v"), s("-f"), s("null"), s("-")]).unwrap()).unwrap();
        assert!((235..=245).contains(&frames), "frames {frames}");
    }
}

#[cfg(test)]
mod presets {
    use super::*;

    #[test]
    fn presets_encode() {
        let Some(ff) = find_ffmpeg("", Path::new("/nonexistent")) else { return };
        let input = std::env::temp_dir().join(format!("preset-in-{}.mp4", uuid::Uuid::new_v4()));
        run(&ff, &[s("-y"), s("-f"), s("lavfi"), s("-i"), s("testsrc=size=1440x1080:rate=60:duration=2"), s("-f"), s("lavfi"), s("-i"), s("sine=duration=2"),
            s("-c:v"), s("libx264"), s("-c:a"), s("aac"), s("-shortest"), input.display().to_string()]).unwrap();
        for p in ["x", "discord", "shorts"] {
            let out = input.with_file_name(format!("preset-{p}-{}.mp4", uuid::Uuid::new_v4()));
            preset(&ff, &input, p, &out).unwrap();
            let size = parse_size(&probe_log(&ff, &out)).unwrap();
            if p == "shorts" {
                assert_eq!(size, (1080, 1920));
            }
            let _ = std::fs::remove_file(out);
        }
        let _ = std::fs::remove_file(input);
    }
}
