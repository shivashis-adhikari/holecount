import { invoke, isTauri } from "@tauri-apps/api/core";
import { useCallback, useEffect, useRef, useState } from "react";

export const native = isTauri();

export class Problem extends Error {}

export async function call<T = null>(method: string, args: object = {}): Promise<T> {
  if (native) return invoke<T>("engine", { method, args }).catch((e) => { throw new Problem(String(e)); });
  const r = await fetch(`/api/${method}`, { method: "POST", body: JSON.stringify(args) }).catch(() => { throw new Problem("other"); });
  const v = await r.json();
  if (!r.ok) throw new Problem(v.problem);
  return v;
}

export const SOUND = ["m4a", "mp3", "wav", "ogg", "opus", "oga", "aac", "flac", "mp4", "mov", "webm", "mkv", "aiff", "caf", "amr", "3gp", "wma", "m4b"];
const FILES = [...SOUND, "sav", "zsav", "xlsx", "xls", "xlsm", "xlsb", "ods", "csv", "tsv", "docx", "odt", "pdf", "txt", "md", "rtf", "vtt", "srt"];
export async function pickFiles(): Promise<string[]> {
  if (native) return invoke<string[]>("pick_files", { kinds: FILES });
  return (window.prompt("Paths, one per line") ?? "").split("\n").map((s) => s.trim()).filter(Boolean);
}
export async function saveAs(name: string): Promise<string | null> {
  return native ? invoke<string | null>("save_as", { name }) : window.prompt("Save to", `/tmp/${name}`);
}
export const reveal = (path: string) => { if (native) void invoke("reveal", { path }); };

export type Part = "answer" | "aside" | "missing";
export type Kind = "single" | "scale" | "multi" | "number" | "text" | "date" | "id" | "weight" | "skip";
export interface Question { id: string; text: string; kind: Kind; grid: string | null; item: string | null; about: boolean; reversed: boolean; base: number; codes: { label: string; part: Part; n: number }[] }
export interface Filter { question: string; codes: number[]; not?: boolean }
export interface Spec { question: string; banner: string[]; filter: Filter[]; grid: boolean }
export interface Cell { value: number | null; count: number; higher: string }
export interface Row { kind: "answer" | "net" | "mean" | "deviation" | "median" | "nps"; label: string; code: number | null; question: string | null; cells: Cell[] }
export interface Table { spec: Spec; title: string; item: string | null; kind: Kind; columns: { question: string | null; code: number | null; label: string; letter: string; n: number; weighted: number; effective: number }[]; rows: Row[]; overall: [string, number | null, number][]; weighted: boolean }
export interface TextInfo { id: string; title: string; interviews: boolean; on: boolean; people: number; units: number; themes: number; names: string[]; coded: boolean; stale: boolean; waiting: number; sample: number; said: number; unsure: number }
export type Weighting = { by: "none" } | { by: "column"; column: string } | { by: "targets"; targets: { question: string; shares: [number, number][] }[] };
export interface Doc { id: number; name: string; kind: "interview" | "brief" | "audio"; words: number; people: number; passages: number; group: string; secs: number; talk: { lines: number; waiting: number; fixed: boolean; missed: number; checked: boolean; english: boolean; asker: boolean } | null }
export interface Line { start?: number; end?: number; who: number; text: string; heard?: string | null; fix?: string | null; english?: string | null }
export interface Talk { doc: Doc; people: { name: string; asks: boolean }[]; lines: Line[] }
export interface Matrix { themes: [number, string][]; rows: { name: string; group: string; cells: ({ n: number; unit: number; text: string } | null)[] }[] }
export type Clip = [number, number, number];
export interface Answer { read: number; of: number; dropped: number; said: { text: string; from: { unit: number; who: string | null; text: string; clip: Clip | null }[] }[] }
/** One line of the conversation, kept with the project. `skip` is a step the person said no to. */
export interface Said { by: "bot" | "me"; text: string; skip?: Skip; spec?: Spec; answer?: Answer; bad?: boolean }
export type Skip = "hear" | "fix" | "aims" | "check" | "key";
export interface Project {
  id: string; name: string; aims: string[]; details: Record<string, string>; weighting: Weighting; cut: string[]; brief: boolean; flagged: number; out: number; texts: TextInfo[]; tokens: number; ready: boolean;
  survey: { id: number; name: string; rows: number; included: number; columns: number; questions: number; weighted: { effective: number; low: number; high: number; off: number | null } | null; weight_columns: string[] } | null;
  docs: Doc[];
  report: { made: number; model: string } | null;
}
export interface Job { running: boolean; what: string; project: string; step: string; text: string | null; done: number; total: number; error: string | null; serial: number; /** Seconds the AI service has asked us to wait. */ resting?: number }
export interface Settings { service: string; url: string; model: string; language: string; ears: string; spoken: string; auto: boolean }
export interface Pack { id: string; size: number; here: boolean }
export interface Listed { id: string; name: string; changed: number; files: number; report: boolean }
export interface Start { settings: Settings; key: boolean; services: { id: string; name: string; url: string; key: boolean }[]; packs: Pack[]; ready: boolean; projects: Listed[]; open: string | null; version: string }
export interface Theme { id: number; name: string; about: string }
export interface Share { theme: number; count: number; people: number; base: number; share: number; low: number | null; high: number | null; plain: number; checked: number; kappa: number | null; alpha: number | null }
export interface Text { id: string; title: string; interviews: boolean; people: number; shares: Share[]; themes: Theme[]; passes: Record<string, number | null>; rounds: number[]; stale: number[]; coded: boolean; nothing: number; lost: number; unsure: number; sample: number; said: number; units: number; model: string }
export interface Unit { unit: number; from: number; speaker: string; question: string; text: string; clip: Clip | null; themes: number[]; marks: { theme: number; start: number; end: number }[] | null; unsure: number[] | null; fixed: boolean; said: boolean }
export interface Bars { title: string; base: number; percent: boolean; bars: { label: string; value: number; on: boolean }[] }
export interface Fact { id: string; sort: string; text: string; spec: Spec | null; p: number | null; chart: Bars | null; source: string | null; theme: number | null }
export interface Claim { id: number; text: string; by: "model" | "code" | "person"; turned: string | null; odd: string[]; lead: boolean; changed: boolean; unchecked: boolean; quotes: { text: string; english: string | null; clip: Clip | null; unit: number; source: string; speaker: string }[]; facts: Fact[] }
export interface Report { title: string; made: number; model: string; summary: { id: number; text: string }[]; sections: { aim: string; reading: string; beside: string | null; claims: Claim[] }[]; method: string[] }

/** What the engine says, asked again whenever `deps` change or `again` is called. Late answers to old questions are dropped. */
export function useAsk<T>(method: string, args: object, deps: unknown[]): [T | undefined, () => Promise<void>, string | null] {
  const [value, set] = useState<T>();
  const [problem, setProblem] = useState<string | null>(null);
  const turn = useRef(0);
  const again = useCallback(async () => {
    const mine = ++turn.current;
    try { const v = await call<T>(method, args); if (mine === turn.current) { set(v); setProblem(null); } }
    catch (e) { if (mine === turn.current) { set(undefined); setProblem((e as Error).message); } }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, deps);
  useEffect(() => { void again(); }, [again]);
  return [value, again, problem];
}
