import type { Doc, Job, Project, Said, Skip, Start } from "./api";
import { long, megabytes, plural, sentence, step } from "./words";

/** What pressing a button in the chat does. */
export type Do =
  | { run: object } | { go: "files" | "talk" | "themes" | "report" } | { pick: true } | { settings: true } | { skip: Skip }
  | { settle: boolean } | { read: true } | { save: "word" | "slides" } | { stop: true };
export interface Reply { text: string; do: Do; main?: boolean }
export interface Turn { say: string; list?: string[]; replies: Reply[]; /** What typing means now. */ typing: "question" | "aims"; busy?: boolean }

const go = (text: string, view: "files" | "talk" | "themes" | "report", main = false): Reply => ({ text, do: { go: view }, main });
const run = (text: string, what: string, more: object = {}, main = true): Reply => ({ text, do: { run: { what, ...more } }, main });
const skip = (text: string, what: Skip): Reply => ({ text, do: { skip: what } });

export const skipped = (chat: Said[]) => new Set(chat.flatMap((s) => (s.skip ? [s.skip] : [])));
export const unheard = (p: Project): Doc[] => p.docs.filter((d) => d.kind === "audio" && !d.talk);

/** The one thing to do now. Everything it needs is in the project, so closing the app loses nothing. */
export function next(p: Project, start: Start, chat: Said[], job?: Job): Turn {
  const turn = (say: string, replies: Reply[], more: Partial<Turn> = {}): Turn => ({ say, replies, typing: "question", ...more });
  if (job?.running) return turn(step(job), [{ text: "Stop", do: { stop: true } }], { busy: true });

  const no = skipped(chat);
  const auto = start.settings.auto;
  const pick: Reply = { text: "Choose files", do: { pick: true }, main: true };
  if (!p.survey && !p.docs.length) return turn("Drop your files here. Recordings, transcripts, survey data, the study brief.", [pick]);

  const quiet = unheard(p);
  if (quiet.length && !no.has("hear")) {
    const need = start.packs.filter((x) => (x.id === "voices" || x.id === start.settings.ears) && !x.here).reduce((n, x) => n + x.size, 0);
    const what = auto && p.ready ? "auto" : "hear";
    return turn(
      `${plural(quiet.length, "recording")}, ${long(quiet.reduce((n, d) => n + d.secs, 0))}. ${need ? `I have to download the speech model first, ${megabytes(need)}, one time. ` : ""}How many people talk in ${quiet.length === 1 ? "it" : "each one"}?`,
      [...[2, 3, 4].map((people) => run(String(people), what, { people }, false)), run("Not sure", what, { people: 0 }, false), skip("Later", "hear")],
    );
  }

  const talks = p.docs.filter((d) => d.talk);
  const waiting = talks.reduce((n, d) => n + d.talk!.waiting, 0);
  if (waiting) return turn(`I'd change ${plural(waiting, "line")}. Take the changes?`, [go("Show me", "talk", true), { text: "Take all", do: { settle: true } }, { text: "Take none", do: { settle: false } }]);

  const texts = p.texts.filter((t) => t.on);
  if (!p.ready && !no.has("key") && (talks.length || texts.length)) return turn(`${talks.length ? "To fix misheard words, find themes and answer questions" : "To find themes and answer questions"} I need an AI model. Paste an API key in Settings, or run one on this computer.`, [{ text: "Open Settings", do: { settings: true }, main: true }, skip("Go on without", "key")]);
  if (auto && p.ready && !p.report) return turn("Ready. I'll stop when the report is written.", [run("Do it all", "auto")]);

  const raw = talks.filter((d) => !d.talk!.fixed);
  if (raw.length && p.ready && !no.has("fix")) return turn(`Speech models mishear words. Want ${start.settings.model} to look for mistakes in ${raw.length === 1 ? "the transcript" : `all ${raw.length}`}? You see each change first.`, [run("Find mistakes", "fix"), go("Read it myself", "talk"), skip("Skip", "fix")]);
  const unread = talks.filter((d) => !d.talk!.checked);
  if (unread.length) return turn(`${unread.length === 1 ? "One transcript" : `${unread.length} transcripts`} to check. Listen where it looks odd, and see that the names are on the right people.`, [go("Open", "talk", true), { text: "They're fine", do: { read: true } }]);

  if (!p.aims.length && !p.brief && !no.has("aims")) return turn("What do you want to find out? One question per line.", [skip("You decide", "aims")], { typing: "aims" });

  if (p.ready) {
    const blank = texts.filter((t) => !t.themes);
    if (blank.length) return turn(`${sentence(blank.map((t) => `${plural(t.units, t.interviews ? "passage" : "answer")} in ${t.interviews ? "the interviews" : `“${t.title}”`}`))}. Look for themes?`, [run("Find themes", "themes"), run("Go straight to the report", "all", {}, false)]);
    const fresh = texts.filter((t) => !t.coded || t.stale || t.waiting);
    if (fresh.length) {
      const first = fresh.some((t) => !t.coded);
      const n = fresh.reduce((k, t) => k + (t.coded && !t.stale ? t.waiting : t.units), 0);
      return turn(first ? "These are the themes I found. Change what's off, then I'll mark where each one comes up." : `${plural(n, "piece")} of text changed or came in since the last time.`, [run("Mark the text", "code"), go("Change themes", "themes")], { list: first ? fresh.flatMap((t) => t.names) : undefined });
    }
    const unchecked = texts.find((t) => t.coded && t.said < Math.min(30, t.units));
    if (unchecked && !p.report && !no.has("check")) return turn("Marked. Tag a few yourself without seeing mine, and the report can say how far to trust me.", [go("Tag a few", "themes", true), skip("Skip", "check")]);
  }
  if (!p.report) return turn("Ready to write the report.", [run("Write it", "all"), go("Look at the files", "files")]);
  return turn(`The report is written.${p.ready ? " Ask me anything about the data." : ""}`, [go("Read it", "report", true), { text: "Save as Word", do: { save: "word" } }, { text: "Save as slides", do: { save: "slides" } }, { text: "Add files", do: { pick: true } }]);
}

/** What to say when a run ends well. */
export const finished = (what: string, p: Project): string | null => {
  switch (what) {
    case "hear": return `Transcribed ${plural(p.docs.filter((d) => d.talk).length, "recording")}.`;
    case "fix": { const n = p.docs.reduce((k, d) => k + (d.talk?.waiting ?? 0), 0); return n ? null : "Read it through. Nothing to change."; }
    case "english": return "Translated.";
    case "code": return "Marked the text.";
    default: return null;
  }
};
