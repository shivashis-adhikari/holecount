import { useEffect, useState } from "react";
import { type Start, call } from "./api";
import { Dialog, Tabs, useTry } from "./ui";
import { count, megabytes, problem } from "./words";

interface Logged { id: number; at: number; step: string; model: string; system: string; prompt: string; reply: string; input: number; output: number }

export function Settings({ start, project, onChange, onClose }: { start: Start; project: boolean; onChange: () => Promise<void>; onClose: () => void }) {
  const attempt = useTry();
  const [tab, setTab] = useState<"model" | "speech" | "log">("model");
  const s = start.settings;
  const service = start.services.find((x) => x.id === s.service);
  const [url, setUrl] = useState(s.url);
  const [model, setModel] = useState(s.model);
  const [key, setKey] = useState("");
  const [models, setModels] = useState<string[] | null>(null);
  const [state, setState] = useState("");
  const set = async (v: object) => { const ok = await attempt(async () => { await call("settings", v); return true; }); await onChange(); return ok; };
  useEffect(() => { setUrl(s.url); setModel(s.model); setModels(null); setState(""); }, [s.service, s.url, s.model]);
  const list = async () => { setState("Loading models"); try { setModels(await call<string[]>("models")); setState(""); } catch (e) { setModels(null); setState(problem((e as Error).message)); } };
  useEffect(() => { if (s.service && (start.key || service && !service.key)) void list(); /* a new service or key means a new list */ // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [s.service, s.url, start.key]);
  const flush = async () => {
    const patch: Record<string, string> = {};
    if (url !== s.url) patch.url = url;
    if (model !== s.model) patch.model = model;
    if (Object.keys(patch).length) return !!(await set(patch));
    return true;
  };
  const test = async () => {
    setState("Testing");
    if (!(await flush())) { setState(""); return; }
    try { await call("test"); setState("Works"); } catch (e) { setState(problem((e as Error).message)); }
  };
  const canTest = !!service && model.trim().length > 0 && (start.key || !service.key) && (!["azure", "other", "ollama", "lmstudio"].includes(s.service) || url.trim().length > 0);
  return (
    <Dialog title="Settings" wide={tab === "log"} onClose={onClose}>
      <Tabs list={[["model", "AI model"], ["speech", "Speech"], ...(project ? [["log", "Log"] as ["log", string]] : [])]} at={tab} onPick={setTab} />
      {tab === "model" && <form className="fields" onSubmit={(e) => { e.preventDefault(); void (async () => { const patch: Record<string, string> = {}; if (url !== s.url) patch.url = url; if (model !== s.model) patch.model = model; if (key) patch.key = key; if (Object.keys(patch).length && await set(patch)) { if (key) setKey(""); if (patch.key || patch.url) await list(); } })(); }}>
        <label>Service<select value={s.service} onChange={(e) => void set({ service: e.target.value })}><option value="" disabled>Choose</option>{start.services.map((x) => <option key={x.id} value={x.id}>{x.name}</option>)}</select></label>
        {service && <>
          {["azure", "other", "ollama", "lmstudio"].includes(s.service) && <label>Address<input value={url} spellCheck={false} onChange={(e) => setUrl(e.target.value)} onBlur={() => { if (url !== s.url) void set({ url }); }} placeholder="https://…/v1" /></label>}
          {service.key && <label>Key<span className="row"><input type="password" autoComplete="off" value={key} onChange={(e) => setKey(e.target.value)} placeholder={start.key ? "Saved in the keychain" : ""} /><button type="submit" disabled={!key}>Save</button>{start.key && !key && <button type="button" onClick={() => void set({ key: "" })}>Remove</button>}</span></label>}
          <label>Model<input list="models" spellCheck={false} value={model} onChange={(e) => setModel(e.target.value)} onBlur={() => { if (model !== s.model) void set({ model }); }} /><datalist id="models">{models?.map((m) => <option key={m} value={m} />)}</datalist></label>
          <div className="row"><button type="button" onClick={() => void test()} disabled={!canTest}>Test</button><span role="status" className="faint">{state || (models ? `${count(models.length)} models` : "")}</span></div>
        </>}
        <label>Write themes and answers in<select value={s.language} onChange={(e) => void set({ language: e.target.value })}>{["English", "Nepali", "Hindi", "Maithili", "German", "French", "Spanish", "Dutch", "Italian", "Portuguese", "Polish"].map((l) => <option key={l}>{l}</option>)}</select></label>
      </form>}
      {tab === "speech" && <Speech start={start} onSet={set} onChange={onChange} />}
      {tab === "log" && <Log />}
    </Dialog>
  );
}

const EARS: [string, string, string][] = [["nepali", "Nepali", "Best for Nepali."], ["nepali-small", "Nepali, small", "For slow computers. A few more mistakes."], ["whisper", "Whisper", "Every other language."]];
function Speech({ start, onSet, onChange }: { start: Start; onSet: (v: object) => Promise<unknown>; onChange: () => Promise<void> }) {
  const attempt = useTry();
  const s = start.settings;
  const pack = (id: string) => start.packs.find((x) => x.id === id);
  return <div className="fields">
    <ul className="ears">{EARS.map(([id, name, what]) => { const k = pack(id); return <li key={id}><label className="tick"><input type="radio" name="ears" checked={s.ears === id} onChange={() => void onSet({ ears: id })} /><span><b>{name}</b> <span className="faint">{what}</span></span></label>
      <span className="faint">{k && megabytes(k.size)}</span>{k?.here ? <button className="plain" onClick={() => void attempt(async () => { await call("forget", { pack: id }); await onChange(); })}>Remove</button> : <span />}</li>; })}</ul>
    {s.ears === "whisper" && <label>Spoken language<select value={s.spoken} onChange={(e) => void onSet({ spoken: e.target.value })}><option value="">Work it out</option>{([["en", "English"], ["hi", "Hindi"], ["ne", "Nepali"], ["bn", "Bengali"], ["ur", "Urdu"], ["de", "German"], ["fr", "French"], ["es", "Spanish"], ["ar", "Arabic"], ["zh", "Chinese"]] as const).map(([k, n]) => <option key={k} value={k}>{n}</option>)}</select></label>}
    <p className="faint">Holecount {start.version}</p>
  </div>;
}

function Log() {
  const [items, setItems] = useState<Logged[]>([]);
  const [spent, setSpent] = useState<number[]>([0, 0, 0]);
  const [end, setEnd] = useState(false);
  const more = async (before?: number) => { const r = await call<{ items: Logged[]; spent: number[] }>("log", before ? { before } : {}); setItems((x) => (before ? [...x, ...r.items] : r.items)); setSpent(r.spent); setEnd(r.items.length < 60); };
  useEffect(() => { void more().catch(() => {}); }, []);
  if (!items.length) return <p className="faint">Nothing has been sent to a model in this project.</p>;
  return <div className="log">
    <p>{count(spent[0])} requests, {count(spent[1])} tokens sent, {count(spent[2])} received</p>
    {items.map((x) => <details key={x.id}><summary><span>{new Date(x.at * 1000).toLocaleString("en-GB", { dateStyle: "short", timeStyle: "short" })}</span><span>{x.step}</span><span>{x.model}</span><span>{count(x.input + x.output)} tokens</span></summary><h4>Instructions</h4><pre>{x.system}</pre><h4>Sent</h4><pre>{x.prompt}</pre><h4>Received</h4><pre>{x.reply}</pre></details>)}
    {!end && <button onClick={() => void more(items[items.length - 1].id)}>More</button>}
  </div>;
}
