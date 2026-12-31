import { Download, MoreHorizontal, Plus, RotateCcw } from "lucide-react";
import { type ReactNode, useCallback, useEffect, useState } from "react";
import { type Matrix, type Project, type Share, type Text, type Theme, type Unit, call, reveal, saveAs, useAsk } from "./api";
import { Empty } from "./tables";
import { PlayButton } from "./sound";
import { Dialog, Tabs, useTry } from "./ui";
import { agreement, count, percent, plural } from "./words";

interface Props { p: Project; running: boolean; pick: string | null; find: string; onPick: (id: string) => void; onChange: () => Promise<void>; again: number }

export function Themes({ p, running, pick, find, onPick, onChange, again }: Props) {
  const attempt = useTry();
  const texts = p.texts.filter((t) => t.on || t.coded);
  const at = texts.find((t) => t.id === pick) ?? texts[0];
  const [checking, setChecking] = useState(false);
  const [grid, setGrid] = useState(false);
  const [look, setLook] = useState(find);
  useEffect(() => setLook(find), [find]);
  const [t, refresh] = useAsk<Text>("text", { text: at?.id }, [at?.id, again]);
  const change = useCallback(async () => { await refresh(); await onChange(); }, [refresh, onChange]);
  if (!at) return <Empty title="Themes" text="Add interviews, or a survey with an open question." />;
  if (checking && t) return <Check t={t} onClose={() => { setChecking(false); void change(); }} />;
  return <>
    <header className="top" data-tauri-drag-region><h2>Themes</h2><div className="row">
      {t?.coded && t.interviews && <Tabs list={[["text", "Passages"], ["grid", "Who said what"]]} at={grid ? "grid" : "text"} onPick={(x) => setGrid(x === "grid")} />}
      {texts.length > 1 && <select value={at.id} onChange={(e) => onPick(e.target.value)} aria-label="Text">{texts.map((x) => <option key={x.id} value={x.id}>{x.title.slice(0, 90)}</option>)}</select>}
      {t?.coded && <button onClick={() => void attempt(async () => { const path = await saveAs(`${p.name} coding.xlsx`); if (path) { await call("export", { kind: "coding", path }); reveal(path); } })}><Download size={15} />Excel</button>}
    </div></header>
    {t && t.id === at.id && (t.themes.length ? grid && t.interviews && t.coded ? <Who key={again} onOpen={(words) => { setGrid(false); setLook(words); }} /> : <Coded key={`${t.id}${look}`} p={p} t={t} find={look} running={running} onCheck={() => setChecking(true)} onChange={change} /> : <p className="empty">{plural(t.units, t.interviews ? "passage" : "answer")}, no themes yet. {p.ready ? "Ask for them in the chat." : "Finding them needs an AI model. Add one in Settings."}</p>)}
  </>;
}

