//! Prints a survey file as JSON for `scripts/check-files.py`; with a second path, writes it back out as .sav first.
use holecount_engine::data::Cells;
use holecount_engine::{sav, sheet};
use serde_json::json;

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let b = std::fs::read(&a[0]).unwrap();
    let read = |b: &[u8], path: &str| if path.ends_with("sav") { sav::read(b) } else if path.ends_with("csv") { sheet::csv(b) } else { sheet::excel(b) };
    let mut d = match read(&b, &a[0]) { Ok(d) => d, Err(p) => { println!("{}", json!({ "problem": p.0 })); return; } };
    if let Some(out) = a.get(1) {
        std::fs::write(out, sav::write(&d)).unwrap();
        d = sav::read(&std::fs::read(out).unwrap()).unwrap();
    }
    let columns: Vec<_> = d.columns.iter().map(|c| json!({
        "name": c.name, "label": c.label, "labels": c.labels, "words": c.words, "date": c.date,
        "cells": match &c.cells { Cells::Number(v) => json!(v), Cells::Text(v) => json!(v) },
    })).collect();
    println!("{}", json!({ "rows": d.rows, "columns": columns, "weight": d.weight, "sets": d.sets.iter().map(|s| json!([s.name, s.label, s.columns, s.counted])).collect::<Vec<_>>() }));
}
