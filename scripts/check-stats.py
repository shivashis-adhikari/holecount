"""Runs the engine's statistics against SciPy and statsmodels on random cases.

    cargo build --release --example stats && uv run --with scipy,statsmodels,numpy scripts/check-stats.py
"""
import json, math, subprocess, sys
import numpy as np
from scipy import stats as st
from statsmodels.stats.multitest import multipletests
from statsmodels.stats.oneway import anova_oneway
from statsmodels.stats.proportion import proportion_confint
from statsmodels.stats.inter_rater import cohens_kappa

rng = np.random.default_rng(int(sys.argv[1]) if len(sys.argv) > 1 else 1)
cases = []
def add(f, a, want): cases.append((f, a, want))
u = rng.uniform

for _ in range(2000):
    t, df = u(-9, 9), u(2, 5000); add("t", [t, df], 2 * st.t.sf(abs(t), df))
    x, k = u(0, 90), int(rng.integers(1, 40)); add("chi2", [x, k], st.chi2.sf(x, k))
    f, a, b = u(0, 12), u(1, 20), u(3, 3000); add("f", [f, a, b], st.f.sf(f, a, b))
    n1, n2 = rng.integers(2, 60, 2); a, b = rng.integers(0, n1 + 1), rng.integers(0, n2 + 1)
    add("fisher", [int(a), int(n1), int(b), int(n2)], st.fisher_exact([[a, n1 - a], [b, n2 - b]])[1])
    # weighted columns that may overlap, straight from the definition
    e1, e2 = u(60, 900, 2); p1, p2 = u(.15, .85, 2); e0 = float(rng.choice([0, u(0, min(e1, e2) * .8)]))
    p = (p1 * e1 + p2 * e2) / (e1 + e2); z = (p1 - p2) / math.sqrt(p * (1 - p) * (1 / e1 + 1 / e2 - 2 * e0 / (e1 * e2)))
    add("prop", [p1, e1, p2, e2, e0], 2 * st.t.sf(abs(z), e1 + e2 - e0 - 2))
    m1, m2 = u(1, 10, 2); v1, v2 = u(.2, 6, 2); n1, n2 = map(int, rng.integers(5, 400, 2))
    add("means", [m1, v1, n1, m2, v2, n2], st.ttest_ind_from_stats(m1, v1**.5, n1, m2, v2**.5, n2, equal_var=False).pvalue)
    q = u(.001, .999); add("tq", [q, df], st.t.ppf(q, df))
for _ in range(500):
    c = rng.integers(1, 80, (rng.integers(2, 7), rng.integers(2, 7)))
    chi = st.chi2_contingency(c, correction=False); add("crosstab", [c.tolist(), 1.0], [chi.pvalue, st.contingency.association(c, "cramer")])
    p = (u(0, 1, rng.integers(2, 60)) ** 3).tolist()
    add("bh", [p], multipletests(p, method="fdr_bh")[1].tolist()); add("holm", [p], multipletests(p, method="holm")[1].tolist())
    g = [(u(1, 7), u(.3, 4), int(rng.integers(5, 200))) for _ in range(rng.integers(2, 7))]
    m, v, n = map(np.array, zip(*g)); w = n / v; mean = (w * m).sum() / w.sum(); k = len(g)
    h = ((1 - w / w.sum()) ** 2 / (n - 1)).sum(); F = (w * (m - mean) ** 2).sum() / (k - 1) / (1 + 2 * (k - 2) / (k * k - 1) * h)
    add("anova", [g], st.f.sf(F, k - 1, (k * k - 1) / (3 * h)))
    s, n = u(0, 1), int(rng.integers(5, 2000)); s = round(s * n) / n
    add("wilson", [s, n], list(proportion_confint(round(s * n), n, method="wilson")))
    a = rng.integers(0, 2, 60); b = np.where(u(0, 1, 60) < .8, a, 1 - a)
    if 0 < a.sum() < 60 and 0 < b.sum() < 60:
        tab = [[((a == i) & (b == j)).sum() for j in (0, 1)] for i in (0, 1)]
        ones = a.sum() + b.sum(); N = 120; al = 1 - (N - 1) * 2 * (a != b).sum() / (2 * ones * (N - ones))
        add("kappa", [a.tolist(), b.tolist()], [cohens_kappa(tab).kappa, al])
for _ in range(500):
    # rounded, so that there are ties; a weight of 2 is the same as being there twice
    n = int(rng.integers(8, 300)); x = rng.normal(size=n).round(1); y = (x * u(-1, 1) + rng.normal(size=n)).round(1); w = np.ones(n)
    r = st.spearmanr(x, y); add("spearman", [x.tolist(), y.tolist(), w.tolist()], [r.statistic, r.pvalue])
for _ in range(60):
    # with every order averaged, relative weights should be close to the R² each item adds
    k, n = int(rng.integers(2, 6)), 400
    z = rng.normal(size=(n, k)) + rng.normal(size=(n, 1)) * u(0, 1); y = z @ u(0, 1, k) + rng.normal(size=n); w = u(.3, 2, n)
    W = w / w.sum(); zs = (z - W @ z) / np.sqrt(W @ (z - W @ z) ** 2); ys = (y - W @ y) / math.sqrt(W @ (y - W @ y) ** 2)
    Rx = zs.T @ (W[:, None] * zs); ry = zs.T @ (W * ys); r2 = float(ry @ np.linalg.solve(Rx, ry))
    ev, Q = np.linalg.eigh(Rx); L = Q @ np.diag(ev**.5) @ Q.T; raw = (L**2) @ (np.linalg.solve(L, ry) ** 2)
    add("drivers", [z.T.tolist(), y.tolist(), w.tolist()], [(raw / raw.sum()).tolist(), r2])
    g = [rng.integers(0, 3, 300).tolist(), rng.integers(0, 4, 300).tolist()]; t = [rng.dirichlet([9] * 3).tolist(), rng.dirichlet([9] * 4).tolist()]
    add("rake", [g, t], None)

out = subprocess.run(["target/release/examples/stats"], input="\n".join(json.dumps({"f": f, "a": a}) for f, a, _ in cases), capture_output=True, text=True, check=True).stdout.splitlines()
assert len(out) == len(cases), (len(out), len(cases))
worst, wrong = {}, 0
flat = lambda v: np.concatenate([np.ravel(np.array(x, float)) for x in v]) if isinstance(v, list) and any(isinstance(x, list) for x in v) else np.ravel(np.array(v, float))
for (f, a, want), line in zip(cases, out):
    got = json.loads(line)
    if f == "rake":
        w = np.array(got); off = max(abs(w[np.array(g) == c].sum() / w.sum() - t[c]) for g, t in zip(*a) for c in range(len(t)))
    elif got is None: off = float("inf")
    else: off = float(np.max(np.abs(flat(got) - flat(want)) / np.maximum(1e-4, np.abs(flat(want)))))
    n, w = worst.get(f, (0, 0)); worst[f] = (n + 1, max(w, off))
    if off > 1e-5:
        wrong += 1
        if wrong <= 8: print("DIFFERS", f, str(a)[:140], "want", str(want)[:80], "got", str(got)[:80])
for f, (n, w) in worst.items(): print(f"{f:9} {n:5} cases, largest relative difference {w:.1e}")
print(f"{len(cases)} cases, {wrong} differ"); sys.exit(wrong > 0)
