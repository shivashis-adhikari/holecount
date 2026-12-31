import { ChevronDown, Copy, Download, Search } from "lucide-react";
import { Fragment, useEffect, useMemo, useState } from "react";
import { type Filter, type Project, type Question, type Spec, type Table, call, reveal, saveAs, useAsk } from "./api";
import { Menu } from "./report";
import { Dialog, useTry } from "./ui";
import { count, percent, problem } from "./words";

const CLOSED = ["single", "scale", "multi", "number"];

export function Tables({ p, spec, onSpec, again }: { p: Project; spec: Spec | null; onSpec: (s: Spec) => void; again: number }) {
  const attempt = useTry();
  const [all] = useAsk<Question[]>("questions", {}, [again, p.survey?.included, p.weighting]);
  const [find, setFind] = useState("");
  const [asking, setAsking] = useState(false);
  const [calc, setCalc] = useState(false);
  const [pair, setPair] = useState(false);
  const list = useMemo(() => all?.filter((q) => CLOSED.includes(q.kind)) ?? [], [all]);
  useEffect(() => { if (!spec && list.length) { const q = list.find((x) => !x.about && !x.codes.some((c) => c.n > x.base * 0.95)) ?? list[0]; onSpec({ question: q.id, banner: p.cut.slice(0, 3), filter: [], grid: false }); } }, [list, spec, onSpec, p.cut]);
  if (!p.survey) return <Empty title="Tables" text="Add a survey file to make tables." />;
  const f = find.trim().toLowerCase();
  const coded = p.texts.filter((t) => t.coded && !t.interviews && (!f || `themes ${t.title} ${t.id}`.toLowerCase().includes(f)));
  const on = list.filter((q) => !f || `${q.id} ${q.text} ${q.item ?? ""}`.toLowerCase().includes(f));
  const pick = (id: string, grid = false) => onSpec({ question: id, banner: spec?.banner ?? p.cut.slice(0, 3), filter: spec?.filter ?? [], grid });
  const ask = async () => { setAsking(true); const s = await attempt(() => call<Spec>("ask", { question: find })); setAsking(false); if (s) { onSpec({ ...s, grid: s.grid ?? false }); setFind(""); } };
  return <>
    <header className="top" data-tauri-drag-region><h2>Tables</h2><div className="row"><Menu label={<>Test<ChevronDown size={14} /></>} plain items={[["Do two answers go together?", () => setPair(true)], ["Is one share higher?", () => setCalc(true)]]} /><button onClick={() => void attempt(async () => { const path = await saveAs(`${p.name} tables.xlsx`); if (path) { await call("export", { kind: "tables", path }); reveal(path); } })}><Download size={15} />Excel, all tables</button></div></header>
    <div className="split">
      <div className="side">
        <form onSubmit={(e) => { e.preventDefault(); if (find.trim() && p.ready) void ask(); }} className="ask"><Search size={15} /><input type="search" value={find} onChange={(e) => setFind(e.target.value)} aria-label="Find a question or ask for a table" placeholder={p.ready ? "Find, or ask for a table" : "Find a question"} />{find.trim() && p.ready && <button type="submit" disabled={asking}>{asking ? "Asking" : "Ask"}</button>}</form>
        <ul className="pick">
          {coded.map((t) => <li key={t.id}><button aria-current={spec?.question === `themes:${t.id}`} onClick={() => pick(`themes:${t.id}`)}>Themes: {t.title}</button></li>)}
          {on.map((q, i) => <Fragment key={q.id}>
            {q.grid && q.grid !== on[i - 1]?.grid && <li><button className="grid" aria-current={spec?.grid && list.find((x) => x.id === spec.question)?.grid === q.grid} onClick={() => pick(q.id, true)}>{q.grid}</button></li>}
            <li><button className={q.grid ? "in" : ""} aria-current={!spec?.grid && spec?.question === q.id} onClick={() => pick(q.id)}>{q.item ?? q.text}</button></li>
          </Fragment>)}
        </ul>
        {f && !on.length && <p className="faint pad">No question has those words.{p.ready && " Press Enter to ask for a table."}</p>}
      </div>
      {spec && <One spec={spec} onSpec={onSpec} all={list} again={`${again}${p.survey.included}${JSON.stringify(p.weighting)}`} />}
    </div>
    {pair && <Pair all={list} onClose={() => setPair(false)} />}
    {calc && <Calc onClose={() => setCalc(false)} />}
  </>;
}

