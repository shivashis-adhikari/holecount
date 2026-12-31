import "./styles.css";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { AudioLines, ChevronLeft, FileText, Folder, MessageSquare, Settings as Gear, Table2, Tags } from "lucide-react";
import { useCallback, useEffect, useRef, useState } from "react";
import { createRoot } from "react-dom/client";
import { type Job, type Project, type Said, type Spec, type Start, call, native, useAsk } from "./api";
import { Chat } from "./chat";
import { Data } from "./data";
import { Home } from "./home";
import { finished } from "./next";
import { ReportView } from "./report";
import { Settings } from "./settings";
import { Tables } from "./tables";
import { Talks } from "./talk";
import { Themes } from "./themes";
import { Editable, Lost, Say, useTry } from "./ui";
import { problem, step } from "./words";

const VIEWS = [["chat", "Chat", MessageSquare], ["files", "Files", Folder], ["talk", "Transcripts", AudioLines], ["themes", "Themes", Tags], ["tables", "Tables", Table2], ["report", "Report", FileText]] as const;
type View = (typeof VIEWS)[number][0];

function App() {
  const [start, restart, failedStart] = useAsk<Start>("start", {}, []);
  const [open, setOpen] = useState<string | null>(null);
  const [settings, setSettings] = useState(false);
  const [said, say] = useState("");
  const timer = useRef(0);
  const tell = useCallback((text: string) => { clearTimeout(timer.current); say(text); timer.current = window.setTimeout(() => say(""), 6000); }, []);
  useEffect(() => { if (native && (start || failedStart)) void invoke("ready"); }, [start, failedStart]);
  useEffect(() => { if (start?.open) setOpen(start.open); }, [start?.open]);
  useEffect(() => { if (!native) return; const off = listen<string>("go", (e) => { if (e.payload === "settings") setSettings(true); }); return () => { void off.then((f) => f()); }; }, []);
  useEffect(() => {
    const macNative = native && navigator.userAgent.includes("Mac");
    if (macNative) return;
    const press = (e: KeyboardEvent) => {
      const mod = navigator.userAgent.includes("Mac") ? e.metaKey && !e.ctrlKey : e.ctrlKey && !e.metaKey;
      if (mod && !e.shiftKey && !e.altKey && e.code === "Comma") { e.preventDefault(); setSettings(true); }
    };
    window.addEventListener("keydown", press);
    return () => window.removeEventListener("keydown", press);
  }, []);
  if (failedStart) return <div className="empty"><p className="bad">{problem(failedStart)}</p><div className="buttons left"><button onClick={() => void restart()}>Try again</button></div></div>;
  if (!start) return null;
  const leave = async () => { await call("close").catch(() => {}); setOpen(null); await restart(); };
  return (
    <Say.Provider value={tell}>
      {open ? <Work key={open} onLeave={leave} onSettings={() => setSettings(true)} start={start} onStart={restart} /> : <Home start={start} onOpen={setOpen} onChange={restart} onSettings={() => setSettings(true)} />}
      {settings && <Settings start={start} project={!!open} onChange={restart} onClose={() => { setSettings(false); void restart(); }} />}
      <div className="said" role="status">{said && <span>{said}</span>}</div>
    </Say.Provider>
  );
}

