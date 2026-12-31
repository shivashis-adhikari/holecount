import { AudioLines, FileSpreadsheet, FileText, Plus, X } from "lucide-react";
import { useEffect, useMemo, useState } from "react";
import { type Kind, type Part, type Project, type Question, type Weighting, call, pickFiles, useAsk } from "./api";
import { Dialog, Editable, Tabs, useTry } from "./ui";
import { FAULT, KIND, count, long, percent, plural } from "./words";

type Tab = "files" | "questions" | "checks" | "weighting" | "study";
interface Props { p: Project; running: boolean; onAdd: (paths: string[]) => Promise<void>; onChange: () => Promise<void>; again: number }

export function Data(props: Props) {
  const [tab, setTab] = useState<Tab>("files");
  const { p } = props;
  const list: [Tab, string][] = [["files", "Files"], ...(p.survey ? [["questions", "Questions"], ["checks", p.flagged ? `Cleaning (${p.flagged})` : "Cleaning"], ["weighting", "Weights"]] as [Tab, string][] : []), ["study", "About"]];
  return <>
    <header className="top" data-tauri-drag-region><h2>Files</h2><Tabs list={list} at={tab} onPick={setTab} /></header>
    {tab === "files" && <Files {...props} />}
    {tab === "questions" && <Questions {...props} />}
    {tab === "checks" && <Checks {...props} />}
    {tab === "weighting" && <Weights {...props} />}
    {tab === "study" && <Study {...props} />}
  </>;
}

function Files({ p, running, onAdd, onChange }: Props) {
  const attempt = useTry();
  const [aim, setAim] = useState("");
  const act = (method: string, args: object) => attempt(async () => { await call(method, args); await onChange(); });
  const aims = (list: string[]) => act("aims", { aims: list });
  return <div className="page">
    <section>
      <h3>Files<button className="plain" disabled={running} onClick={() => void pickFiles().then(onAdd)}><Plus size={15} />Add</button></h3>
      <ul className="files">
        {p.survey && <li><FileSpreadsheet size={17} strokeWidth={1.5} /><b>{p.survey.name}</b><span className="two">{plural(p.survey.included, "person", "people")}, {plural(p.survey.questions, "question")}</span><button className="icon" aria-label={`Remove ${p.survey.name}`} disabled={running} onClick={() => void act("remove", { id: p.survey!.id })}><X size={15} /></button></li>}
        {p.docs.map((d) => <li key={d.id}>{d.kind === "audio" ? <AudioLines size={17} strokeWidth={1.5} /> : <FileText size={17} strokeWidth={1.5} />}<b>{d.name}</b><span>{d.kind === "brief" ? plural(d.words, "word") : d.kind === "audio" ? long(d.secs) : plural(d.passages, "passage")}</span>
          {d.kind === "brief" ? <span /> : <input className="group" aria-label={`Group of ${d.name}`} placeholder="Group" list="groups" key={d.group} defaultValue={d.group} disabled={running} onBlur={(e) => { if (e.target.value.trim() !== d.group) void act("group", { id: d.id, group: e.target.value }); }} onKeyDown={(e) => { if (e.key === "Enter") e.currentTarget.blur(); }} />}
          {d.kind === "audio" ? <span>Recording</span> : <select aria-label={`What ${d.name} is`} value={d.kind} disabled={running} onChange={(e) => void act("kind", { id: d.id, kind: e.target.value })}><option value="interview">Interview</option><option value="brief">Brief</option></select>}
          <button className="icon" aria-label={`Remove ${d.name}`} disabled={running} onClick={() => void act("remove", { id: d.id })}><X size={15} /></button></li>)}
      </ul>
      <datalist id="groups">{[...new Set(p.docs.map((d) => d.group).filter(Boolean))].map((g) => <option key={g} value={g} />)}</datalist>
    </section>
    <section>
      <h3>What you want to find out</h3>
      <ol className="aims">
        {p.aims.map((a, i) => <li key={i + a}>{running ? <span>{a}</span> : <Editable value={a} label="Research question" area onSave={(v) => void aims(v ? p.aims.map((x, k) => (k === i ? v : x)) : p.aims.filter((_, k) => k !== i))} />}<button className="icon" aria-label="Remove" disabled={running} onClick={() => void aims(p.aims.filter((_, k) => k !== i))}><X size={14} /></button></li>)}
      </ol>
      <form className="row" onSubmit={(e) => { e.preventDefault(); if (aim.trim()) { void aims([...p.aims, aim]); setAim(""); } }}><input value={aim} onChange={(e) => setAim(e.target.value)} aria-label="New research question" placeholder={p.aims.length ? "Add a question" : p.brief ? "Read from the brief when themes are found" : "Why do people skip the health post?"} disabled={running} /><button disabled={!aim.trim() || running}>Add</button></form>
    </section>
    {p.texts.length > 0 && <section>
      <h3>Text to look for themes in</h3>
      <ul className="ticks">{p.texts.map((t) => <li key={t.id}><label><input type="checkbox" checked={t.on} disabled={running} onChange={(e) => void act("use", { text: t.id, on: e.target.checked })} /><span>{t.title}</span></label><span>{plural(t.units, t.interviews ? "passage" : "answer")}</span></li>)}</ul>
    </section>}
    {p.survey && <Cuts p={p} running={running} onSave={(questions) => act("cut", { questions })} />}
  </div>;
}

