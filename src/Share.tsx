import { useEffect, useRef, useState } from "react";
import { openUrl, revealItemInDir } from "@tauri-apps/plugin-opener";
import { startDrag } from "@crabnebula/tauri-plugin-drag";
import { api, fileUrl, Webhook } from "./api";
import { errText, Icon, useToast } from "./ui";

/** Share button with a small menu: Discord, X, copy, show in folder. */
/** `path` is the video; without one, `prepare` makes it first (a quick cut of the full render). */
export function ShareMenu({ path: given, title, prepare }: { path: string | null; title: string; prepare?: () => Promise<string> }) {
  const toast = useToast();
  const [open, setOpen] = useState(false);
  const [discordOpen, setDiscordOpen] = useState(false);
  const [xOpen, setXOpen] = useState(false);
  const [path, setPath] = useState<string | null>(given);
  const [preparing, setPreparing] = useState(false);
  useEffect(() => setPath(given), [given]);
  const ready = async (): Promise<string> => {
    if (path) return path;
    if (!prepare) throw new Error("Export the clip first");
    setPreparing(true);
    try { const p = await prepare(); setPath(p); return p; } finally { setPreparing(false); }
  };
  const [message, setMessage] = useState(title);
  const [busy, setBusy] = useState(false);
  const [hooks, setHooks] = useState<Webhook[]>([]);
  const [hook, setHook] = useState(0);
  const [from, setFrom] = useState("");
  const ref = useRef<HTMLDivElement>(null);

  useEffect(() => {
    const close = (e: MouseEvent) => { if (ref.current && !ref.current.contains(e.target as Node)) setOpen(false); };
    document.addEventListener("mousedown", close);
    return () => document.removeEventListener("mousedown", close);
  }, []);

  const copy = async () => {
    try { await api.copyVideo(await ready()); toast("Video copied to your clipboard. Paste it into Discord, a chat or a folder with Ctrl+V.", "ok"); } catch (e) { toast(errText(e), "error"); }
  };

  const items = [
    { icon: "share", label: "Post to Discord", run: async () => {
      const s = await api.settings();
      const list = s.discordWebhooks.filter((w) => w.url.trim());
      if (!list.length) throw new Error("Add a Discord webhook in Settings → General → Sharing first");
      setHooks(list);
      setHook((h) => (h < list.length ? h : 0));
      setFrom(s.shareName.trim() || (await api.myName().catch(() => "")));
      await ready();
      setDiscordOpen(true);
    } },
    { icon: "x", label: "Post on X", run: async () => { await ready(); setXOpen(true); } },
    { icon: "copy", label: "Copy video to clipboard", run: copy },
  ];

  return (
    <div className="share row" ref={ref}>
      <button className="btn ghost" disabled={preparing} onClick={() => ready().then(revealItemInDir).catch((e) => toast(errText(e), "error"))}><Icon name="folder" size={14} /> Show in folder</button>
      <button className="btn" disabled={preparing} onClick={() => setOpen(!open)}><Icon name="share" size={14} /> {preparing ? "Trimming…" : "Share"}</button>
      {open && (
        <div className="menu">
          {items.map((it) => (
            <button key={it.label} onClick={() => { setOpen(false); Promise.resolve(it.run()).catch((e) => toast(errText(e), "error")); }}>
              <Icon name={it.icon} size={14} /> {it.label}
            </button>
          ))}
        </div>
      )}
      {xOpen && path && <XModal path={path} title={title} onClose={() => setXOpen(false)} />}
      {discordOpen && (
        <div className="modal-backdrop" onClick={() => !busy && setDiscordOpen(false)}>
          <div className="modal small" onClick={(e) => e.stopPropagation()}>
            <div className="modal-head">
              <h2>Post to Discord</h2>
              <button className="btn ghost icon-btn" onClick={() => setDiscordOpen(false)} disabled={busy}><Icon name="x" /></button>
            </div>
            {hooks.length > 1 && (
              <div className="hook-pick" role="radiogroup" aria-label="Post to">
                {hooks.map((w, i) => (
                  <button key={i} role="radio" aria-checked={hook === i} className={`chip ${hook === i ? "on" : ""}`} onClick={() => setHook(i)}>
                    {w.name || `Webhook ${i + 1}`}
                  </button>
                ))}
              </div>
            )}
            <textarea className="field" rows={3} value={message} onChange={(e) => setMessage(e.target.value)} />
            <p className="muted small">
              Posts to {hooks.length === 1 ? <strong>{hooks[0].name || "your webhook"}</strong> : "the webhook picked above"}
              {from ? <>, signed "(From: {from})"</> : null}. Videos over 10 MB are compressed to fit first.
            </p>
            <div className="modal-foot">
              <button className="btn primary" disabled={busy} onClick={async () => {
                setBusy(true);
                try { await api.shareDiscord(await ready(), message, hook); toast("Posted to Discord", "ok"); setDiscordOpen(false); }
                catch (e) { toast(errText(e), "error"); }
                setBusy(false);
              }}>{busy ? "Posting…" : "Post"}</button>
            </div>
          </div>
        </div>
      )}
    </div>
  );
}

const xIntent = (title: string) => `https://x.com/intent/post?text=${encodeURIComponent(title + " #Melee #SSBM")}`;

/**
 * X has no way for an app to pre-attach a video to its post page (only its paid
 * API can upload), so this opens the post and hands over the video: drag the
 * tile into the post, or paste it there (it's on the clipboard).
 */
function XModal({ path, title, onClose }: { path: string; title: string; onClose: () => void }) {
  const toast = useToast();
  const [icon, setIcon] = useState<string | null>(null);
  const [dropped, setDropped] = useState(false);
  useEffect(() => {
    api.dragIcon().then(setIcon).catch(() => {});
    api.copyVideo(path).catch(() => {});
    openUrl(xIntent(title)).catch((e) => toast(errText(e), "error"));
  }, [path, title, toast]);

  const drag = (e: React.DragEvent) => {
    e.preventDefault();
    if (!icon) return;
    startDrag({ item: [path], icon, mode: "copy" }, (r) => { if (r.result === "Dropped") setDropped(true); }).catch((err) => toast(errText(err), "error"));
  };

  return (
    <div className="modal-backdrop" onClick={onClose}>
      <div className="modal small" onClick={(e) => e.stopPropagation()}>
        <div className="modal-head">
          <h2>Post on X</h2>
          <button className="btn ghost icon-btn" onClick={onClose}><Icon name="x" /></button>
        </div>
        <p className="muted small">Your browser opened a new post. Drag the video into it:</p>
        <div className={`drag-tile ${dropped ? "done" : ""}`} draggable onDragStart={drag} title="Drag into your post">
          <video src={fileUrl(path)} muted preload="metadata" />
          <div>
            <strong>{dropped ? "Dropped. Check your post." : "Drag me into the post"}</strong>
            <span className="muted small">or click the post and press Ctrl+V. The video is already on your clipboard.</span>
          </div>
        </div>
        <p className="muted small">X doesn't let apps attach a video to a post for you, so this one drag is the fastest way in.</p>
        <div className="modal-foot">
          <button className="btn ghost" onClick={() => revealItemInDir(path)}><Icon name="folder" size={14} /> Show in folder</button>
          <button className="btn" onClick={() => openUrl(xIntent(title))}>Open the post again</button>
          <button className="btn primary" onClick={onClose}>Done</button>
        </div>
      </div>
    </div>
  );
}
