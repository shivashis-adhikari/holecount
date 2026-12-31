import { describe, expect, it } from "vitest";
import { agreement, count, day, percent, plural, problem, step } from "./words";

describe("words", () => {
  it("formats percentages and sub-1% values", () => {
    expect(percent(0)).toBe("0%");
    expect(percent(0.002)).toBe("<1%");
    expect(percent(0.005)).toBe("1%");
    expect(percent(0.604)).toBe("60%");
    expect(percent(1)).toBe("100%");
  });

  it("formats counts and plurals", () => {
    expect(count(1234)).toBe("1,234");
    expect(plural(1, "text")).toBe("1 text");
    expect(plural(2, "text")).toBe("2 texts");
    expect(plural(1, "person", "people")).toBe("1 person");
    expect(plural(4, "person", "people")).toBe("4 people");
  });

  it("maps agreement bands and error codes", () => {
    expect(agreement(0.85)).toBe("very good");
    expect(agreement(0.65)).toBe("good");
    expect(agreement(0.45)).toBe("fair");
    expect(agreement(0.2)).toBe("poor");
    expect(problem("key")).toContain("key");
    expect(problem("unknown_code")).toBe("Something went wrong. Try again.");
  });

  it("formats job step progress and dates", () => {
    const base = { running: true, what: "code", project: "p", step: "first", text: null, done: 2, total: 5, error: null, serial: 1 };
    expect(step(base)).toBe("Marking the text, 2 of 5");
    expect(step({ ...base, step: "brief", done: 1, total: 1 })).toBe("Reading the brief");
    expect(day(1700000000)).toMatch(/14 Nov 2023|15 Nov 2023/);
  });
});