function One({ spec, onSpec, all, again }: { spec: Spec; onSpec: (s: Spec) => void; all: Question[]; again: string }) {
  const attempt = useTry();
  const [t, , wrong] = useAsk<Table>("table", { spec }, [spec, again]);
  const [copied, setCopied] = useState(false);
  const name = (id: string) => all.find((q) => q.id === id)?.text ?? id;
  const groups: { id: string | null; span: number }[] = [];
  t?.columns.forEach((c) => { const g = groups[groups.length - 1]; if (g && g.id === c.question) g.span++; else groups.push({ id: c.question, span: 1 }); });
  const show = (r: Table["rows"][number], v: number | null) => (v === null ? "–" : r.kind === "nps" ? (v > 0 ? "+" : "") + Math.round(v) : ["mean", "deviation", "median"].includes(r.kind) ? v.toFixed(2) : percent(v));
  const copy = () => attempt(async () => {
    if (!t) return;
    const rows = [[t.title, ...t.columns.map((c) => c.label)], ["Base", ...t.columns.map((c) => String(c.n))], ...t.rows.map((r) => [r.label, ...r.cells.map((c) => show(r, c.value) + (c.higher ? ` ${c.higher}` : ""))])];
    const clean = (s: string) => s.replace(/[&<>]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;" })[c]!);
    const html = `<table>${rows.map((r) => `<tr>${r.map((c) => `<td>${clean(c)}</td>`).join("")}</tr>`).join("")}</table>`;
    await navigator.clipboard.write([new ClipboardItem({ "text/plain": new Blob([rows.map((r) => r.map((c) => c.replace(/\s+/g, " ")).join("\t")).join("\n")], { type: "text/plain" }), "text/html": new Blob([html], { type: "text/html" }) })]);
    setCopied(true); setTimeout(() => setCopied(false), 1500);
  });
  const free = all.filter((q) => q.kind !== "number" && !spec.banner.includes(q.id) && q.id !== spec.question && q.codes.length <= 15);
  const weak = t?.columns.some((c, i) => i > 0 && c.n < 30);
  return <div className="table">
    <div className="controls">
      {spec.banner.map((b) => <button key={b} className="chip" onClick={() => onSpec({ ...spec, banner: spec.banner.filter((x) => x !== b) })} aria-label={`Remove ${name(b)}`}>{name(b).slice(0, 40)} ×</button>)}
      {spec.banner.length < 6 && <select value="" aria-label="Split by" onChange={(e) => onSpec({ ...spec, banner: [...spec.banner, e.target.value] })}><option value="" disabled>Split by</option>{[...free.filter((q) => q.about), ...free.filter((q) => !q.about)].map((q) => <option key={q.id} value={q.id}>{(q.item ? `${q.text}: ${q.item}` : q.text).slice(0, 110)}</option>)}</select>}
      {spec.filter.map((x, i) => <button key={i} className="chip" onClick={() => onSpec({ ...spec, filter: spec.filter.filter((_, k) => k !== i) })}>Only {x.codes.map((k) => all.find((q) => q.id === x.question)?.codes[k]?.label).join(" or ")} ×</button>)}
      <Only all={all} onAdd={(x) => onSpec({ ...spec, filter: [...spec.filter, x] })} />
      <button className="icon" onClick={() => void copy()} aria-label="Copy table" title="Copy table"><Copy size={15} /></button>{copied && <span className="faint">Copied</span>}
    </div>
    {wrong && <p className="pad">{problem(wrong)}</p>}
    {t && <div className="scroll"><table className="cross">
      <caption>{t.title}{t.item && <span>{t.item}</span>}</caption>
      <thead>
        {groups.length > 1 && <tr><th />{groups.map((g, i) => <th key={i} colSpan={g.span} className="over">{g.id && name(g.id)}</th>)}</tr>}
        <tr><th />{t.columns.map((c, i) => <th key={i} title={c.label}><span>{c.label}</span></th>)}</tr>
        <tr className="letters"><th />{t.columns.map((c, i) => <th key={i}>{c.letter}</th>)}</tr>
      </thead>
      <tbody>
        <tr className="base"><th>Base</th>{t.columns.map((c, i) => <td key={i} className={i && c.n < 30 ? "low" : ""}>{count(c.n)}</td>)}</tr>
        {t.weighted && <tr className="base"><th>Effective base</th>{t.columns.map((c, i) => <td key={i}>{count(Math.round(c.effective))}</td>)}</tr>}
        {t.rows.map((r, i) => <tr key={i} className={r.kind}><th>{r.label}</th>{r.cells.map((c, k) => <td key={k} title={`${r.label}, ${t.columns[k].label}: ${count(c.count)} people`}>{show(r, c.value)}<sup>{c.higher}</sup></td>)}</tr>)}
      </tbody>
    </table></div>}
    {t && t.columns.length > 1 && <p className="note">A letter means higher than that column: capital at 95%, small at 90%.{weak && " Columns under 30 people are not tested."}</p>}
  </div>;
}

function Only({ all, onAdd }: { all: Question[]; onAdd: (f: Filter) => void }) {
  const [open, setOpen] = useState(false);
  const [id, setId] = useState("");
  const [codes, setCodes] = useState<number[]>([]);
  const q = all.find((x) => x.id === id);
  return <>
    <button className="chip new" onClick={() => setOpen(true)}>Filter</button>
    {open && <Dialog title="Count only" onClose={() => { setOpen(false); setId(""); setCodes([]); }}><div className="fields">
      <label>Question<select value={id} onChange={(e) => { setId(e.target.value); setCodes([]); }}><option value="" disabled>Choose</option>{all.filter((x) => x.kind !== "number").map((x) => <option key={x.id} value={x.id}>{(x.item ? `${x.text}: ${x.item}` : x.text).slice(0, 100)}</option>)}</select></label>
      {q && <ul className="ticks">{q.codes.map((c, k) => c.part !== "missing" && <li key={k}><label><input type="checkbox" checked={codes.includes(k)} onChange={(e) => setCodes(e.target.checked ? [...codes, k] : codes.filter((x) => x !== k))} /><span>{c.label}</span></label><span>{count(c.n)}</span></li>)}</ul>}
      <div className="buttons"><button className="main" disabled={!codes.length} onClick={() => { onAdd({ question: id, codes }); setOpen(false); setId(""); setCodes([]); }}>Apply</button></div>
    </div></Dialog>}
  </>;
}

/** Whether people who score high on one question score high on another. */
function Pair({ all, onClose }: { all: Question[]; onClose: () => void }) {
  const on = all.filter((q) => q.kind === "scale" || q.kind === "number");
  const [a, setA] = useState("");
  const [b, setB] = useState("");
  const name = (q: Question) => (q.item ? `${q.text}: ${q.item}` : q.text).slice(0, 110);
  const pick = (label: string, v: string, set: (v: string) => void, not: string) => <label>{label}<select value={v} onChange={(e) => set(e.target.value)}><option value="" disabled>Choose</option>{on.filter((q) => q.id !== not).map((q) => <option key={q.id} value={q.id}>{name(q)}</option>)}</select></label>;
  return <Dialog title="Do two answers go together?" onClose={onClose}><div className="fields">{pick("First", a, setA, b)}{pick("Second", b, setB, a)}{a && b && <Together a={a} b={b} />}</div></Dialog>;
}
function Together({ a, b }: { a: string; b: string }) {
  const [r, , wrong] = useAsk<{ r: number; p: number; n: number }>("relate", { a, b }, [a, b]);
  if (wrong) return <p>{problem(wrong)}</p>;
  if (!r) return null;
  const size = Math.abs(r.r);
  return <p role="status"><b>{r.n < 10 || r.p >= 0.05 ? "No link shown." : `${size >= 0.5 ? "Strongly" : size >= 0.3 ? "Clearly" : "Weakly"} linked: when one goes up, the other goes ${r.r > 0 ? "up" : "down"}.`}</b> <span className="faint">Spearman {r.r.toFixed(2)}, p {r.p < 0.001 ? "< 0.001" : `= ${r.p.toFixed(3)}`}, {count(r.n)} people. A link isn't a cause.</span></p>;
}

function Calc({ onClose }: { onClose: () => void }) {
  const [v, set] = useState({ p1: "62", n1: "300", p2: "54", n2: "300" });
  const n = (k: keyof typeof v) => Number(v[k].replace(",", "."));
  const [r, , wrong] = useAsk<{ p: number; small: boolean }>("significance", { p1: n("p1") / 100, n1: n("n1"), p2: n("p2") / 100, n2: n("n2") }, [v.p1, v.n1, v.p2, v.n2]);
  const field = (k: keyof typeof v, label: string) => <label>{label}<input inputMode="decimal" value={v[k]} onChange={(e) => set({ ...v, [k]: e.target.value })} /></label>;
  return <Dialog title="Is one share higher?" onClose={onClose}><div className="fields calc">
    <div className="pair">{field("p1", "Share A, %")}{field("n1", "People in A")}</div><div className="pair">{field("p2", "Share B, %")}{field("n2", "People in B")}</div>
    <p role="status">{wrong || !r ? "Enter shares from 0 to 100 and at least 2 people." : <><b>{r.p < 0.05 ? "Different" : "Not shown to be different"}</b> at the 95% level (p {r.p < 0.001 ? "< 0.001" : `= ${r.p.toFixed(3)}`}).{r.small && " Under 30 people in a group, so don't rely on it."}</>}</p>
  </div></Dialog>;
}

export function Empty({ title, text }: { title: string; text: string }) { return <><header className="top" data-tauri-drag-region><h2>{title}</h2></header><p className="empty">{text}</p></>; }
