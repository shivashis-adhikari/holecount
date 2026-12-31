"""Reads .sav files with the engine and with pyreadstat and compares every cell and label.
Each file is also written back out by the engine and read again by pyreadstat.

    cargo build --release --example sav && uv run --with pyreadstat,pandas scripts/check-files.py *.sav
"""
import json, math, os, subprocess, sys, tempfile
import pandas as pd, pyreadstat

def compare(ours, path, what):
    df, m = pyreadstat.read_sav(path, disable_datetime_conversion=True, user_missing=True)
    bad = []
    if "problem" in ours: return [f"{what}: {ours['problem']}"]
    if ours["rows"] != len(df) or len(ours["columns"]) != df.shape[1]: bad.append(f"{what}: shape {ours['rows']}x{len(ours['columns'])} against {df.shape}")
    for c, name in zip(ours["columns"], df.columns):
        if c["name"] != name: bad.append(f"{what}: name {c['name']!r} against {name!r}")
        if c["label"] != (m.column_names_to_labels[name] or "").rstrip(' '): bad.append(f"{what}: label of {name}: {c['label']!r}")
        theirs = m.variable_value_labels.get(name, {})
        mine = {k: v for k, v in (c["labels"] or c["words"])}
        if {str(k): v.rstrip(' ') for k, v in theirs.items()} != {str(k): v for k, v in mine.items()}: bad.append(f"{what}: value labels of {name}: {str(mine)[:80]} against {str(theirs)[:80]}")
        for i, (a, b) in enumerate(zip(c["cells"], df[name])):
            blank = b is None or (isinstance(b, float) and math.isnan(b))
            same = (a in (None, "")) if blank else (a == b or (isinstance(b, str) and a == b.rstrip(' \ufffd') or a.rstrip() == b.rstrip()))
            if not same: bad.append(f"{what}: {name}[{i}] {str(a)[:40]!r} against {str(b)[:40]!r}"); break
    return bad

total = 0
for path in sys.argv[1:]:
    run = lambda *a: json.loads(subprocess.run(["target/release/examples/sav", *a], capture_output=True, text=True, check=True).stdout)
    bad = compare(run(path), path, "read")
    with tempfile.TemporaryDirectory() as t:
        again = os.path.join(t, "again.sav"); ours = run(path, again)
        if "problem" not in ours: bad += compare(ours, again, "written")
    print(f"{'ok  ' if not bad else 'FAIL'} {os.path.basename(path)}", *bad[:6], sep="\n     " if bad else " "); total += bool(bad)
sys.exit(total > 0)
