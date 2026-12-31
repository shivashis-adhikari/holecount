//! What the quality checks say about a file, and how a transcript is divided.
use std::sync::Arc;
use holecount_engine::{docs, quality, sav, tables::Survey, vars};

fn main() {
    for path in std::env::args().skip(1) {
        let b = std::fs::read(&path).unwrap();
        println!("== {path}");
        if !path.ends_with("sav") {
            let p = docs::paragraphs(&path, &b).unwrap();
            let t = docs::turns(&p);
            let u = docs::passages(&t);
            println!("{:?} {} paragraphs, {} turns, {} asked, {} passages", docs::role(&path, &p, &t), p.len(), t.len(), t.iter().filter(|t| t.asks).count(), u.len());
            for x in u.iter().skip(3).take(2) { println!("  [{}] Q {} | {}", x.speaker, holecount_engine::text::short(&x.question, 60), holecount_engine::text::short(&x.text, 90)); }
            continue;
        }
        let d = Arc::new(sav::read(&b).unwrap());
        let n = d.rows;
        let t = std::time::Instant::now();
        let s = Survey::new(d.clone(), vars::find(&d), None, vec![true; n]);
        let r = quality::check(&s);
        let mut by = std::collections::BTreeMap::new();
        for f in &r.flags { by.entry(f.fault).or_insert(vec![]).push(f); }
        println!("{n} people, checks {:?}, median {:?}, suggested {} in {:?}", r.checks, r.median_time, r.suggested.len(), t.elapsed());
        for (k, v) in by { println!("  {k:?} {}: {}", v.len(), v.iter().step_by((v.len() / 6).max(1)).map(|f| format!("{}:{}", f.row + 1, f.detail)).collect::<Vec<_>>().join(" | ")); }
    }
}
