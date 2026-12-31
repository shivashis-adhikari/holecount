//! Codes texts that people have coded already and reports how often they agree.
//! coding <gold.json> <model> <n> [draft]   with HOLECOUNT_KEY and HOLECOUNT_URL set
//! gold.json: { question, interviews, themes: [[name, about]], units: [[text, question, from, [theme numbers]]] }
use holecount_engine::{coding::*, model::Server, stats, store::{Book, Desk}};
use std::sync::atomic::AtomicBool;

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let g: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&a[1]).unwrap()).unwrap();
    let n: usize = a[3].parse().unwrap();
    let list = g["units"].as_array().unwrap();
    let mut pick: Vec<usize> = (0..list.len()).collect();
    shuffle(&mut pick, 3);
    pick.truncate(n);
    let units: Vec<Unit> = pick.iter().map(|&i| Unit { text: list[i][0].as_str().unwrap().into(), question: list[i][1].as_str().unwrap().into(), from: list[i][2].as_u64().unwrap() as usize, ..Default::default() }).collect();
    let gold: Vec<Vec<u32>> = pick.iter().map(|&i| list[i][3].as_array().unwrap().iter().map(|t| t.as_u64().unwrap() as u32 + 1).collect()).collect();
    let model = Server::new(&std::env::var("HOLECOUNT_URL").unwrap(), &a[2], std::env::var("HOLECOUNT_KEY").ok());
    let cache = std::env::var("HOLECOUNT_CACHE").unwrap_or(":memory:".into());
    let book = Book::open(cache.as_ref()).unwrap();
    let before = book.spent();
    let began = std::time::Instant::now();
    let stop = AtomicBool::new(false);
    let d = Desk { book: &book, model: &model, stop: &stop, step: "", tell: &move |step, a, b| if std::env::var("LOUD").is_ok() { eprintln!("{:6.1?} {step} {a}/{b}", began.elapsed()) } };
    let s = Source { question: g["question"].as_str().unwrap(), aims: "", interviews: g["interviews"].as_bool().unwrap(), language: "English" };
    let mut c = Coding::default();
    let start = std::time::Instant::now();
    let drafting = a.get(4).is_some_and(|x| x == "draft");
    if drafting { if let Err(e) = draft(&d, &s, &units, &mut c) { println!("draft: {e:?}"); return; } }
    else { for t in g["themes"].as_array().unwrap() { c.add(t[0].as_str().unwrap(), t[1].as_str().unwrap()); } }
    let all = c.themes.clone();
    if let Err(e) = code(&d, &s, &units, &mut c, &[]) { println!("code: {e:?}"); return; }
    let after = book.spent();
    println!("{} units, {:.0?}, {} requests, {} in, {} out; rounds {:?}; lost {}, unsure {}", units.len(), start.elapsed(), after.0 - before.0, after.1 - before.1, after.2 - before.2, c.rounds, c.coded.iter().filter(|c| c.lost).count(), c.coded.iter().map(|c| c.unsure.len()).sum::<usize>());
    let evidence: Vec<_> = c.coded.iter().enumerate().flat_map(|(i, c)| c.marks.iter().map(move |m| (i, m))).collect();
    println!("{} marks, all inside the text: {}", evidence.len(), evidence.iter().all(|(i, m)| units[*i].text.get(m.start..m.end).is_some_and(|t| !t.is_empty())));
    if drafting {
        for t in &c.themes {
            let on: Vec<usize> = (0..units.len()).filter(|&i| c.ai(i, t.id)).collect();
            println!("{:4} k={:.2} {} | {}\n       e.g. {}", on.len(), c.passes.get(&t.id).unwrap_or(&f64::NAN), t.name, t.about, on.first().map_or(String::new(), |&i| { let m = c.coded[i].marks.iter().find(|m| m.theme == t.id).unwrap(); units[i].text[m.start..m.end].chars().take(110).collect() }));
        }
        let none = c.coded.iter().filter(|c| c.marks.is_empty() && !c.nothing && !c.lost).count();
        println!("no theme: {none}, nothing said: {}", c.coded.iter().filter(|c| c.nothing).count());
        return;
    }
    let (mut tp, mut fp, mut fn_) = (0, 0, 0);
    for t in &all {
        let (x, y): (Vec<bool>, Vec<bool>) = (0..units.len()).map(|i| (c.ai(i, t.id), gold[i].contains(&t.id))).unzip();
        let k = |a: bool, b: bool| x.iter().zip(&y).filter(|z| *z.0 == a && *z.1 == b).count();
        let (p, f, m) = (k(true, true), k(true, false), k(false, true));
        (tp, fp, fn_) = (tp + p, fp + f, fn_ + m);
        println!("{:28} people {:4}  model {:4}  precision {:.2}  recall {:.2}  kappa {:.2}  passes {:.2}", t.name, p + m, p + f, p as f64 / (p + f).max(1) as f64, p as f64 / (p + m).max(1) as f64, stats::kappa(&x, &y), c.passes.get(&t.id).unwrap_or(&f64::NAN));
        if std::env::var("SHOW").is_ok() { for i in (0..units.len()).filter(|&i| x[i] != y[i]).take(4) { println!("     {} {}", if x[i] { "model only" } else { "people only" }, units[i].text.chars().take(160).collect::<String>()); } }
    }
    let (p, r) = (tp as f64 / (tp + fp) as f64, tp as f64 / (tp + fn_) as f64);
    println!("ALL precision {p:.3} recall {r:.3} F1 {:.3}", 2.0 * p * r / (p + r));
}
