import { X } from "lucide-react";
import { type ReactNode, createContext, useContext, useEffect, useRef, useState } from "react";
import type { Bars } from "./api";
import { percent, problem } from "./words";

/** Says one thing at the bottom of the window for a few seconds. */
export const Say = createContext<(text: string) => void>(() => {});
/** Runs something and says what went wrong if it does. */
export function useTry() {
  const say = useContext(Say);
  return async <T,>(work: () => Promise<T>): Promise<T | undefined> => { try { return await work(); } catch (e) { say(problem((e as Error).message)); return undefined; } };
}

export function Dialog({ title, wide, onClose, children }: { title: string; wide?: boolean; onClose: () => void; children: ReactNode }) {
  const ref = useRef<HTMLDialogElement>(null);
  useEffect(() => { ref.current?.showModal(); }, []);
  return (
    <dialog ref={ref} className={wide ? "wide" : ""} onClose={onClose} onMouseDown={(e) => { if (e.target === ref.current) ref.current?.close(); }} aria-label={title}>
      <header><h2>{title}</h2><button className="icon" aria-label="Close" onClick={() => ref.current?.close()}><X size={16} /></button></header>
      <div className="inside">{children}</div>
    </dialog>
  );
}

/** Text that turns into a field when clicked, saved on Enter or on leaving it. */
export function Editable({ value, onSave, area, label, className, empty }: { value: string; onSave: (v: string) => void; area?: boolean; label: string; className?: string; empty?: string }) {
  const [draft, set] = useState<string | null>(null);
  const done = useRef(false);
  if (draft === null) return <button className={`editable ${className ?? ""} ${value ? "" : "faint"}`} aria-label={`${label}: ${value || "empty"}. Edit`} onClick={() => { done.current = false; set(value); }}>{value || empty || label}</button>;
  const save = () => { if (done.current) return; done.current = true; if (draft.trim() !== value) onSave(draft.trim()); set(null); };
  const keys = (e: React.KeyboardEvent) => { if (e.key === "Escape") { e.stopPropagation(); done.current = true; set(null); } else if (e.key === "Enter" && !e.shiftKey) { e.preventDefault(); save(); } };
  const props = { value: draft, autoFocus: true, "aria-label": label, className: `editing ${className ?? ""}`, onBlur: save, onKeyDown: keys, onChange: (e: React.ChangeEvent<HTMLInputElement | HTMLTextAreaElement>) => set(e.target.value) };
  return area ? <textarea {...props} rows={Math.min(12, Math.ceil(draft.length / 70) + 1)} /> : <input {...props} />;
}

/** Bars from zero, each with its figure. The ones being talked about are dark. */
export function Chart({ chart }: { chart: Bars }) {
  const high = Math.max(0, ...chart.bars.map((b) => b.value));
  const least = Math.min(0, ...chart.bars.map((b) => b.value));
  const span = Math.max(high - least, chart.percent ? 0.01 : 1e-9);
  const any = chart.bars.some((b) => b.on);
  const zero = (-least / span) * 100;
  const show = (v: number) => (chart.percent ? percent(v) : Number.isInteger(v) ? String(v) : v.toFixed(1));
  return (
    <figure className="chart">
      <figcaption>{chart.title}</figcaption>
      <div role="table" aria-label={chart.title}>
        {chart.bars.map((b, i) => (
          <div role="row" key={i} className={any && !b.on ? "bar" : "bar on"} title={`${b.label}: ${show(b.value)}`}>
            <span role="cell" className="name">{b.label}</span>
            <span role="cell" className="track"><i style={{ marginLeft: `${b.value < 0 ? zero - (Math.abs(b.value) / span) * 100 : zero}%`, width: `${(Math.abs(b.value) / span) * 100}%` }} /><b>{show(b.value)}</b></span>
          </div>
        ))}
      </div>
      <small>Base: {chart.base.toLocaleString("en-GB")}</small>
    </figure>
  );
}

export function Tabs<T extends string>({ list, at, onPick }: { list: [T, string][]; at: T; onPick: (t: T) => void }) {
  return <nav className="tabs">{list.map(([id, name]) => <button key={id} aria-current={at === id ? "page" : undefined} onClick={() => onPick(id)}>{name}</button>)}</nav>;
}

/** Files that couldn't be added, each with the reason. */
export function Lost({ list, onClose }: { list: [string, string][]; onClose: () => void }) {
  return <div className="lost" role="alert"><button className="plain" onClick={onClose}>Close</button>{list.map(([name, why]) => <p key={name}><b>{name}</b> {problem(why)}</p>)}</div>;
}
