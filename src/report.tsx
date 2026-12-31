import { Download, MoreHorizontal } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { type Claim, type Project, type Report, type Spec, call, reveal, saveAs, useAsk } from "./api";
import { PlayButton } from "./sound";
import { Empty } from "./tables";
import { Chart, Dialog, Editable, useTry } from "./ui";
import { BESIDE, TURNED, day } from "./words";

const SAVE: [string, string, string][] = [["word", "Word report", "docx"], ["slides", "PowerPoint slides", "pptx"], ["tables", "Excel tables", "xlsx"], ["sav", "Data for SPSS", "sav"], ["csv", "Data as CSV", "csv"]];
interface Props { p: Project; running: boolean; onTable: (s: Spec) => void; onSource: (id: string) => void; onRun: (rewrite: boolean) => Promise<void>; again: number }

export function ReportView({ p, running, onTable, onSource, onRun, again }: Props) {
  const attempt = useTry();
  const [r, refresh] = useAsk<Report | null>("report", {}, [again, p.report?.made]);
  const [adding, setAdding] = useState<number | null>(null);
  const act = (a: object) => attempt(async () => { await call("claim", a); await refresh(); });
  if (r === undefined) return null;
  if (!r) return <Empty title="Report" text="Not written yet. Ask for it in the chat." />;
  const save = (kind: string, end: string) => attempt(async () => { const path = await saveAs(`${p.name}.${end}`); if (path) { await call("export", { kind, path }); reveal(path); } });
  const old = r.sections.some((s) => s.claims.some((c) => c.changed));
  const loose = r.sections.some((s) => s.claims.some((c) => c.unchecked));
  return <>
    <header className="top" data-tauri-drag-region><h2>Report</h2><div className="row">
      <button disabled={running} onClick={() => void onRun(true)}>Write again</button>
      <Menu label={<><Download size={15} />Save</>} main items={SAVE.filter(([k]) => p.survey || k === "word" || k === "slides").map(([k, name, end]) => [name, () => void save(k, end)])} />
    </div></header>
    <article className="report">
      {old && <p className="warn">The data has changed since this was written. Findings marked with a bar no longer match it.</p>}
      {loose && <p className="warn">Nobody has checked how the themes were marked. <button className="link" onClick={() => onSource((p.texts.find((t) => t.coded && !t.interviews && t.said < 30) ?? p.texts.find((t) => t.coded && t.said < 30) ?? p.texts.find((t) => t.coded))?.id ?? "")}>Check a sample</button></p>}
      <h1>{r.title}</h1>
      {r.summary.length > 0 && <section className="lead"><h2>Summary</h2><ul>{r.summary.map((c) => <li key={c.id}>{c.text}</li>)}</ul></section>}
      {r.sections.map((s, i) => <section key={i}>
        <h2>{s.aim}</h2>
        {!s.claims.length && <p className="faint">The data does not answer this.</p>}
        {s.claims.map((c) => <Finding key={c.id} c={c} running={running} act={act} onTable={onTable} onSource={onSource} />)}
        {s.beside && <p className="beside">{BESIDE[s.beside]}</p>}
        {(s.reading || s.claims.length > 0) && <p className="reading"><b>Our reading</b>{running ? <span>{s.reading}</span> : <Editable value={s.reading} area label="Our reading" empty="Add what you make of it" onSave={(text) => void act({ do: "reading", section: i, text })} />}</p>}
        <button className="plain" disabled={running} onClick={() => setAdding(i)}>Add a finding</button>
      </section>)}
      <section className="method"><h2>How this was done</h2>{r.method.map((m, i) => <p key={i}>{m}</p>)}<p className="faint">Written {day(r.made)}{r.model && ` with ${r.model}`}</p></section>
    </article>
    {adding !== null && <AddFact onClose={() => setAdding(null)} onAdd={async (fact) => { await act({ do: "add", section: adding, fact }); setAdding(null); }} />}
  </>;
}

