import { Play, Square } from "lucide-react";
import { useEffect, useState } from "react";
import { type Clip, call } from "./api";
import { useTry } from "./ui";

/** One recording plays at a time, wherever it was started. */
const audio = new Audio();
let turn = 0;
let at = "";
const heard = new Set<(at: string) => void>();
const now = (key: string) => { at = key; heard.forEach((f) => f(key)); };
const kept = new Map<string, Promise<string>>();
const load = (c: Clip) => {
  const key = c.join();
  if (!kept.has(key)) {
    if (kept.size > 12) kept.delete(kept.keys().next().value!);
    const got = call<string>("clip", { id: c[0], from: c[1], to: c[2] });
    got.catch(() => kept.delete(key));
    kept.set(key, got);
  }
  return kept.get(key)!;
};

export function stopSound() { turn++; audio.pause(); now(""); }
/** Plays a stretch. True if it got to the end, false if something else took over. */
export async function play(c: Clip, then?: Clip): Promise<boolean> {
  const mine = ++turn;
  now(c.join());
  try {
    const wav = await load(c);
    if (mine !== turn) return false;
    if (then) void load(then).catch(() => {});
    audio.src = `data:audio/wav;base64,${wav}`;
    audio.playbackRate = speed;
    await audio.play();
    await new Promise<void>((done) => { audio.onended = () => done(); audio.onpause = () => { if (!audio.ended) done(); }; });
  } catch (e) { if (mine === turn) now(""); throw e instanceof DOMException ? new Error("audio") : e; }
  if (mine !== turn) return false;
  now("");
  return true;
}
let speed = 1;
export const setSpeed = (s: number) => { speed = s; audio.playbackRate = s; };

export function usePlaying() {
  const [on, set] = useState(at);
  useEffect(() => { heard.add(set); return () => { heard.delete(set); }; }, []);
  return on;
}

export function PlayButton({ clip, label = "Listen" }: { clip: Clip; label?: string }) {
  const attempt = useTry();
  const on = usePlaying() === clip.join();
  return <button className="icon play" aria-label={on ? "Stop" : label} title={on ? "Stop" : label} onClick={() => (on ? stopSound() : void attempt(() => play(clip)))}>{on ? <Square size={11} fill="currentColor" /> : <Play size={12} fill="currentColor" />}</button>;
}
