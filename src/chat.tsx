import { ArrowUp, Paperclip } from "lucide-react";
import { type ReactNode, useCallback, useEffect, useRef, useState } from "react";
import { type Answer, type Job, type Project, type Said, type Spec, type Start, type Table, call, pickFiles, reveal, saveAs, useAsk } from "./api";
import { type Do, type Reply, next } from "./next";
import { PlayButton } from "./sound";
import { useTry } from "./ui";
import { count, percent, plural } from "./words";

export interface Log { list: Said[]; add: (...s: Said[]) => Promise<void> }
interface Props { p: Project; start: Start; job?: Job; log: Log; onRun: (a: object) => Promise<void>; onGo: (v: "files" | "talk" | "themes" | "report") => void; onAdd: (paths: string[]) => Promise<void>; onChange: () => Promise<void>; onSettings: () => void; onStart: () => Promise<void>; onTable: (s: Spec) => void; onUnit: (find: string) => void }

export function Chat({ p, start, job, log, onRun, onGo, onAdd, onChange, onSettings, onStart, onTable, onUnit }: Props) {
  const attempt = useTry();
  const [draft, setDraft] = useState("");
  const [thinking, setThinking] = useState(false);
  const end = useRef<HTMLDivElement>(null);
  const mine = job?.running && job.project === p.id ? job : undefined;
  const turn = next(p, start, log.list, mine);
  useEffect(() => { end.current?.scrollIntoView({ block: "end" }); }, [log.list.length, turn.say, thinking]);

  const act = async (d: Do) => {
    if ("run" in d) return onRun(d.run);
    if ("go" in d) return onGo(d.go);
    if ("pick" in d) return onAdd(await pickFiles());
    if ("settings" in d) return onSettings();
    if ("stop" in d) { await call("stop"); return; }
    if ("settle" in d) { for (const t of p.docs.filter((x) => x.talk?.waiting)) await call("settle", { id: t.id, accept: d.settle }); return onChange(); }
    if ("read" in d) { for (const t of p.docs.filter((x) => x.talk && !x.talk.checked)) await call("checked", { id: t.id, on: true }); return onChange(); }
    if ("save" in d) { const path = await saveAs(`${p.name}.${d.save === "word" ? "docx" : "pptx"}`); if (path) { await call("export", { kind: d.save, path }); reveal(path); } }
  };
  const press = (r: Reply) => attempt(async () => {
    // looking at something isn't a decision, so it leaves no trace
    if (!("go" in r.do || "settings" in r.do || "pick" in r.do || "stop" in r.do || "save" in r.do)) await log.add({ by: "bot", text: turn.say }, { by: "me", text: r.text, ...("skip" in r.do ? { skip: r.do.skip } : {}) });
    await act(r.do);
  });
  const send = () => attempt(async () => {
    const text = draft.trim();
    if (!text) return;
    setDraft("");
    const same = turn.replies.find((r) => r.text.toLowerCase() === text.toLowerCase());
    if (same) return void press(same);
    if (turn.typing === "aims" && !mine) {
      await log.add({ by: "bot", text: turn.say }, { by: "me", text });
      await call("aims", { aims: text.split("\n") });
      return onChange();
    }
    await log.add({ by: "me", text });
    if (!p.ready) return log.add({ by: "bot", text: "I need an AI model to answer that. Add one in Settings.", bad: true });
    setThinking(true);
    try {
      const r = await call<{ table?: Spec; answer?: Answer }>("question", { question: text });
      if (r.table) await log.add({ by: "bot", text: "", spec: { ...r.table, banner: r.table.banner ?? [], filter: r.table.filter ?? [], grid: r.table.grid ?? false } });
      else await log.add({ by: "bot", text: r.answer!.said.length ? "" : "I found nothing about that in the interviews.", answer: r.answer });
    } catch (e) { await log.add({ by: "bot", text: (e as Error).message, bad: true }); }
    finally { setThinking(false); }
  });

  return <div className="chat">
    <header className="top" data-tauri-drag-region><h2>Chat</h2>
      <div className="switch" role="radiogroup" aria-label="How much to ask">{([[false, "Ask me first"], [true, "Just do it"]] as const).map(([on, name]) => <button key={name} role="radio" aria-checked={start.settings.auto === on} onClick={() => void attempt(async () => { await call("settings", { auto: on }); await onStart(); })}>{name}</button>)}</div>
    </header>
    <div className="talk" role="log" aria-live="polite">
      {log.list.map((s, i) => <Bubble key={i} by={s.by} again={log.list[i - 1]?.by === s.by} bad={s.bad}>
        {s.text && <p>{s.text}</p>}
        {s.spec && <Small spec={s.spec} p={p} onOpen={() => onTable(s.spec!)} />}
        {s.answer && <Found a={s.answer} onUnit={onUnit} />}
      </Bubble>)}
      {thinking && <Bubble by="bot">{job?.resting ? <p className="faint">Waiting for your AI service, {job.resting} s.</p> : <Dots />}</Bubble>}
      {!thinking && <Bubble by="bot" again={log.list[log.list.length - 1]?.by === "bot"}>
        <p>{turn.say}{turn.busy && mine?.text && <span className="faint"> {mine.text}</span>}</p>
        {!!job?.resting && turn.busy && <p className="faint">Your AI service only takes so many requests a minute. Next in {job.resting} s.</p>}
        {turn.busy && <progress max={mine!.total || undefined} value={mine!.total ? mine!.done : undefined} aria-label="Progress" />}
        {turn.list && <ul className="names">{turn.list.map((x) => <li key={x}>{x}</li>)}</ul>}
      </Bubble>}
      {!thinking && <div className="replies">{turn.replies.map((r) => <button key={r.text} className={r.main ? "main" : ""} onClick={() => void press(r)}>{r.text}</button>)}</div>}
      <div ref={end} />
    </div>
    <form className="say" onSubmit={(e) => { e.preventDefault(); void send(); }}>
      <button type="button" className="icon" aria-label="Add files" title="Add files" onClick={() => void attempt(async () => onAdd(await pickFiles()))}><Paperclip size={17} /></button>
      <textarea rows={Math.min(5, draft.split("\n").length)} value={draft} aria-label="Message" placeholder={turn.typing === "aims" ? "Why do people skip the health post?" : p.survey || p.texts.length ? "Ask about your data" : ""} onChange={(e) => setDraft(e.target.value)}
        onKeyDown={(e) => { if (e.key === "Enter" && !e.shiftKey && !e.nativeEvent.isComposing) { e.preventDefault(); void send(); } }} />
      <button className="icon send" aria-label="Send" disabled={!draft.trim() || thinking}><ArrowUp size={17} /></button>
    </form>
  </div>;
}

