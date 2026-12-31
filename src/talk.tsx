import { Check, ChevronDown, Download, MoreHorizontal, Pause, Play, X } from "lucide-react";
import { useCallback, useEffect, useRef, useState } from "react";
import { type Clip, type Doc, type Line, type Project, type Talk, call, reveal, saveAs, useAsk } from "./api";
import { Menu } from "./report";
import { play, setSpeed, stopSound, usePlaying } from "./sound";
import { Empty } from "./tables";
import { Dialog, Editable, useTry } from "./ui";
import { clock, difference, long, plural } from "./words";

interface Props { p: Project; running: boolean; again: number; onRun: (a: object) => Promise<void>; onChange: () => Promise<void> }

export function Talks({ p, running, again, onRun, onChange }: Props) {
  const list = p.docs.filter((d) => d.kind !== "brief");
  const [pick, setPick] = useState<number | null>(null);
  const at = list.find((d) => d.id === pick) ?? list.find((d) => d.talk?.waiting) ?? list.find((d) => d.talk && !d.talk.checked) ?? list[0];
  // the choice above is for arriving; after that it stays put
  useEffect(() => { if (at && pick === null) setPick(at.id); }, [at, pick]);
  useEffect(() => stopSound, [at?.id]);
  if (!at) return <Empty title="Transcripts" text="Add recordings or transcripts." />;
  return <One key={at.id} p={p} d={at} list={list} running={running} again={again} onPick={setPick} onRun={onRun} onChange={onChange} />;
}

const mark = (d: Doc) => (d.kind === "audio" && !d.talk ? "not transcribed" : d.talk?.waiting ? plural(d.talk.waiting, "change") + " to look at" : d.talk && !d.talk.checked ? "not checked" : "");

