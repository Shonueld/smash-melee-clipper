import { useEffect, useState } from "react";
import { openUrl } from "@tauri-apps/plugin-opener";
import { api, CrashReport, Settings, Update } from "./api";
import { errText, Icon, useToast } from "./ui";

/** "A new version is out" dialog. */
export function UpdatePrompt({ update, onSkip, onClose }: { update: Update; onSkip: () => void; onClose: () => void }) {
  const toast = useToast();
  const [busy, setBusy] = useState(false);
  const notes = update.notes.trim();
  return (
    <div className="modal-backdrop">
      <div className="modal small" role="dialog" aria-labelledby="update-title">
        <div className="modal-head">
          <h2 id="update-title">Version {update.version} is out</h2>
          <button className="btn ghost icon-btn" aria-label="Later" onClick={onClose} disabled={busy}><Icon name="x" /></button>
        </div>
        {notes ? <pre className="notes">{notes}</pre> : <p className="muted small">No release notes for this one.</p>}
        <p className="muted small">The app closes, updates and opens again. Your clips and settings stay as they are.</p>
        <div className="modal-foot">
          <button className="btn ghost" disabled={busy} onClick={onSkip}>Skip this version</button>
          <button className="btn ghost" disabled={busy} onClick={onClose}>Later</button>
          <button className="btn primary" disabled={busy} onClick={async () => {
            setBusy(true);
            try { await api.installUpdate(update); } catch (e) { toast(errText(e), "error"); setBusy(false); }
          }}>{busy ? "Downloading…" : "Update now"}</button>
        </div>
      </div>
    </div>
  );
}

/** Checks once at startup (if allowed) and shows the update dialog. */
export function useUpdateCheck(settings: Settings | null) {
  const [update, setUpdate] = useState<Update | null>(null);
  const allowed = settings?.checkUpdates;
  const skipped = settings?.skippedUpdate;
  useEffect(() => {
    if (!allowed) return;
    const t = setTimeout(() => {
      api.checkUpdate().then((u) => { if (u && u.version !== skipped) setUpdate(u); }).catch(() => {});
    }, 4000);
    return () => clearTimeout(t);
    // Only on startup and when the setting is switched on.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [allowed]);
  return [update, setUpdate] as const;
}

/** After a crash: offer to report it. Nothing is sent unless the user picks it. */
export function CrashPrompt({ report, onClose }: { report: CrashReport; onClose: () => void }) {
  const toast = useToast();
  const close = () => { api.dismissCrash(report.path); onClose(); };
  const full = `${report.text.trim()}\n\nRecent log:\n${report.log}`;
  return (
    <div className="modal-backdrop">
      <div className="modal small" role="dialog" aria-labelledby="crash-title">
        <div className="modal-head">
          <h2 id="crash-title">Melee Clipper closed unexpectedly</h2>
          <button className="btn ghost icon-btn" aria-label="Close" onClick={close}><Icon name="x" /></button>
        </div>
        <p className="small">Sending the report helps get it fixed. It opens a GitHub issue you can read and edit before posting. It holds the error, the app version and recent log lines, and no replays or clips.</p>
        <pre className="notes">{report.text.trim()}</pre>
        <div className="modal-foot">
          <button className="btn ghost" onClick={async () => {
            try { await navigator.clipboard.writeText(full); toast("Copied the report", "ok"); } catch (e) { toast(errText(e), "error"); }
          }}><Icon name="copy" size={14} /> Copy</button>
          <button className="btn ghost" onClick={close}>Don't send</button>
          <button className="btn primary" onClick={async () => {
            const repo = await api.repo();
            const body = `**What were you doing when it closed?**\n\n\n\n---\n\`\`\`\n${full.slice(0, 5000)}\n\`\`\``;
            const title = `Crash: ${report.text.split("\n").filter(Boolean).pop()?.slice(0, 80) ?? "app closed"}`;
            openUrl(`https://github.com/${repo}/issues/new?title=${encodeURIComponent(title)}&body=${encodeURIComponent(body)}`).catch((e) => toast(errText(e), "error"));
            close();
          }}>Send report</button>
        </div>
      </div>
    </div>
  );
}
