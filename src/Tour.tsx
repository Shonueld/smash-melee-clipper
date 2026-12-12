import { useEffect, useLayoutEffect, useState } from "react";
import { Icon } from "./ui";

const STEPS: { target: string; title: string; text: string }[] = [
  { target: "library", title: "Your clips", text: "Clips land here when a game ends, and the MP4 renders in the background. Big combos you didn't clip show up at the top as suggestions." },
  { target: "games", title: "Missed the button?", text: "Games lists everything you played today. Scrub through any of them and clip whatever you want." },
  { target: "film", title: "Combo videos", text: "Select a few clips in the library and join them into one video." },
  { target: "listen", title: "Always listening", text: "This shows your clip buttons. Closing the window keeps the app running in the tray, using almost nothing." },
  { target: "settings", title: "Make it yours", text: "Add combo and conversion buttons, filters, video quality and Discord sharing here. You can run setup again from Settings too." },
];

/** A few pointers for first-time users, shown once after setup. */
export function Tour({ onDone }: { onDone: () => void }) {
  const [i, setI] = useState(0);
  const [rect, setRect] = useState<DOMRect | null>(null);
  const step = STEPS[i];

  useLayoutEffect(() => {
    const measure = () => setRect(document.querySelector(`[data-tour="${step.target}"]`)?.getBoundingClientRect() ?? null);
    measure();
    window.addEventListener("resize", measure);
    return () => window.removeEventListener("resize", measure);
  }, [step.target]);

  useEffect(() => {
    const on = (e: KeyboardEvent) => {
      if (e.key === "Escape") onDone();
      if (e.key === "ArrowRight" || e.key === "Enter") (i < STEPS.length - 1 ? setI(i + 1) : onDone());
      if (e.key === "ArrowLeft" && i > 0) setI(i - 1);
    };
    window.addEventListener("keydown", on);
    return () => window.removeEventListener("keydown", on);
  }, [i, onDone]);

  const pad = 4;
  const top = rect ? Math.min(Math.max(12, rect.top + rect.height / 2 - 70), window.innerHeight - 190) : 120;
  return (
    <div className="tour" role="dialog" aria-label="Quick tour">
      {rect && (
        <div className="tour-spot" style={{ left: rect.left - pad, top: rect.top - pad, width: rect.width + pad * 2, height: rect.height + pad * 2 }} />
      )}
      <div className="tour-card" style={{ left: rect ? rect.right + 20 : 240, top }}>
        <div className="tour-head">
          <strong>{step.title}</strong>
          <button className="btn ghost icon-btn small" aria-label="Close the tour" onClick={onDone}><Icon name="x" size={12} /></button>
        </div>
        <p>{step.text}</p>
        <div className="tour-foot">
          <span className="muted small">{i + 1} of {STEPS.length}</span>
          <div className="row">
            {i > 0 && <button className="btn ghost small" onClick={() => setI(i - 1)}>Back</button>}
            <button className="btn primary small" onClick={() => (i < STEPS.length - 1 ? setI(i + 1) : onDone())}>{i < STEPS.length - 1 ? "Next" : "Got it"}</button>
          </div>
        </div>
      </div>
    </div>
  );
}