function Cuts({ p, running, onSave }: { p: Project; running: boolean; onSave: (q: string[]) => void }) {
  const [all] = useAsk<Question[]>("questions", {}, [p.survey?.name]);
  const on = p.cut.map((id) => all?.find((q) => q.id === id)).filter((q) => !!q);
  const rest = all?.filter((q) => ["single", "scale", "multi"].includes(q.kind) && !p.cut.includes(q.id) && q.codes.length <= 12) ?? [];
  return <section>
    <h3>Groups to compare</h3>
    <ul className="chips">{on.map((q) => <li key={q.id}>{q.text}<button className="icon" disabled={running} aria-label={`Remove ${q.text}`} onClick={() => onSave(p.cut.filter((c) => c !== q.id))}><X size={13} /></button></li>)}
      {p.cut.length < 8 && <li className="new"><select value="" disabled={running} aria-label="Add a group" onChange={(e) => onSave([...p.cut, e.target.value])}><option value="" disabled>Add</option>{[...rest.filter((q) => q.about), ...rest.filter((q) => !q.about)].map((q) => <option key={q.id} value={q.id}>{(q.item ? `${q.text}: ${q.item}` : q.text).slice(0, 110)}</option>)}</select></li>}
    </ul>
  </section>;
}

function Questions({ p, running, onChange, again }: Props) {
  const [all, refresh] = useAsk<Question[]>("questions", {}, [again]);
  const [find, setFind] = useState("");
  const [at, setAt] = useState<string | null>(null);
  const on = useMemo(() => { const f = find.toLowerCase(); return all?.filter((q) => !f || `${q.id} ${q.text} ${q.item ?? ""}`.toLowerCase().includes(f)) ?? []; }, [all, find]);
  const q = all?.find((x) => x.id === at);
  return <div className="page">
    <input type="search" className="find" placeholder="Find a question" value={find} onChange={(e) => setFind(e.target.value)} aria-label="Find a question" />
    <table className="list slim">
      <thead><tr><th>Name</th><th>Question</th><th>Type</th><th className="n">Answered</th></tr></thead>
      <tbody>{on.slice(0, 600).map((x) => <tr key={x.id}><td className="code">{x.id}</td><td><button onClick={() => setAt(x.id)}>{x.item ? <>{x.item} <span className="faint">{x.text}</span></> : x.text}</button></td><td>{KIND[x.kind]}{x.about && <span className="faint">, about the person</span>}</td><td className="n">{count(x.base)}</td></tr>)}</tbody>
    </table>
    {q && <One key={q.id} q={q} n={p.survey!.included} locked={running} onClose={() => setAt(null)} onSaved={async () => { await refresh(); await onChange(); }} />}
  </div>;
}
function One({ q, n, locked, onClose, onSaved }: { q: Question; n: number; locked: boolean; onClose: () => void; onSaved: () => Promise<void> }) {
  const attempt = useTry();
  const [label, setLabel] = useState(q.item ?? q.text);
  const [kind, setKind] = useState<Kind>(q.kind);
  const [about, setAbout] = useState(q.about);
  const [reversed, setReversed] = useState(q.reversed);
  const [codes, setCodes] = useState(q.codes.map((c) => ({ label: c.label, part: c.part })));
  const save = () => attempt(async () => { await call("question", { id: q.id, label, kind, about, reversed, codes }); await onSaved(); onClose(); });
  return <Dialog title={q.id} wide onClose={onClose}>
    <div className="fields">
      {q.item && <p className="faint">{q.text}</p>}
      <label>{q.item ? "Item" : "Question"}<textarea rows={2} value={label} onChange={(e) => setLabel(e.target.value)} /></label>
      <div className="row"><label>Type<select value={kind} onChange={(e) => setKind(e.target.value as Kind)}>{Object.entries(KIND).map(([k, v]) => <option key={k} value={k}>{v}</option>)}</select></label>
        <label className="tick"><input type="checkbox" checked={about} onChange={(e) => setAbout(e.target.checked)} />About the person</label>
        {kind === "scale" && <label className="tick"><input type="checkbox" checked={reversed} onChange={(e) => setReversed(e.target.checked)} />First answer is the best</label>}</div>
      {codes.length > 0 && <table className="list slim"><thead><tr><th>Answer</th><th>Counts as</th><th className="n">People</th></tr></thead><tbody>{codes.slice(0, 200).map((c, i) => <tr key={i}>
        <td><input value={c.label} aria-label={`Answer ${i + 1}`} onChange={(e) => setCodes(codes.map((x, k) => (k === i ? { ...x, label: e.target.value } : x)))} /></td>
        <td><select value={c.part} aria-label={`What ${c.label} counts as`} onChange={(e) => setCodes(codes.map((x, k) => (k === i ? { ...x, part: e.target.value as Part } : x)))}><option value="answer">Answer</option><option value="aside">Don't know</option><option value="missing">Not answered</option></select></td>
        <td className="n">{count(q.codes[i].n)}</td></tr>)}</tbody></table>}
      <p className="faint">{count(q.base)} of {count(n)} answered</p>
      <div className="buttons"><button onClick={onClose}>Cancel</button><button className="main" disabled={locked} onClick={() => void save()}>Save</button></div>
    </div>
  </Dialog>;
}