function Coded({ t, find, running, onCheck, onChange }: { p: Project; t: Text; find: string; running: boolean; onCheck: () => void; onChange: () => Promise<void> }) {
  const attempt = useTry();
  const [theme, setTheme] = useState<number | null>(null);
  const [show, setShow] = useState("");
  const [edit, setEdit] = useState<Theme | "new" | null>(null);
  const [size, setSize] = useState(false);
  const [reset, setReset] = useState(false);
  const act = (args: object) => attempt(async () => { await call("theme", { text: t.id, ...args }); await onChange(); });
  const order = t.coded ? t.shares : t.themes.map((x) => ({ theme: x.id }) as Share);
  const most = t.interviews ? 1 : Math.max(...t.shares.map((s) => s.high ?? s.share), 0.01);
  const passes = Object.values(t.passes).filter((k) => k !== null);
  const mean = passes.length ? passes.reduce((a, b) => a + b, 0) / passes.length : null;
  const checked = t.said >= 30;
  const people = t.shares.map((s) => s.kappa).filter((k) => k !== null);
  const human = people.length ? people.reduce((a, b) => a + b, 0) / people.length : null;
  return <div className="split themes">
    <div className="side">
      <div className="trust">
        {t.coded && mean !== null && <p><span title={`Kappa ${mean.toFixed(2)}`}>Marked twice, agreement {agreement(mean)}</span></p>}
        {t.coded && (checked && human !== null ? <p><span title={`Kappa ${human.toFixed(2)}`}>Agreement with you {agreement(human)}</span> <span className="faint">{t.said} checked</span></p> : <p className="warn">Not checked by a person{t.said > 0 && `: ${t.said} of ${t.sample} done`}</p>)}
        {t.coded && <button className={checked ? "" : "main"} disabled={running} onClick={() => (t.sample ? onCheck() : setSize(true))}>{t.sample ? (t.said < t.sample ? "Continue checking" : "Review checks") : "Tag a few yourself"}</button>}
        {t.coded && t.said >= t.sample && t.sample > 0 && t.sample < 200 && <button className="plain" onClick={() => setSize(true)}>Larger sample</button>}
        {t.lost > 0 && <p className="warn">{plural(t.lost, "answer")} got no reply from the model and {t.lost === 1 ? "is" : "are"} not counted.</p>}
      </div>
      <ul className="shares">
        {order.map((s) => { const x = t.themes.find((y) => y.id === s.theme)!; const v = t.interviews ? s.people / t.people : s.share; return <li key={s.theme} className={theme === s.theme ? "on" : ""}>
          <button aria-current={theme === s.theme} title={x.about} onClick={() => { setTheme(theme === s.theme ? null : s.theme); setShow(""); }}>
            <span>{x.name}{t.stale.includes(x.id) && <em>not marked yet</em>}</span>
            {t.coded && <><b>{t.interviews ? `${s.people} of ${t.people}` : percent(s.share)}</b>
              <i className="track"><i style={{ width: `${(v / most) * 100}%` }} />{s.low !== null && s.high !== null && <u style={{ left: `${(s.low / most) * 100}%`, width: `${((s.high - s.low) / most) * 100}%` }} title={`95% interval ${percent(s.low)} to ${percent(s.high)}`} />}</i></>}
          </button>
          <button className="icon" aria-label={`Edit ${x.name}`} disabled={running} onClick={() => setEdit(x)}><MoreHorizontal size={15} /></button>
        </li>; })}
      </ul>
      <button className="plain" disabled={running} onClick={() => setEdit("new")}><Plus size={15} />Add theme</button>
      <button className="plain" disabled={running} onClick={() => setReset(true)}><RotateCcw size={14} />Start over</button>
    </div>
    <Units t={t} first={find} theme={theme} show={show} onShow={(s) => { setShow(s); setTheme(null); }} running={running} onChange={onChange} />
    {edit && <EditTheme t={t} x={edit === "new" ? null : edit} onClose={() => setEdit(null)} onDo={async (a) => { await act(a); setEdit(null); if ((a as { do: string }).do !== "change") setTheme(null); }} />}
    {size && <Dialog title="Sample size" onClose={() => setSize(false)}><div className="sizes">{[50, 100, 200].map((n) => { const k = Math.min(n, t.units); return <button key={n} disabled={k <= t.sample} onClick={() => void attempt(async () => { await call("sample", { text: t.id, size: n }); await onChange(); setSize(false); onCheck(); })}><b>{k}</b><span>{t.interviews ? "passages" : `about ±${Math.round(100 * 1.96 * Math.sqrt(0.13 / k))} points`}</span></button>; })}</div></Dialog>}
    {reset && <Dialog title="Start over?" onClose={() => setReset(false)}>
      <p>The themes and all checks of this text go.</p>
      <div className="buttons"><button onClick={() => setReset(false)}>Cancel</button><button className="danger" onClick={() => { setReset(false); setTheme(null); void act({ do: "restart" }); }}>Start over</button></div>
    </Dialog>}
  </div>;
}

function EditTheme({ t, x, onClose, onDo }: { t: Text; x: Theme | null; onClose: () => void; onDo: (a: object) => Promise<void> }) {
  const [name, setName] = useState(x?.name ?? "");
  const [about, setAbout] = useState(x?.about ?? "");
  return <Dialog title={x ? "Theme" : "New theme"} onClose={onClose}><div className="fields">
    <label>Name<input value={name} autoFocus onChange={(e) => setName(e.target.value)} /></label>
    <label>What counts<textarea rows={3} value={about} onChange={(e) => setAbout(e.target.value)} /></label>
    {(!x || about.trim() !== x.about) && <p className="faint">Marked in the text next time.</p>}
    {x && t.themes.length > 1 && <label>Merge into<select value="" onChange={(e) => void onDo({ do: "merge", theme: x.id, into: Number(e.target.value) })}><option value="" disabled>Choose a theme</option>{t.themes.filter((y) => y.id !== x.id).map((y) => <option key={y.id} value={y.id}>{y.name}</option>)}</select></label>}
    <div className="buttons">{x && <button className="danger" onClick={() => void onDo({ do: "drop", theme: x.id })}>Remove</button>}<button className="main" disabled={!name.trim()} onClick={() => void onDo(x ? { do: "change", theme: x.id, name, about } : { do: "add", name, about })}>Save</button></div>
  </div></Dialog>;
}

