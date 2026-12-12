//! Update check against the GitHub Releases of the project. The installer is
//! downloaded, checked against the SHA-256 GitHub publishes for it, and run in
//! passive mode, which closes the app, updates it and starts it again.

use std::io::Read;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

pub const REPO: &str = "Shonueld/smash-melee-clipper";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Update {
    pub version: String,
    pub notes: String,
    pub url: String,
    pub size: u64,
    pub sha256: Option<String>,
    pub page: String,
}

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    #[serde(default)]
    body: Option<String>,
    html_url: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
    browser_download_url: String,
    size: u64,
    #[serde(default)]
    digest: Option<String>,
}

fn parse(v: &str) -> Option<(u32, u32, u32)> {
    let v = v.trim().trim_start_matches('v');
    let v = v.split(['-', '+']).next()?;
    let mut it = v.split('.').map(|x| x.parse::<u32>().ok());
    Some((it.next()??, it.next().flatten().unwrap_or(0), it.next().flatten().unwrap_or(0)))
}

pub fn is_newer(latest: &str, current: &str) -> bool {
    matches!((parse(latest), parse(current)), (Some(a), Some(b)) if a > b)
}

/// The latest release, if it's newer than this build.
pub fn check() -> anyhow::Result<Option<Update>> {
    let resp = crate::media::http()?
        .get(&format!("https://api.github.com/repos/{REPO}/releases/latest"))
        .set("User-Agent", "melee-clipper-updater")
        .set("Accept", "application/vnd.github+json")
        .call();
    let rel: Release = match resp {
        Ok(r) => serde_json::from_reader(r.into_reader())?,
        // No releases yet (or the repo isn't public).
        Err(ureq::Error::Status(404, _)) => return Ok(None),
        Err(e) => return Err(e.into()),
    };
    if rel.draft || rel.prerelease || !is_newer(&rel.tag_name, env!("CARGO_PKG_VERSION")) {
        return Ok(None);
    }
    let Some(a) = rel.assets.into_iter().find(|a| a.name.to_ascii_lowercase().ends_with("-setup.exe")) else {
        return Ok(None);
    };
    Ok(Some(Update {
        version: rel.tag_name.trim_start_matches('v').to_string(),
        notes: rel.body.unwrap_or_default(),
        url: a.browser_download_url,
        size: a.size,
        sha256: a.digest.and_then(|d| d.strip_prefix("sha256:").map(|s| s.to_ascii_lowercase())),
        page: rel.html_url,
    }))
}

/// Downloads the installer into `dir` and verifies it.
pub fn download(u: &Update, dir: &Path, progress: &dyn Fn(f32)) -> anyhow::Result<PathBuf> {
    if !u.url.starts_with("https://github.com/") {
        anyhow::bail!("Unexpected download location");
    }
    std::fs::create_dir_all(dir)?;
    let resp = crate::media::http()?.get(&u.url).set("User-Agent", "melee-clipper-updater").call()?;
    let mut reader = resp.into_reader();
    let mut bytes = Vec::with_capacity(u.size as usize);
    let mut buf = [0u8; 1 << 16];
    loop {
        let n = reader.read(&mut buf)?;
        if n == 0 {
            break;
        }
        bytes.extend_from_slice(&buf[..n]);
        if u.size > 0 {
            progress(bytes.len() as f32 / u.size as f32);
        }
    }
    if u.size > 0 && bytes.len() as u64 != u.size {
        anyhow::bail!("The download was incomplete. Try again.");
    }
    if let Some(want) = &u.sha256 {
        let got: String = Sha256::digest(&bytes).iter().map(|b| format!("{b:02x}")).collect();
        if &got != want {
            anyhow::bail!("The download didn't match the release checksum, so it wasn't installed.");
        }
    }
    let path = dir.join(format!("MeleeClipper-{}-setup.exe", u.version));
    std::fs::write(&path, bytes)?;
    Ok(path)
}

/// Starts the installer. It replaces the app and starts it again when done.
pub fn run_installer(path: &Path) -> anyhow::Result<()> {
    let mut cmd = std::process::Command::new(path);
    cmd.args(["/P", "/R", "/UPDATE"]);
    cmd.spawn()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_compare() {
        assert!(is_newer("v0.7.1", "0.7.0"));
        assert!(is_newer("1.0.0", "0.9.9"));
        assert!(!is_newer("v0.7.0", "0.7.0"));
        assert!(!is_newer("0.6.9", "0.7.0"));
        assert!(!is_newer("nightly", "0.7.0"));
    }
}