function Bubble({ by, again, bad, children }: { by: "bot" | "me"; again?: boolean; bad?: boolean; children: ReactNode }) {
  return <div className={`said-by ${by} ${again ? "again" : ""} ${bad ? "wrong" : ""}`}><div className="bubble">{children}</div></div>;
}
const Dots = () => <span className="dots" role="status" aria-label="Thinking"><i /><i /><i /></span>;

/** A table's first column, small enough for a chat. */
function Small({ spec, p, onOpen }: { spec: Spec; p: Project; onOpen: () => void }) {
  const [t, , wrong] = useAsk<Table>("table", { spec }, [spec, p.survey?.included, JSON.stringify(p.weighting)]);
  if (wrong) return <p className="faint">This question isn't in the survey any more.</p>;
  if (!t) return <Dots />;
  const cols = t.columns.slice(0, 5);
  const show = (kind: string, v: number | null) => (v === null ? "–" : kind === "nps" ? String(Math.round(v)) : ["mean", "deviation", "median"].includes(kind) ? v.toFixed(2) : percent(v));
  return <div className="small"><table><caption>{t.title}{t.item && `: ${t.item}`}</caption>
    {cols.length > 1 && <thead><tr><th />{cols.map((c, i) => <th key={i}>{c.label}</th>)}</tr></thead>}
    <tbody>{t.rows.filter((r) => r.kind === "answer" || t.rows.every((x) => x.kind !== "answer") && r.kind !== "deviation").slice(0, 10).map((r, i) => <tr key={i}><th>{r.label}</th>{r.cells.slice(0, 5).map((c, k) => <td key={k}>{show(r.kind, c.value)}</td>)}</tr>)}</tbody></table>
    <p className="faint">{count(t.columns[0].n)} people <button className="link" onClick={onOpen}>Open the table</button></p></div>;
}

function Found({ a, onUnit }: { a: Answer; onUnit: (find: string) => void }) {
  const [open, setOpen] = useState<string | null>(null);
  const toggle = useCallback((k: string) => setOpen((o) => (o === k ? null : k)), []);
  return <>{a.said.map((s, i) => <div key={i} className="found-one"><p>{s.text} {s.from.map((f, k) => <button key={f.unit} className="cite" aria-expanded={open === `${i}.${k}`} onClick={() => toggle(`${i}.${k}`)}>{f.who ?? k + 1}</button>)}</p>
    {s.from.map((f, k) => open === `${i}.${k}` && <blockquote key={f.unit}><p>{f.text}</p><footer>{f.clip && <PlayButton clip={f.clip} />}<button className="link" onClick={() => onUnit(f.text.slice(0, 40))}>Open</button></footer></blockquote>)}</div>)}
    {a.read < a.of && <p className="faint">From the {count(a.read)} passages of {count(a.of)} that fit best.</p>}
    {a.dropped > 0 && <p className="faint">Left out {plural(a.dropped, "sentence")} the interviews don't back up.</p>}</>;
}