function One({ p, d, list, running, again, onPick, onRun, onChange }: Props & { d: Doc; list: Doc[]; onPick: (id: number) => void }) {
  const attempt = useTry();
  const [t, refresh] = useAsk<Talk>("talk", { id: d.id }, [d.id, again]);
  const [english, setEnglish] = useState(true);
  const [redo, setRedo] = useState(false);
  const [rolling, setRolling] = useState(false);
  const [speed, pickSpeed] = useState(1);
  const roll = useRef(false);
  const playing = usePlaying();
  const act = (method: string, a: object) => attempt(async () => { await call(method, { id: d.id, ...a }); await refresh(); await onChange(); });
  const line = (k: number, what: string, more: object = {}) => act("line", { line: k, do: what, ...more });
  const clip = useCallback((l?: Line): Clip | undefined => (l?.start === undefined || l.end === undefined ? undefined : [d.id, l.start, Math.max(l.end, l.start + 0.3)]), [d.id]);
  const from = (k: number) => attempt(async () => {
    roll.current = true; setRolling(true);
    try { for (let i = k; t && i < t.lines.length && roll.current; i++) { const c = clip(t.lines[i]); document.getElementById(`l${i}`)?.scrollIntoView({ block: "nearest" }); if (!c || !(await play(c, clip(t.lines[i + 1])))) break; } }
    finally { roll.current = false; setRolling(false); }
  });
  const halt = () => { roll.current = false; stopSound(); };
  const save = (kind: string, end: string, all = false) => attempt(async () => { const path = await saveAs(`${all ? `${p.name} transcripts` : d.name.replace(/\.[^.]+$/, "")}.${end}`); if (path) { await call("export", all ? { kind, path } : { kind, path, id: d.id }); reveal(path); } });
  const sound = d.kind === "audio";
  const has = t?.lines.some((l) => l.english);
  const many = p.docs.filter((x) => x.talk).length > 1;
  return <>
    <header className="top" data-tauri-drag-region><h2>Transcripts</h2>{d.talk && <div className="row">
      {p.ready && <Menu label={<>AI<ChevronDown size={14} /></>} plain disabled={running} items={[["Look for mistakes", () => void onRun({ what: "fix", ids: [d.id] })], ["Translate to English", () => void onRun({ what: "english", ids: [d.id] })]]} />}
      <Menu label={<><Download size={15} />Save</>} plain items={[["Word", () => void save("talk-docx", "docx")], ["Text", () => void save("talk-txt", "txt")], ["Subtitles", () => void save("talk-srt", "srt")], ...(many ? [["All of them, Word", () => void save("talk-docx", "docx", true)] as [string, () => void]] : [])]} />
      <button className={d.talk.checked ? "" : "main"} disabled={running} onClick={() => void act("checked", { on: !d.talk!.checked })}><Check size={15} />{d.talk.checked ? "Checked" : "Looks right"}</button>
    </div>}</header>
    <div className={list.length > 1 ? "split talks" : "split one"}>
      {list.length > 1 && <nav className="side pick" aria-label="Transcripts">{list.map((x) => <button key={x.id} aria-current={x.id === d.id} onClick={() => onPick(x.id)}>{x.name.replace(/\.[^.]+$/, "")}<small className={x.talk?.waiting ? "warn" : "faint"}>{mark(x)}</small></button>)}</nav>}
      <div className="script">
        {!t ? null : sound && !t.lines.length ? <div className="empty"><p>{long(d.secs)}, not transcribed.</p><div className="buttons left"><button className="main" disabled={running} onClick={() => setRedo(true)}>Transcribe</button></div></div> : <>
          <div className="people">
            {t.people.map((x, i) => <span key={i} className={`person p${i % 6}`}>{sound ? <Editable value={x.name} label="Name" onSave={(name) => void act("person", { who: i, name })} /> : <b>{x.name || "Speaker"}</b>}
              {sound ? <Menu label={x.asks ? "asks" : "answers"} plain disabled={running} items={[[x.asks ? "Answers the questions" : "Asks the questions", () => void act("person", { who: i, asks: !x.asks })], ...t.people.flatMap((y, k): [string, () => void][] => (k === i ? [] : [[`Same person as ${y.name}`, () => void act("person", { who: i, into: k })]]))]} /> : x.asks && <small className="faint">asks</small>}</span>)}
          </div>
          {sound && <div className="player"><button onClick={() => (rolling ? halt() : void from(Math.max(0, t.lines.findIndex((l) => clip(l)?.join() === playing))))}>{rolling ? <><Pause size={14} fill="currentColor" />Stop</> : <><Play size={14} fill="currentColor" />Play</>}</button>
            <select aria-label="Speed" value={speed} onChange={(e) => { const s = Number(e.target.value); pickSpeed(s); setSpeed(s); }}>{[0.75, 1, 1.25, 1.5, 2].map((s) => <option key={s} value={s}>{s}×</option>)}</select>
            {d.talk!.waiting > 0 && <><button disabled={running} onClick={() => void act("settle", { accept: true })}>Take all {d.talk!.waiting}</button><button className="plain" disabled={running} onClick={() => void act("settle", { accept: false })}>Take none</button></>}
            {has && <label className="tick"><input type="checkbox" checked={english} onChange={(e) => setEnglish(e.target.checked)} />English</label>}
            <button className="plain end" disabled={running} onClick={() => setRedo(true)}>Transcribe again</button></div>}
          <ol className="lines">{t.lines.map((l, i) => { const c = clip(l); const on = !!c && playing === c.join(); return <li key={`${i}.${l.start ?? ""}`} id={`l${i}`} className={on ? "on" : ""}>
            {c ? <button className="time" aria-label={`Play from ${clock(l.start!)}`} onClick={() => (on ? halt() : void from(i))}>{clock(l.start!)}</button> : <span className="time" />}
            {sound ? <select className={`who p${l.who % 6}`} aria-label="Who is talking" value={l.who} disabled={running} onChange={(e) => void line(i, "who", { n: Number(e.target.value) })}>{t.people.map((x, k) => <option key={k} value={k}>{x.name}</option>)}<option value={t.people.length}>Someone else</option></select> : <span className={`who p${l.who % 6}`}>{t.people[l.who]?.name}</span>}
            <div className="words">
              {l.fix ? <p className="fix">{difference(l.text, l.fix).map((x, k) => (x.is === "same" ? <span key={k}>{x.text} </span> : x.is === "out" ? <del key={k}>{x.text}</del> : <ins key={k}>{x.text}</ins>))}
                <span className="choose"><button className="icon yes" aria-label="Take the change" title="Take the change" disabled={running} onClick={() => void line(i, "accept")}><Check size={15} /></button><button className="icon no" aria-label="Keep what was there" title="Keep what was there" disabled={running} onClick={() => void line(i, "reject")}><X size={15} /></button></span></p>
                : sound && !running ? <Words text={l.text} onSave={(text) => void line(i, "text", { text })} onSplit={(n) => void line(i, "split", { n })} /> : <p>{l.text}</p>}
              {english && l.english && <p className="faint">{l.english}</p>}
            </div>
            {sound && <Menu label={<MoreHorizontal size={15} />} name="Line" disabled={running} items={[...(i ? [["Join with the line above", () => void line(i, "join")] as [string, () => void]] : []), ...(l.heard ? [["Back to what was heard", () => void line(i, "undo")] as [string, () => void]] : []), ["Remove", () => void line(i, "drop")]]} />}
          </li>; })}</ol>
        </>}
      </div>
    </div>
    {redo && <Dialog title={t?.lines.length ? "Transcribe again?" : "How many people talk?"} onClose={() => setRedo(false)}>
      {!!t?.lines.length && <p>Your changes to this transcript go. How many people talk?</p>}
      <div className="buttons left">{[2, 3, 4, 5, 0].map((people) => <button key={people} onClick={() => { setRedo(false); void onRun({ what: "hear", ids: [d.id], people }); }}>{people || "Not sure"}</button>)}</div>
    </Dialog>}
  </>;
}

/** A line's words. While they're being edited, the line can be cut in two at the cursor. */
function Words({ text, onSave, onSplit }: { text: string; onSave: (t: string) => void; onSplit: (at: number) => void }) {
  const [on, setOn] = useState(false);
  const ref = useRef<HTMLDivElement>(null);
  const cut = () => { const at = ref.current?.querySelector("textarea")?.selectionStart ?? 0; if (at > 0 && at < text.length) { setOn(false); onSplit(at); } };
  return <div ref={ref} onFocus={(e) => setOn(e.target.tagName === "TEXTAREA")} onBlur={() => setOn(false)}>
    <Editable area value={text} label="Line" onSave={onSave} />
    {on && <button className="link" onMouseDown={(e) => { e.preventDefault(); cut(); }}>Split at the cursor</button>}
  </div>;
}