/** The text with the words each theme rests on marked. */
function marked(u: Unit, theme: number | null): ReactNode {
  const on = (u.marks ?? []).filter((m) => (theme === null || m.theme === theme) && u.themes.includes(m.theme) && m.end - m.start < u.text.length).sort((a, b) => a.start - b.start);
  const out: ReactNode[] = [];
  let at = 0;
  for (const m of on) { if (m.end <= at) continue; const from = Math.max(at, m.start); out.push(u.text.slice(at, from), <mark key={from}>{u.text.slice(from, m.end)}</mark>); at = m.end; }
  out.push(u.text.slice(at));
  return out;
}

function Units({ t, first, theme, show, onShow, running, onChange }: { t: Text; first: string; theme: number | null; show: string; onShow: (s: string) => void; running: boolean; onChange: () => Promise<void> }) {
  const attempt = useTry();
  const [find, setFind] = useState(first);
  const [list, setList] = useState<{ total: number; items: Unit[] }>({ total: 0, items: [] });
  const load = useCallback(async (at: number) => { const r = await call<{ total: number; items: Unit[] }>("units", { text: t.id, theme, show, find, at }); setList((x) => (at ? { total: r.total, items: [...x.items, ...r.items] } : r)); }, [t.id, theme, show, find]);
  useEffect(() => { const wait = setTimeout(() => void load(0).catch(() => {}), find ? 150 : 0); return () => clearTimeout(wait); }, [load, t.shares, find]);
  const set = (u: Unit, themes: number[]) => attempt(async () => { await call("said", { text: t.id, unit: u.unit, themes }); setList((x) => ({ ...x, items: x.items.map((y) => (y.unit === u.unit ? { ...y, themes, fixed: true, unsure: [] } : y)) })); await onChange(); });
  const settleOne = (u: Unit, k: number, accept: boolean) => attempt(async () => {
    await call("said", { text: t.id, unit: u.unit, unsure: k, accept });
    setList((x) => ({ ...x, items: x.items.map((y) => (y.unit === u.unit ? { ...y, themes: accept && !y.themes.includes(k) ? [...y.themes, k] : y.themes, unsure: (y.unsure ?? []).filter((z) => z !== k) } : y)) }));
    await onChange();
  });
  const name = (id: number) => t.themes.find((x) => x.id === id)?.name ?? "";
  const x = t.themes.find((y) => y.id === theme);
  return <div className="units">
    <div className="controls"><input type="search" placeholder="Find in text" aria-label="Find in text" value={find} onChange={(e) => setFind(e.target.value)} />
      {t.coded && <select value={show} onChange={(e) => onShow(e.target.value)} aria-label="Show"><option value="">All</option><option value="unsure">Not sure ({t.unsure})</option><option value="none">No theme</option><option value="fixed">Changed by hand</option></select>}
      <span className="faint">{count(list.total)}</span></div>
    {x?.about && <p className="about">{x.about}</p>}
    <ul>{list.items.map((u) => <li key={u.unit}>
      {u.question && <p className="faint asked">{u.question}</p>}
      <p>{marked(u, theme)}</p>
      <div className="chips">{u.clip && <PlayButton clip={u.clip} />}{u.speaker && <span className="who">{u.speaker}</span>}
        {u.themes.map((k) => <span key={k} className={`chip ${u.fixed || u.said ? "hand" : ""}`}>{name(k)}{!running && <button aria-label={`Remove ${name(k)}`} onClick={() => void set(u, u.themes.filter((y) => y !== k))}>×</button>}</span>)}
        {(u.unsure ?? []).filter((k) => !u.themes.includes(k)).map((k) => <span key={k} className="chip ask">{name(k)}?<button disabled={running} onClick={() => void settleOne(u, k, true)}>Yes</button><button disabled={running} onClick={() => void settleOne(u, k, false)}>No</button></span>)}
        {!running && t.coded && <select value="" aria-label="Add a theme" onChange={(e) => void set(u, [...u.themes, Number(e.target.value)])}><option value="" disabled>+</option>{t.themes.filter((y) => !u.themes.includes(y.id)).map((y) => <option key={y.id} value={y.id}>{y.name}</option>)}</select>}
      </div></li>)}</ul>
    {list.items.length < list.total && <button onClick={() => void load(list.items.length)}>More</button>}
    {!list.items.length && <p className="empty">Nothing here.</p>}
  </div>;
}