function Finding({ c, running, act, onTable, onSource }: { c: Claim; running: boolean; act: (a: object) => Promise<unknown>; onTable: (s: Spec) => void; onSource: (id: string) => void }) {
  const [open, setOpen] = useState(false);
  const f = c.facts.find((x) => x.chart && x.chart.bars.length > 1);
  return <div className={`finding ${c.changed ? "changed" : ""}`}>
    <div className="line">
      {running ? <span className="claim">{c.text}</span> : <Editable value={c.text} area label="Finding" className="claim" onSave={(text) => void (text ? act({ do: "reword", id: c.id, text }) : undefined)} />}
      <Menu label={<MoreHorizontal size={16} />} name="Finding" items={[[c.lead ? "Take out of the summary" : "Put in the summary", () => void act({ do: "lead", id: c.id })], ...(c.by !== "code" && c.facts.length ? [["Use the computed sentence", () => void act({ do: "plain", id: c.id })] as [string, () => void]] : []), ["Remove", () => void act({ do: "drop", id: c.id })]]} disabled={running} />
    </div>
    {c.odd.length > 0 && <p className="warn">{c.odd.join(", ")} {c.odd.length > 1 ? "aren't" : "isn't"} in the data behind this finding.</p>}
    {f?.chart && <Chart chart={f.chart} />}
    {c.quotes.map((q) => <blockquote key={q.source + q.unit}><p>“{q.text}”</p>{q.english && <p className="faint">{q.english}</p>}<footer>{q.clip && <PlayButton clip={q.clip} />}{q.speaker}{!running && <button className="link" onClick={() => void act({ do: "unquote", id: c.id, unit: q.unit, source: q.source })}>Remove</button>}</footer></blockquote>)}
    {(c.facts.length > 0 || c.turned) && <button className="link proof" aria-expanded={open} onClick={() => setOpen(!open)}>Evidence</button>}
    {open && <ul className="evidence">
      {c.turned && <li className="faint">{TURNED[c.turned]} The computed sentence is used instead.</li>}
      {c.facts.map((x) => <li key={x.id}>{x.text}{x.p !== null && <span className="faint"> p {x.p < 0.001 ? "< 0.001" : `= ${x.p.toFixed(3)}`}</span>} {x.spec && <button className="link" onClick={() => onTable({ ...x.spec!, banner: x.spec!.banner ?? [], filter: x.spec!.filter ?? [], grid: x.spec!.grid ?? false })}>Table</button>} {x.source && <button className="link" onClick={() => onSource(x.source!)}>Text</button>}</li>)}
    </ul>}
  </div>;
}

function AddFact({ onAdd, onClose }: { onAdd: (id: string) => Promise<void>; onClose: () => void }) {
  const [all] = useAsk<{ id: string; text: string; values: Record<string, { shown: string }> }[]>("facts", {}, []);
  const [find, setFind] = useState("");
  const said = (f: { text: string; values: Record<string, { shown: string }> }) => f.text.replace(/\{([a-z])\}/g, (_, k) => f.values[k]?.shown ?? "");
  const words = find.toLowerCase().split(/\s+/).filter(Boolean);
  const on = all?.filter((f) => { const t = f.text.toLowerCase(); return words.every((w) => t.includes(w)); }) ?? [];
  return <Dialog title="Add a finding" wide onClose={onClose}><input type="search" autoFocus placeholder="Find" aria-label="Find a computed finding" value={find} onChange={(e) => setFind(e.target.value)} /><ul className="found">{on.slice(0, 80).map((f) => <li key={f.id}><button onClick={() => void onAdd(f.id)}>{said(f)}</button></li>)}</ul></Dialog>;
}

export function Menu({ label, name, items, main, plain, disabled }: { label: React.ReactNode; name?: string; items: [string, () => void][]; main?: boolean; plain?: boolean; disabled?: boolean }) {
  const [open, setOpen] = useState(false);
  const ref = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (!open) return;
    ref.current?.querySelector<HTMLButtonElement>("[role=menuitem]")?.focus();
    const out = (e: Event) => { if (e instanceof KeyboardEvent ? e.key === "Escape" : !ref.current?.contains(e.target as Node)) setOpen(false); };
    window.addEventListener("mousedown", out); window.addEventListener("keydown", out);
    return () => { window.removeEventListener("mousedown", out); window.removeEventListener("keydown", out); };
  }, [open]);
  const move = (e: React.KeyboardEvent) => { if (e.key !== "ArrowDown" && e.key !== "ArrowUp") return; e.preventDefault(); const all = [...ref.current!.querySelectorAll<HTMLButtonElement>("[role=menuitem]")]; const i = all.indexOf(document.activeElement as HTMLButtonElement); all[(i + (e.key === "ArrowDown" ? 1 : all.length - 1)) % all.length]?.focus(); };
  return <div className="menu" ref={ref} onKeyDown={move}>
    <button className={main ? "main" : plain ? "" : "icon"} aria-haspopup="menu" aria-expanded={open} aria-label={name} disabled={disabled} onClick={() => setOpen(!open)}>{label}</button>
    {open && <div role="menu">{items.map(([text, go]) => <button key={text} role="menuitem" onClick={() => { setOpen(false); go(); }}>{text}</button>)}</div>}
  </div>;
}
