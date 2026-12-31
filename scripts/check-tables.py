"""Recounts the engine's tables with pandas, SciPy and statsmodels from the raw file, and compares every cell and letter.

    cargo build --release --example tables && uv run --with pyreadstat,pandas,scipy,statsmodels scripts/check-tables.py file.sav weighted Q6 Q7
"""
import json, math, subprocess, sys
import numpy as np, pyreadstat
from scipy import stats as st
from statsmodels.stats.weightstats import DescrStatsW

path, how, *banner = sys.argv[1:]
run = subprocess.run(["target/release/examples/tables", path, how, *banner], capture_output=True, text=True, check=True); print(run.stderr.strip())
df, _ = pyreadstat.read_sav(path, disable_datetime_conversion=True, user_missing=True)
n = len(df); w = 0.4 + ((np.arange(n) * 7919) % 100) / 60 if how == "weighted" else np.ones(n)
cells = letters = wrong = 0
def bad(*a):
    global wrong; wrong += 1
    if wrong < 12: print("DIFFERS", *a)
def eff(m): return w[m].sum() ** 2 / (w[m] ** 2).sum() if m.any() else 0
def test(p1, e1, p2, e2):
    p = (p1 * e1 + p2 * e2) / (e1 + e2)
    if p <= 0 or p >= 1: return 1
    if min(p, 1 - p) * min(e1, e2) < 5:
        r = lambda x: int(math.floor(x + .5)); a, b, c, d = r(p1 * e1), r(e1), r(p2 * e2), r(e2); return st.fisher_exact([[a, b - a], [c, d - c]])[1]
    return 2 * st.t.sf(abs(p1 - p2) / math.sqrt(p * (1 - p) * (1 / e1 + 1 / e2)), e1 + e2 - 2)
def name(i): return chr(65 + i) if i < 26 else chr(64 + i // 26) + chr(65 + i % 26)
def column(c, multi):
    v = df[c].to_numpy(float).copy()
    for r in _.missing_ranges.get(c, []): v[(v >= r["lo"]) & (v <= r["hi"])] = np.nan
    if multi:
        for k, l in _.variable_value_labels.get(c, {}).items():
            if l.strip().lower() in ("not answered", "no information", "no answer"): v[v == k] = np.nan
    return v
for x in json.loads(run.stdout):
    t, codes = x["table"], x["codes"]; raw = [column(c, x["kind"] == "multi") for c in x["columns"]]
    if x["kind"] == "multi":
        base = np.any([~np.isnan(r) for r in raw], axis=0); given = [raw[c["column"]] == c["value"] for c in codes]
        if all(np.all(np.isnan(r) | (r == c["value"])) for r, c in zip(raw, codes)) or any(c["label"].lower().startswith(("none", "geen", "ik zoek geen")) and not c["label"].lower().startswith("ik zoek") for c in codes): base &= np.any(given, axis=0)
        val = None
    elif x["kind"] == "number":
        out = [c["value"] for c in codes]; val = np.where(np.isin(raw[0], out), np.nan, raw[0]); base = ~np.isnan(val); given = []
    else:
        ok = [c["value"] for c in codes if c["part"] != "missing"]; base = np.isin(raw[0], ok); given = [raw[0] == c["value"] for c in codes]
        val = None
        if x["kind"] == "scale":
            val = np.full(n, np.nan)
            for c in codes:
                if c["part"] == "answer": val[raw[0] == c["value"]] = c["rank"]
    masks = []
    for c in t["columns"]:
        if c["question"] is None: masks.append(base); continue
        v = df[c["question"]].to_numpy(float); labels = _.variable_value_labels[c["question"]]
        masks.append(base & (v == next(k for k, l in labels.items() if l.strip() == c["label"])))
    for c, m in zip(t["columns"], masks):
        if c["n"] != m.sum() or abs(c["effective"] - eff(m)) > 1e-6: bad(t["title"][:40], c["label"], "base", c["n"], m.sum())
    for r in t["rows"]:
        if r["kind"] in ("answer", "net"):
            g = np.any([given[k] for k in r["codes"]], axis=0); v = [w[m & g].sum() / w[m].sum() if m.any() else None for m in masks]
        elif r["kind"] == "mean" and val is not None:
            ds = [DescrStatsW(val[m & ~np.isnan(val)], w[m & ~np.isnan(val)]) if (m & ~np.isnan(val)).sum() > 1 else None for m in masks]; v = [d.mean if d else None for d in ds]
        else: continue
        for i, (cell, want) in enumerate(zip(r["cells"], v)):
            cells += 1
            if (cell["value"] is None) != (want is None) or want is not None and abs(cell["value"] - want) > 1e-9: bad(t["title"][:40], r["label"], t["columns"][i]["label"], cell["value"], want)
        for i in range(1, len(masks)):
            hi = ""
            for j in range(1, len(masks)):
                if i == j or t["columns"][i]["question"] != t["columns"][j]["question"] or v[i] is None or v[j] is None or v[i] <= v[j]: continue
                if r["kind"] == "mean":
                    a, b = [(m & ~np.isnan(val)) for m in (masks[i], masks[j])]
                    if a.sum() < 30 or b.sum() < 30: continue
                    s = lambda m, d: d.var * eff(m) / (eff(m) - 1)
                    p = st.ttest_ind_from_stats(v[i], s(a, ds[i]) ** .5, eff(a), v[j], s(b, ds[j]) ** .5, eff(b), equal_var=False).pvalue
                else:
                    if masks[i].sum() < 30 or masks[j].sum() < 30: continue
                    p = test(v[i], eff(masks[i]), v[j], eff(masks[j]))
                if p < .05: hi += name(j - 1)
                elif p < .1: hi += name(j - 1).lower()
            letters += 1
            if hi != r["cells"][i]["higher"]: bad(t["title"][:40], r["label"], t["columns"][i]["label"], "letters", r["cells"][i]["higher"], "want", hi)
print(f"{path.split('/')[-1]} {how}: {cells} cells and {letters} sets of letters, {wrong} differ"); sys.exit(wrong > 0)