function Work({ onLeave, onSettings, start, onStart }: { onLeave: () => void; onSettings: () => void; start: Start; onStart: () => Promise<void> }) {
  const attempt = useTry();
  const [p, refresh, wrong] = useAsk<Project>("project", {}, [start.ready]);
  const [chat, setChat] = useState<Said[]>();
  const [job, setJob] = useState<Job>();
  const [view, setView] = useState<View>("chat");
  const [spec, setSpec] = useState<Spec | null>(null);
  const [text, setText] = useState<string | null>(null);
  const [find, setFind] = useState("");
  const [again, setAgain] = useState(0);
  const [over, setOver] = useState(false);
  const [lost, setLost] = useState<[string, string][]>([]);

  const add = useCallback(async (...list: Said[]) => { let all: Said[] = []; for (const x of list) all = await call<Said[]>("chat", { add: x }); if (list.length) setChat(all); }, []);
  useEffect(() => { void call<Said[]>("chat").then(setChat).catch(() => setChat([])); }, []);
  const poll = useCallback(async () => { const j = await call<Job>("status").catch(() => undefined); if (j) setJob(j); return j; }, []);
  useEffect(() => {
    let on = true;
    // runs are numbered, so one that was over before anybody looked still counts
    let seen: number | undefined;
    let part = "";
    const tick = async () => {
      const j = await poll();
      if (!on) return;
      // each recording shows up as soon as it's done
      if (j?.running && part && part !== `${j.text}`) { void refresh(); setAgain((n) => n + 1); }
      part = j?.running ? `${j.text}` : "";
      seen ??= j && (j.running ? j.serial - 1 : j.serial);
      if (j && !j.running && j.serial !== seen) {
        seen = j.serial;
        const now = await call<Project>("project").catch(() => undefined);
        const words = j.error ? problem(j.error) : now ? finished(j.what, now) : null;
        if (words && j.project) await add({ by: "bot", text: words, bad: !!j.error }).catch(() => {});
        await refresh();
        await onStart();
        setAgain((n) => n + 1);
      }
      timer = window.setTimeout(tick, j?.running ? 600 : 2000);
    };
    let timer = window.setTimeout(tick, 0);
    return () => { on = false; clearTimeout(timer); };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [poll, refresh, add]);

  const take = useCallback(async (paths: string[]) => {
    if (!paths.length) return;
    await attempt(async () => { setLost((await call<{ lost: [string, string][] }>("add", { paths })).lost); await refresh(); setAgain((n) => n + 1); });
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [refresh]);
  useEffect(() => {
    if (!native) return;
    const off = getCurrentWebview().onDragDropEvent((e) => { if (e.payload.type === "drop") { setOver(false); void take(e.payload.paths); } else setOver(e.payload.type !== "leave"); });
    return () => { void off.then((f) => f()); };
  }, [take]);
  useEffect(() => { if (!native) return; const off = listen<string>("go", (e) => { if (VIEWS.some((v) => v[0] === e.payload)) setView(e.payload as View); else if (e.payload === "home") onLeave(); }); return () => { void off.then((f) => f()); }; }, [onLeave]);
  useEffect(() => {
    if (native && navigator.userAgent.includes("Mac")) return;
    const press = (e: KeyboardEvent) => {
      const mod = navigator.userAgent.includes("Mac") ? e.metaKey && !e.ctrlKey : e.ctrlKey && !e.metaKey;
      const n = e.code.startsWith("Digit") ? Number(e.code[5]) : NaN;
      if (!mod || e.shiftKey || e.altKey || !(n <= VIEWS.length)) return;
      e.preventDefault();
      if (n) setView(VIEWS[n - 1][0]); else onLeave();
    };
    window.addEventListener("keydown", press);
    return () => window.removeEventListener("keydown", press);
  }, [onLeave]);

  if (wrong) return <div className="empty"><p className="bad">{problem(wrong)}</p><div className="buttons left"><button onClick={onLeave}>Projects</button></div></div>;
  if (!p || !chat) return null;
  const running = !!job?.running;
  const run = async (a: object) => { await attempt(async () => { await call("run", a); await poll(); setView("chat"); }); };
  const source = (id: string, words = "") => { setText(id); setFind(words); setView("themes"); };
  const shared = { p, running, again, onChange: refresh };
  return (
    <div className="work">
      <aside data-tauri-drag-region>
        <button className="back" onClick={onLeave} disabled={running}><ChevronLeft size={15} />Projects</button>
        <h1 title={p.name}>{running ? p.name : <Editable value={p.name} label="Project name" onSave={(name) => void (name && attempt(async () => { await call("rename", { name }); await refresh(); }))} />}</h1>
        <nav>{VIEWS.map(([id, name, Icon]) => <button key={id} aria-label={name} title={name} aria-current={view === id ? "page" : undefined} onClick={() => { setView(id); setFind(""); }}><Icon size={16} strokeWidth={1.75} /><span>{name}</span></button>)}</nav>
        <div className="foot">
          {running && view !== "chat" && <button className="going" onClick={() => setView("chat")}><span>{step(job!)}</span><progress max={job!.total || undefined} value={job!.total ? job!.done : undefined} aria-label="Progress" /></button>}
          <button className="plain" aria-label="Settings" title="Settings" onClick={onSettings}><Gear size={16} strokeWidth={1.75} /><span>Settings</span></button>
        </div>
      </aside>
      <main>
        {view === "chat" && <Chat p={p} start={start} job={job} log={{ list: chat, add }} onRun={run} onGo={setView} onAdd={take} onChange={refresh} onSettings={onSettings} onStart={onStart} onTable={(s) => { setSpec(s); setView("tables"); }} onUnit={(words) => source("interviews", words)} />}
        {view === "files" && <Data {...shared} onAdd={take} />}
        {view === "talk" && <Talks {...shared} onRun={run} />}
        {view === "tables" && <Tables p={p} spec={spec} onSpec={setSpec} again={again} />}
        {view === "themes" && <Themes {...shared} pick={text} find={find} onPick={setText} />}
        {view === "report" && <ReportView p={p} running={running} onTable={(s) => { setSpec(s); setView("tables"); }} onSource={source} onRun={(rewrite) => run({ rewrite })} again={again} />}
      </main>
      {over && <div className="drop">Add to {p.name}</div>}
      {lost.length > 0 && <Lost list={lost} onClose={() => setLost([])} />}
    </div>
  );
}
// macOS draws the window buttons over the page
if (native && navigator.userAgent.includes("Mac")) document.documentElement.classList.add("native");
createRoot(document.getElementById("root")!).render(<App />);
