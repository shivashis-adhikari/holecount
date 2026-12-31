//! Prints what a survey file says. facts <file.sav> [how many of each]
use holecount_engine::{findings::*, sav, tables::Survey, vars};
use std::sync::Arc;
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let mut d = sav::read(&std::fs::read(&a[1]).unwrap()).unwrap();
    vars::add_age_bands(&mut d);
    let q = vars::find(&d);
    let n = d.rows;
    let s = Survey::new(Arc::new(d), q, None, vec![true; n]);
    let t = std::time::Instant::now();
    let cut = banner(&s);
    println!("cut by {:?}; outcomes {:?}", cut, outcomes(&s).iter().map(|q| &q.id).collect::<Vec<_>>());
    let f = facts(Some(&s), &[], &cut);
    println!("{} facts in {:?}", f.len(), t.elapsed());
    for sort in [Sort::Nps, Sort::Share, Sort::Average, Sort::Battery, Sort::Gap, Sort::Driver] {
        let on: Vec<_> = f.iter().filter(|f| f.sort == sort).collect();
        println!("-- {sort:?} {}", on.len());
        for f in on.iter().take(a.get(2).and_then(|n| n.parse().ok()).unwrap_or(4)) {
            let mut t = f.text.clone();
            for (k, v) in &f.values { t = t.replace(&format!("{{{k}}}"), &v.shown); }
            println!("   {t}");
        }
    }
}
