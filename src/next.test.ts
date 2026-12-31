import { describe, expect, it } from "vitest";
import type { Doc, Job, Project, Said, Start, TextInfo } from "./api";
import { next } from "./next";
import { clock, difference, long, megabytes } from "./words";

const start = (more: object = {}, settings: object = {}) => ({ settings: { ears: "nepali", auto: false, model: "m", ...settings }, packs: [{ id: "voices", size: 34e6, here: true }, { id: "nepali", size: 480e6, here: true }], ...more }) as unknown as Start;
const doc = (more: object = {}): Doc => ({ id: 1, name: "a.m4a", kind: "audio", words: 0, people: 0, passages: 0, group: "", secs: 600, talk: null, ...more });
const heard = (more: object = {}) => doc({ talk: { lines: 9, waiting: 0, fixed: false, missed: 0, checked: false, english: false, asker: true, ...more } });
const text = (more: object = {}) => ({ id: "interviews", title: "Interviews", interviews: true, on: true, units: 40, themes: 0, names: [], coded: false, stale: false, waiting: 0, sample: 0, said: 0, ...more }) as unknown as TextInfo;
const project = (more: object = {}) => ({ docs: [], texts: [], aims: ["why"], survey: null, brief: false, ready: true, report: null, ...more }) as unknown as Project;
const ask = (p: object, chat: Said[] = [], s = start()) => { const t = next(project(p), s, chat); return [t.say, t.replies.map((r) => r.text).join(" / ")]; };
const no = (skip: Said["skip"]): Said => ({ by: "me", text: "", skip });

describe("what the chat asks next", () => {
  it("goes through the work in order", () => {
    expect(ask({})[1]).toBe("Choose files");
    expect(ask({ docs: [doc()] })).toEqual(["1 recording, 10 minutes. How many people talk in it?", "2 / 3 / 4 / Not sure / Later"]);
    expect(ask({ docs: [heard()] })[1]).toBe("Find mistakes / Read it myself / Skip");
    expect(ask({ docs: [heard({ fixed: true, waiting: 3 })] })[1]).toBe("Show me / Take all / Take none");
    expect(ask({ docs: [heard({ fixed: true })] })[1]).toBe("Open / They're fine");
    const read = heard({ fixed: true, checked: true });
    expect(next(project({ docs: [read], texts: [text()], aims: [] }), start(), []).typing).toBe("aims");
    expect(ask({ docs: [read], texts: [text()] })[1]).toContain("Find themes");
    expect(ask({ docs: [read], texts: [text({ themes: 2, names: ["Road", "Medicine"] })] })[1]).toBe("Mark the text / Change themes");
    expect(ask({ docs: [read], texts: [text({ themes: 2, coded: true })] })[1]).toBe("Tag a few / Skip");
    expect(ask({ docs: [read], texts: [text({ themes: 2, coded: true })] }, [no("check")])[1]).toContain("Write it");
    expect(ask({ docs: [read], texts: [text({ themes: 2, coded: true })], report: {} })[1]).toContain("Read it");
    expect(ask({ docs: [read], texts: [text({ themes: 2, coded: true, waiting: 4 })], report: {} })[0]).toContain("4 pieces");
  });
  it("says how big the download is, and only when it's needed", () => {
    const missing = start({ packs: [{ id: "voices", size: 34e6, here: true }, { id: "nepali", size: 480e6, here: false }, { id: "whisper", size: 1e9, here: false }] });
    expect(ask({ docs: [doc()] }, [], missing)[0]).toContain("480 MB");
    expect(ask({ docs: [doc()] })[0]).not.toContain("download");
  });
  it("works without a model, and takes no for an answer", () => {
    const p = { docs: [heard()], texts: [text()], ready: false };
    expect(ask(p)[1]).toBe("Open Settings / Go on without");
    expect(ask(p, [no("key")])[1]).toBe("Open / They're fine");
    expect(ask({ ...p, docs: [heard({ checked: true })] }, [no("key")])[1]).toContain("Write it");
    expect(ask({ docs: [heard()] }, [no("fix")])[1]).toBe("Open / They're fine");
  });
  it("asks once when told to just do it", () => {
    const s = start({}, { auto: true });
    expect(next(project({ docs: [doc()] }), s, []).replies[0].do).toEqual({ run: { what: "auto", people: 2 } });
    expect(ask({ docs: [heard()], texts: [text()] }, [], s)[1]).toBe("Do it all");
    expect(ask({ docs: [heard({ checked: true, fixed: true })], texts: [text({ themes: 1, coded: true })], report: {} }, [], s)[1]).toContain("Read it");
  });
  it("only offers to stop while working", () => {
    const t = next(project({ docs: [doc()] }), start(), [], { running: true, step: "fetch", done: 20, total: 500 } as Job);
    expect([t.say, t.replies.length, t.busy]).toEqual(["Downloading the speech model, 20 of 500 MB", 1, true]);
  });
});

describe("transcripts", () => {
  it("shows what a correction changes", () => {
    expect(difference("मेरो तोलमा घर छन्", "मेरो टोलमा घर छन्")).toEqual([{ text: "मेरो", is: "same" }, { text: "तोलमा", is: "out" }, { text: "टोलमा", is: "in" }, { text: "घर छन्", is: "same" }]);
    const parts = difference("a b c d", "x b d e");
    expect(parts.filter((p) => p.is !== "in").map((p) => p.text).join(" ")).toBe("a b c d");
    expect(parts.filter((p) => p.is !== "out").map((p) => p.text).join(" ")).toBe("x b d e");
  });
  it("words times and sizes", () => {
    expect([clock(65), clock(3725)]).toEqual(["1:05", "1:02:05"]);
    expect([long(40), long(60), long(5400)]).toEqual(["40 seconds", "1 minute", "1 h 30 min"]);
    expect([megabytes(515e6), megabytes(1.04e9)]).toEqual(["515 MB", "1.0 GB"]);
  });
});
