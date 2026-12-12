//! Sharing: Discord webhook upload and copying a video file to the clipboard
//! so it can be pasted into Discord, X, messaging apps, etc.

use std::path::Path;
use std::process::Command;

use crate::dolphin::no_window;

/// Discord's upload limit for accounts without Nitro (and for webhooks).
pub const DISCORD_LIMIT: u64 = 10 * 1024 * 1024;

pub fn discord_webhook(url: &str, file: &Path, message: &str) -> anyhow::Result<()> {
    let ok_host = url.starts_with("https://discord.com/api/webhooks/")
        || url.starts_with("https://discordapp.com/api/webhooks/")
        || url.starts_with("https://ptb.discord.com/api/webhooks/")
        || url.starts_with("https://canary.discord.com/api/webhooks/");
    if !ok_host {
        anyhow::bail!("That doesn't look like a Discord webhook URL.");
    }
    let bytes = std::fs::read(file)?;
    let name = file.file_name().and_then(|n| n.to_str()).unwrap_or("clip.mp4").replace('"', "");
    let boundary = format!("----meleeclipper{}", uuid::Uuid::new_v4().simple());
    let payload = serde_json::json!({ "content": message }).to_string();
    let mut body = Vec::with_capacity(bytes.len() + 1024);
    body.extend_from_slice(format!("--{boundary}\r\nContent-Disposition: form-data; name=\"payload_json\"\r\nContent-Type: application/json\r\n\r\n{payload}\r\n").as_bytes());
    body.extend_from_slice(format!("--{boundary}\r\nContent-Disposition: form-data; name=\"files[0]\"; filename=\"{name}\"\r\nContent-Type: video/mp4\r\n\r\n").as_bytes());
    body.extend_from_slice(&bytes);
    body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
    let res = crate::media::http()?
        .post(url)
        .set("Content-Type", &format!("multipart/form-data; boundary={boundary}"))
        .send_bytes(&body);
    match res {
        Ok(_) => Ok(()),
        Err(ureq::Error::Status(code, r)) => {
            let text = r.into_string().unwrap_or_default();
            anyhow::bail!("Discord answered {code}: {}", text.chars().take(200).collect::<String>())
        }
        Err(e) => Err(e.into()),
    }
}

/// Puts the file itself on the clipboard (Windows), so Ctrl+V attaches it.
pub fn copy_file_to_clipboard(file: &Path) -> anyhow::Result<()> {
    if !cfg!(windows) {
        anyhow::bail!("Copying files to the clipboard is only supported on Windows.");
    }
    let path = file.display().to_string().replace('\'', "''");
    let mut cmd = Command::new("powershell");
    no_window(cmd.args(["-NoProfile", "-NonInteractive", "-Command", &format!("Set-Clipboard -LiteralPath '{path}'")]));
    let st = cmd.status()?;
    if !st.success() {
        anyhow::bail!("Couldn't copy the file to the clipboard.");
    }
    Ok(())
}