/** Every interview against every theme. */
function Who({ onOpen }: { onOpen: (words: string) => void }) {
  const [m] = useAsk<Matrix | null>("matrix", {}, []);
  if (!m) return null;
  return <div className="grid-wrap"><table className="matrix"><thead><tr><th />{m.themes.map(([id, name]) => <th key={id}>{name}</th>)}</tr></thead>
    <tbody>{m.rows.map((r, i) => <tr key={i}><th>{r.name}{r.group && <small>{r.group}</small>}</th>{r.cells.map((c, k) => <td key={k}>{c && <button title={c.text} onClick={() => onOpen(c.text.replace(/^…\s*|\s*…$/g, "").slice(0, 40))}>{c.n > 1 && <b>{c.n}</b>}<span>{c.text}</span></button>}</td>)}</tr>)}</tbody></table></div>;
}

const KEYS = "123456789qwertyuiopasdfghjklzxcvbnm";
interface Next { at: number | null; of: number; unit: { unit: number; text: string; question: string; said: number[] | null } | null }
/** One answer at a time, without the model's codes, so that the two can be compared. */
function Check({ t, onClose }: { t: Text; onClose: () => void }) {
  const attempt = useTry();
  const [cursor, setCursor] = useState<number | null>(t.said >= t.sample && t.sample > 0 ? 0 : null);
  const [n, refresh] = useAsk<Next>("next", cursor !== null ? { text: t.id, at: cursor } : { text: t.id }, [t.id, cursor]);
  const [on, setOn] = useState<number[]>([]);
  const u = n?.unit ?? null;
  const at = n?.at ?? null;
  useEffect(() => {
    setOn(u?.said ?? []);
  }, [u?.unit, at]);
  const save = useCallback(async () => {
    if (!u) return;
    const ok = await attempt(async () => { await call("said", { text: t.id, unit: u.unit, themes: on, blind: true }); return true; });
    if (!ok) return;
    if (cursor !== null) {
      if (cursor + 1 < (n?.of ?? 0)) setCursor(cursor + 1);
      else onClose();
    } else {
      await refresh();
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [u, on, t.id, cursor, n?.of, refresh, onClose]);
  useEffect(() => {
    const press = (e: KeyboardEvent) => {
      if (e.metaKey || e.ctrlKey || e.altKey) return;
      if (e.key === "Escape") return onClose();
      if (e.key === "Enter") { e.preventDefault(); return void save(); }
      const k = KEYS.indexOf(e.key.toLowerCase());
      const x = t.themes[k];
      if (k >= 0 && x) setOn((v) => (v.includes(x.id) ? v.filter((y) => y !== x.id) : [...v, x.id]));
    };
    window.addEventListener("keydown", press);
    return () => window.removeEventListener("keydown", press);
  }, [save, t.themes, onClose]);
  if (!n) return null;
  const canBack = at !== null && at > 0;
  return <>
    <header className="top" data-tauri-drag-region><h2>Check</h2><div className="row"><span className="faint">{at === null ? n.of : at + 1} of {n.of}</span><button onClick={onClose}>Done</button></div></header>
    {u ? <div className="check">
      <article className="card">{u.question && <p className="faint">{u.question}</p>}<p>{u.text}</p></article>
      <ol className="punches">{t.themes.map((x, i) => <li key={x.id}><button aria-pressed={on.includes(x.id)} onClick={(e) => { e.currentTarget.blur(); setOn(on.includes(x.id) ? on.filter((y) => y !== x.id) : [...on, x.id]); }}><kbd>{KEYS[i]?.toUpperCase()}</kbd><span><b>{x.name}</b><small>{x.about}</small></span></button></li>)}</ol>
      <div className="buttons left">
        <button className="main" onClick={() => void save()}>{on.length ? (cursor !== null && at === n.of - 1 ? "Save" : "Next") : "None of these"} <kbd>↵</kbd></button>
        {canBack && <button onClick={() => setCursor(at - 1)}>Back</button>}
        {cursor !== null && at !== null && at + 1 < n.of && <button onClick={() => setCursor(at + 1)}>Skip</button>}
      </div>
    </div> : <p className="empty">All {n.of} are checked.</p>}
  </>;
}
