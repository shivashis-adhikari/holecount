//! Every table of a survey file by a few banner questions, as JSON, for `scripts/check-tables.py`.
use std::sync::Arc;
use holecount_engine::{sav, tables::*, vars};
use serde_json::json;

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let d = Arc::new(sav::read(&std::fs::read(&a[0]).unwrap()).unwrap());
    let q = vars::find(&d);
    let n = d.rows;
    // uneven but repeatable weights
    let w = (a[1] == "weighted").then(|| (0..n).map(|i| 0.4 + ((i * 7919) % 100) as f64 / 60.0).collect());
    let started = std::time::Instant::now();
    let s = Survey::new(d, q, w, vec![true; n]);
    let tables: Vec<_> = s.questions.iter().filter(|q| q.closed() || q.kind == vars::Kind::Number).filter_map(|q| build(&s, &Spec { question: q.id.clone(), banner: a[2..].to_vec(), ..Spec::default() })).map(|t| {
        let q = s.question(&t.spec.question).unwrap();
        json!({ "table": t, "columns": q.columns, "codes": q.codes, "kind": q.kind })
    }).collect();
    eprintln!("{} tables in {:?}", tables.len(), started.elapsed());
    println!("{}", json!(tables));
}
