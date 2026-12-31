import { invoke } from "@tauri-apps/api/core";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { Plus, Settings as Gear, Trash2 } from "lucide-react";
import { useCallback, useEffect, useState } from "react";
import { type Listed, type Start, call, native, pickFiles } from "./api";
import mark from "../brand/icon-small.svg";
import { Dialog, Lost, useTry } from "./ui";
import { day, plural } from "./words";

export function Home({ start, onOpen, onChange, onSettings }: { start: Start; onOpen: (id: string) => void; onChange: () => void; onSettings: () => void }) {
  const attempt = useTry();
  const [gone, setGone] = useState<Listed | null>(null);
  const [over, setOver] = useState(false);
  const [busy, setBusy] = useState(false);
  const [lost, setLost] = useState<[string, string][]>([]);
  const create = useCallback(async (paths: string[], name?: string) => {
    if (!paths.length) return;
    setBusy(true);
    const r = await attempt(() => call<{ id: string; lost?: [string, string][] }>("create", { paths, name }));
    setBusy(false);
    if (r?.lost?.length) setLost(r.lost);
    if (r) onOpen(r.id);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);
  useEffect(() => {
    if (!native) return;
    const off = getCurrentWebview().onDragDropEvent((e) => { if (e.payload.type === "drop") { setOver(false); void create(e.payload.paths); } else setOver(e.payload.type !== "leave"); });
    return () => { void off.then((f) => f()); };
  }, [create]);
  const pick = async () => create(await pickFiles());
  const example = async () => create(native ? await invoke<string[]>("example") : await pickFiles(), "Example: health posts");
  return (
    <div className="home">
      <header data-tauri-drag-region>
        <img src={mark} alt="" width={34} height={34} /><b>Holecount</b>
        <button className="plain" onClick={onSettings}><Gear size={15} strokeWidth={1.75} />Settings</button>
      </header>
      <button className={`feed ${over ? "over" : ""}`} onClick={() => void pick()} disabled={busy}>
        <span><Plus size={18} />{busy ? "Reading" : "New project"}</span>
        <small>Drop recordings, transcripts or survey data</small>
      </button>
      {start.projects.length > 0 && (
        <table className="list">
          <thead><tr><th>Project</th><th>Files</th><th>Changed</th><th /></tr></thead>
          <tbody>{start.projects.map((p) => (
            <tr key={p.id}>
              <td><button onClick={() => void attempt(async () => { await call("open", { id: p.id }); onOpen(p.id); })}>{p.name}</button></td>
              <td>{plural(p.files, "file")}{p.report ? ", report" : ""}</td><td>{day(p.changed)}</td>
              <td><button className="icon" aria-label={`Delete ${p.name}`} onClick={() => setGone(p)}><Trash2 size={15} /></button></td>
            </tr>))}</tbody>
        </table>
      )}
      {native && <button className="plain" onClick={() => void example()} disabled={busy}>Open the example project</button>}
      {lost.length > 0 && <Lost list={lost} onClose={() => setLost([])} />}
      {gone && <Dialog title={`Delete ${gone.name}?`} onClose={() => setGone(null)}>
        <p>Its transcripts, themes and report go with it. Your own files stay where they are.</p>
        <div className="buttons"><button onClick={() => setGone(null)}>Cancel</button><button className="danger" onClick={() => void attempt(async () => { await call("delete", { id: gone.id }); setGone(null); onChange(); })}>Delete</button></div>
      </Dialog>}
    </div>
  );
}
