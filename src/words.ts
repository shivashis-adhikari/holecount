import type { Job } from "./api";

const PROBLEMS: Record<string, string> = {
  key: "The key was refused. Check it in Settings.",
  credit: "The model account is out of credit.",
  missing: "The service doesn't have this model. Pick another in Settings.",
  busy: "The model service is too busy. Try again in a minute.",
  refused: "The service rejected the request. Try another model.",
  service: "The model service had a fault. Try again.",
  offline: "Can't reach the model service. Check the connection and the address.",
  declined: "The model declined to answer. Try another model.",
  empty: "There's nothing in this file.",
  address: "The address has to start with https://, or be on this computer or network.",
  nomodel: "Choose a model in Settings first.",
  stopped: "Stopped. It picks up from here.",
  running: "I'm still working. Wait, or stop me.",
  gone: "The file isn't there any more.",
  denied: "No permission to read or write there.",
  disk: "Couldn't write to the disk. Check that there's space.",
  damaged: "The file is damaged or isn't what its name says.",
  scan: "This PDF is a scan without text. Run OCR on it first.",
  kind: "This kind of file isn't supported.",
  big: "The file is too big: over 400 MB, or 4 GB for a recording.",
  second: "A project takes one survey file. Remove the other one first.",
  nosurvey: "Add a survey file first.",
  notext: "There's no text to look at.",
  closed: "No project is open.",
  notable: "There's nothing to count for this question.",
  noreport: "There's no report yet.",
  nofacts: "There's nothing to report on yet.",
  nocoding: "Nothing has been marked yet.",
  nothemes: "No themes were found.",
  nomatch: "No question in the survey fits that.",
  taken: "There's a theme with that name already.",
  weights: "That column has no usable weights.",
  sum: "The shares of a question have to add up to 100%.",
  nobody: "A target covers a group with nobody in it. Set it to 0 or merge it.",
  keychain: "The system keychain refused to store the key.",
  audio: "Can't play this recording. Save it as MP3 or M4A and add it again. AMR and WMA need ffmpeg installed.",
  speech: "The speech model didn't start. Remove it in Settings and download it again.",
  nointerviews: "Add an interview first.",
  argument: "That didn't work here.",
  kindfit: "That type doesn't fit this question's data.",
};
export const problem = (code: string) => PROBLEMS[code] ?? "Something went wrong. Try again.";

export const FAULT: Record<string, string> = { copy: "Copy of another", fast: "Too fast", straight: "Same answer down the line", rubbish: "Meaningless text", pasted: "Same text as others", machine: "Written by a chatbot", recited: "Reads like a reference text", blank: "Mostly blank" };
export const KIND: Record<string, string> = { single: "One answer", scale: "Scale", multi: "Several answers", number: "Number", text: "Open text", date: "Date", id: "Identifier", weight: "Weight", skip: "Ignore" };
export const TURNED: Record<string, string> = {
  group: "The model's sentence gave a figure for everyone as one for a few.", token: "The model's sentence cited nothing.", number: "The model's sentence typed its own figure.", cause: "The model's sentence claimed a cause.", size: "The model's sentence overstated a share.",
  significant: "The model's sentence claimed significance without a test.", time: "The model's sentence claimed a change over time.", swapped: "The model's sentence swapped two groups.", denied: "The model's sentence turned a no into a yes.", half: "The model's sentence gave one side of a comparison.", most: "The model's sentence ranked more than it was shown.", unproven: "The model's sentence went beyond the data.",
};
export const BESIDE: Record<string, string> = { agree: "The interviews say the same as the survey here.", add: "The interviews add something the survey didn't ask about.", conflict: "The interviews and the survey point in different directions here." };

const STEP: Record<string, string> = { start: "Starting", fetch: "Downloading the speech model", open: "Opening the recording", voices: "Telling the speakers apart", hear: "Writing down what they say", fix: "Looking for misheard words", translate: "Translating", brief: "Reading the brief", draft: "Finding themes", test: "Trying the themes on other text", first: "Marking the text", second: "Marking it again to compare", settle: "Settling differences", write: "Writing the report" };
export const step = (j: Job) => (STEP[j.step] ?? j.step) + (j.step === "fetch" ? `, ${count(j.done)} of ${count(j.total)} MB` : j.total > 1 ? `, ${j.done} of ${j.total}` : "");

export const count = (n: number) => n.toLocaleString("en-GB");
export const plural = (n: number, one: string, many = `${one}s`) => `${count(n)} ${n === 1 ? one : many}`;
export const percent = (x: number) => (x > 0 && x < 0.005 ? "<1%" : `${Math.round(x * 100)}%`);
export const day = (s: number) => { const d = new Date(s * 1000); return d.toLocaleDateString("en-GB", { day: "numeric", month: "short", ...(d.getFullYear() === new Date().getFullYear() ? {} : { year: "numeric" }) }); };
/** Agreement in words: Landis and Koch's bands, shortened. */
export const agreement = (k: number) => (k >= 0.8 ? "very good" : k >= 0.6 ? "good" : k >= 0.4 ? "fair" : "poor");

export const clock = (t: number) => { const s = Math.max(0, Math.floor(t)); const two = (n: number) => String(n).padStart(2, "0"); return s >= 3600 ? `${Math.floor(s / 3600)}:${two(Math.floor(s / 60) % 60)}:${two(s % 60)}` : `${Math.floor(s / 60)}:${two(s % 60)}`; };
export const long = (t: number) => { const m = Math.round(t / 60); return t < 60 ? `${Math.max(1, Math.round(t))} seconds` : m < 60 ? plural(m, "minute") : `${Math.floor(m / 60)} h${m % 60 ? ` ${m % 60} min` : ""}`; };
export const megabytes = (n: number) => (n >= 1e9 ? `${(n / 1e9).toFixed(1)} GB` : `${Math.max(1, Math.round(n / 1e6))} MB`);
export const sentence = (list: string[]) => (list.length < 2 ? list.join("") : `${list.slice(0, -1).join(", ")} and ${list[list.length - 1]}`);

/** What changed between two versions of a line, word by word. */
export function difference(a: string, b: string): { text: string; is: "same" | "out" | "in" }[] {
  const [x, y] = [a.split(/\s+/).filter(Boolean), b.split(/\s+/).filter(Boolean)];
  const t = Array.from({ length: x.length + 1 }, () => new Array<number>(y.length + 1).fill(0));
  for (let i = x.length - 1; i >= 0; i--) for (let j = y.length - 1; j >= 0; j--) t[i][j] = x[i] === y[j] ? t[i + 1][j + 1] + 1 : Math.max(t[i + 1][j], t[i][j + 1]);
  const out: { text: string; is: "same" | "out" | "in" }[] = [];
  const put = (is: "same" | "out" | "in", w: string) => { const l = out[out.length - 1]; if (l?.is === is) l.text += ` ${w}`; else out.push({ text: w, is }); };
  let [i, j] = [0, 0];
  while (i < x.length || j < y.length) {
    if (i < x.length && j < y.length && x[i] === y[j]) { put("same", x[i]); i++; j++; }
    else if (i < x.length && (j === y.length || t[i + 1][j] >= t[i][j + 1])) put("out", x[i++]);
    else put("in", y[j++]);
  }
  return out;
}
