//! A small app log (logs/melee-clipper.log in the app data folder) and crash
//! reports. A panic writes logs/crash-<time>.txt; the next start offers to
//! report it. Nothing is sent anywhere unless the user chooses to.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use parking_lot::Mutex;

static LOG: OnceLock<Mutex<PathBuf>> = OnceLock::new();
const MAX_LOG: u64 = 1 << 20;

pub fn dir(app_data: &Path) -> PathBuf {
    app_data.join("logs")
}

/// Starts the log and installs the crash handler.
pub fn init(app_data: &Path) {
    let d = dir(app_data);
    let _ = std::fs::create_dir_all(&d);
    let path = d.join("melee-clipper.log");
    // Keep one old log around instead of growing forever.
    if std::fs::metadata(&path).is_ok_and(|m| m.len() > MAX_LOG) {
        let _ = std::fs::rename(&path, d.join("melee-clipper.old.log"));
    }
    let _ = LOG.set(Mutex::new(path));
    info(&format!("Melee Clipper {} started on {}", env!("CARGO_PKG_VERSION"), std::env::consts::OS));

    let crash_dir = d.clone();
    let default = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |p| {
        let msg = p
            .payload()
            .downcast_ref::<&str>()
            .map(|s| s.to_string())
            .or_else(|| p.payload().downcast_ref::<String>().cloned())
            .unwrap_or_else(|| "unknown panic".into());
        let at = p.location().map(|l| format!("{}:{}", l.file(), l.line())).unwrap_or_default();
        let thread = std::thread::current().name().unwrap_or("unnamed").to_string();
        let report = format!(
            "Melee Clipper {}\nOS: {}\nTime: {}\nThread: {thread}\nAt: {at}\n\n{msg}\n",
            env!("CARGO_PKG_VERSION"),
            std::env::consts::OS,
            chrono::Local::now().format("%Y-%m-%d %H:%M:%S"),
        );
        error(&format!("crash at {at}: {msg}"));
        let name = format!("crash-{}.txt", chrono::Local::now().format("%Y%m%d-%H%M%S"));
        let _ = std::fs::write(crash_dir.join(name), report);
        default(p);
    }));
}

fn write(level: &str, msg: &str) {
    let Some(path) = LOG.get() else { return };
    let path = path.lock();
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&*path) {
        let _ = writeln!(f, "{} {level} {}", chrono::Local::now().format("%Y-%m-%d %H:%M:%S"), msg.trim_end());
    }
}

pub fn info(msg: &str) {
    write("INFO ", msg);
}

pub fn warn(msg: &str) {
    write("WARN ", msg);
}

pub fn error(msg: &str) {
    write("ERROR", msg);
}

/// The newest crash report nobody has looked at yet.
pub fn pending_crash(app_data: &Path) -> Option<(PathBuf, String)> {
    let d = dir(app_data);
    let mut crashes: Vec<PathBuf> = std::fs::read_dir(&d)
        .ok()?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with("crash-") && n.ends_with(".txt")))
        .collect();
    crashes.sort();
    let p = crashes.pop()?;
    let text = std::fs::read_to_string(&p).ok()?;
    Some((p, text))
}

/// Marks a crash report as seen (renames it so it isn't offered again).
pub fn dismiss_crash(path: &Path) {
    if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
        let _ = std::fs::rename(path, path.with_file_name(name.replacen("crash-", "seen-crash-", 1)));
    }
}

/// The last lines of the log, for a bug report.
pub fn tail(lines: usize) -> String {
    let Some(path) = LOG.get() else { return String::new() };
    let text = std::fs::read_to_string(&*path.lock()).unwrap_or_default();
    let all: Vec<&str> = text.lines().collect();
    all[all.len().saturating_sub(lines)..].join("\n")
}