interface Quality { rows: number; out: number[]; report: { median_time: number | null; checks: string[] }; who: { row: number; id: string | null; flags: [string, string][]; suggested: boolean; out: boolean }[] }
function Checks({ running, onChange, again }: Props) {
  const attempt = useTry();
  const [v, refresh] = useAsk<Quality>("quality", {}, [again]);
  const [all, setAll] = useState(false);
  if (!v) return null;
  const set = (rows: number[], out: boolean) => attempt(async () => { await call("exclude", { rows, out }); await refresh(); await onChange(); });
  const sure = v.who.filter((w) => w.suggested);
  const shown = all ? v.who : v.who.filter((w) => w.suggested || w.out);
  return <div className="page">
    <p>{v.out.length ? `${plural(v.out.length, "person", "people")} of ${count(v.rows)} left out.` : `Nobody of ${count(v.rows)} is left out.`} <span className="faint">Checked: {v.report.checks.map((c) => FAULT[c].toLowerCase()).join(", ")}.</span></p>
    <div className="row">
      {sure.some((w) => !w.out) && <button disabled={running} onClick={() => void set(sure.map((w) => w.row), true)}>Leave out all {sure.length} suggested</button>}
      {v.out.length > 0 && <button disabled={running} onClick={() => void set(v.out, false)}>Bring everyone back</button>}
      {v.who.length > sure.length && <label className="tick"><input type="checkbox" checked={all} onChange={(e) => setAll(e.target.checked)} />Show {plural(v.who.length - sure.length, "weaker flag")}</label>}
    </div>
    {shown.length > 0 && <table className="list slim"><thead><tr><th>Row</th><th>Reason</th><th>Leave out</th></tr></thead><tbody>{shown.slice(0, 500).map((w) => <tr key={w.row}><td className="code">{w.row + 1}{w.id && w.id !== String(w.row + 1) && <span className="faint"> {w.id}</span>}</td><td>{w.flags.map(([f, d]) => <span className="why" key={f}>{FAULT[f]}{f === "copy" ? <span className="faint"> row {d}</span> : d && <span className="faint"> {d.length > 90 ? d.slice(0, 90) + "…" : d}</span>}</span>)}</td><td><input type="checkbox" aria-label={`Leave out row ${w.row + 1}`} disabled={running} checked={w.out} onChange={(e) => void set([w.row], e.target.checked)} /></td></tr>)}</tbody></table>}
  </div>;
}

