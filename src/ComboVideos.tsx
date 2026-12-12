import { useEffect, useState } from "react";
import { ago, api, bytes, fileUrl, VideoFile } from "./api";
import { errText, Icon, Meta, useToast } from "./ui";
import { ShareMenu } from "./Share";

export function ComboVideosView() {
  const toast = useToast();
  const [videos, setVideos] = useState<VideoFile[]>([]);
  const [playing, setPlaying] = useState<string | null>(null);
  const load = () => api.comboVideos().then((v) => { setVideos(v); setPlaying((p) => p ?? v[0]?.path ?? null); });
  useEffect(() => { load(); }, []);
  const current = videos.find((v) => v.path === playing);

  return (
    <div className="page">
      <div className="page-head">
        <div>
          <h1>Combo videos</h1>
          <p className="muted">Select clips in the Clips tab, then choose Make combo video.</p>
        </div>
      </div>
      {videos.length === 0 ? (
        <div className="empty">
          <h2>No combo videos yet</h2>
          <p>In Clips, tick the box on the corner of a few clips, then press <strong>Make combo video</strong>. You can put them in order before it renders.</p>
        </div>
      ) : (
        <div className="videos">
          {current && (
            <div className="video-main">
              <video key={current.path} src={fileUrl(current.path)} controls />
              <div className="video-bar">
                <div>
                  <div className="card-title">{current.name}</div>
                  <Meta className="muted small"><span>{bytes(current.size)}</span><span>{ago(current.modified)}</span></Meta>
                </div>
                <div className="row">
                  <ShareMenu path={current.path} title={current.name} />
                  <button className="btn ghost icon-btn danger" title="Delete" onClick={async () => {
                    try { await api.deleteVideo(current.path); setPlaying(null); load(); } catch (e) { toast(errText(e), "error"); }
                  }}><Icon name="trash" /></button>
                </div>
              </div>
            </div>
          )}
          <div className="video-list">
            {videos.map((v) => (
              <button key={v.path} className={`video-item ${v.path === playing ? "active" : ""}`} onClick={() => setPlaying(v.path)}>
                <Icon name="film" size={15} />
                <span className="video-name">{v.name}</span>
                <span className="muted small">{bytes(v.size)}</span>
              </button>
            ))}
          </div>
        </div>
      )}
    </div>
  );
}