function Weights({ p, running, onChange }: Props) {
  const attempt = useTry();
  const [all] = useAsk<Question[]>("questions", {}, [p.survey?.included]);
  const [draft, setDraft] = useState<Weighting>(p.weighting);
  const weightKey = JSON.stringify(p.weighting);
  useEffect(() => { setDraft(p.weighting); }, [weightKey]);
  const dirty = JSON.stringify(draft) !== weightKey;
  const targets = draft.by === "targets" ? draft.targets : [];
  const put = (t: typeof targets) => setDraft({ by: "targets", targets: t });
  const w = p.survey!.weighted;
  const can = all?.filter((q) => ["single", "scale"].includes(q.kind) && q.about && !targets.some((t) => t.question === q.id)) ?? [];
  const total = (t: (typeof targets)[number]) => t.shares.reduce((n, s) => n + s[1], 0);
  return <div className="page fields">
    <label>Weight by<select value={draft.by === "column" ? `c:${draft.column}` : draft.by} disabled={running} onChange={(e) => { const v = e.target.value; setDraft(v === "none" ? { by: "none" } : v === "targets" ? { by: "targets", targets: [] } : { by: "column", column: v.slice(2) }); }}>
      <option value="none">Nothing</option>{p.survey!.weight_columns.map((c) => <option key={c} value={`c:${c}`}>Column {c}</option>)}<option value="targets">Known shares</option></select></label>
    {targets.map((t, i) => { const q = all?.find((x) => x.id === t.question); if (!q) return null; const sum = total(t); return <fieldset key={t.question}><legend>{q.text}<button className="icon" aria-label={`Remove ${q.text}`} onClick={() => put(targets.filter((_, k) => k !== i))}><X size={14} /></button></legend>
      <table className="list slim"><thead><tr><th>Answer</th><th className="n">In the sample</th><th className="n">Should be, %</th></tr></thead><tbody>{t.shares.map(([k, x], j) => <tr key={k}><td>{q.codes[k].label}</td><td className="n">{percent(q.codes[k].n / Math.max(1, t.shares.reduce((n, s) => n + q.codes[s[0]].n, 0)))}</td><td className="n"><input type="number" min={0} max={100} step={0.1} value={+(x * 100).toFixed(2)} aria-label={`Share of ${q.codes[k].label}`} onChange={(e) => put(targets.map((y, m) => (m === i ? { ...y, shares: y.shares.map((s, n) => (n === j ? [s[0], Number(e.target.value) / 100] : s)) } : y)))} /></td></tr>)}</tbody></table>
      <p className={Math.abs(sum - 1) > 0.005 ? "bad" : "faint"}>Adds up to {(sum * 100).toFixed(1)}%</p></fieldset>; })}
    {draft.by === "targets" && can.length > 0 && <select value="" aria-label="Add a question" onChange={(e) => { const q = can.find((x) => x.id === e.target.value)!; const on = q.codes.map((c, k) => [k, c] as const).filter(([, c]) => c.part === "answer" && c.n > 0); const n = on.reduce((a, [, c]) => a + c.n, 0); put([...targets, { question: q.id, shares: on.map(([k, c]) => [k, c.n / n]) }]); }}><option value="" disabled>Add a question</option>{can.map((q) => <option key={q.id} value={q.id}>{q.text.slice(0, 100)}</option>)}</select>}
    <div className="buttons left"><button className="main" disabled={!dirty || running || (draft.by === "targets" && !targets.length)} onClick={() => void attempt(async () => { await call("weight", { weighting: draft }); await onChange(); })}>Apply</button></div>
    {w && !dirty && <dl className="facts"><div><dt>Effective sample</dt><dd>{count(Math.round(w.effective))} of {count(p.survey!.included)}</dd></div><div><dt>Lowest and highest weight</dt><dd>{w.low.toFixed(2)} and {w.high.toFixed(2)}</dd></div>{w.off !== null && w.off > 0.005 && <div><dt>Furthest from target</dt><dd className="bad">{percent(w.off)}. Weights are capped at 5.</dd></div>}</dl>}
  </div>;
}

const DETAILS: [string, string][] = [["sponsor", "Client"], ["conductor", "Carried out by"], ["population", "Population"], ["sample", "Sample source"], ["mode", "Mode"], ["dates", "Fieldwork dates"], ["languages", "Languages"]];
function Study({ p, running, onChange }: Props) {
  const attempt = useTry();
  const [d, setD] = useState(p.details);
  const detailKey = JSON.stringify(p.details);
  useEffect(() => { setD(p.details); }, [detailKey]);
  const save = (v: Record<string, string>) => attempt(async () => { await call("details", { details: v }); await onChange(); });
  return <div className="page fields narrow">
    {DETAILS.map(([k, name]) => <label key={k}>{name}<input value={d[k] ?? ""} disabled={running} onChange={(e) => setD({ ...d, [k]: e.target.value })} onBlur={() => void save(d)} /></label>)}
    <label>Names and terms<textarea rows={3} value={d.terms ?? ""} disabled={running} placeholder="Places, people and words that come up, so they get spelled right" onChange={(e) => setD({ ...d, terms: e.target.value })} onBlur={() => void save(d)} /></label>
    {p.survey && <label className="tick"><input type="checkbox" disabled={running} checked={d.random === "yes"} onChange={(e) => { const v = { ...d, random: e.target.checked ? "yes" : "" }; setD(v); void save(v); }} />Random sample</label>}
  </div>;
}
