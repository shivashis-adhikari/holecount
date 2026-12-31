//! Word error rate on FLEURS, before and after the language model's corrections.
//! `wer <models folder> <folder with test.tsv and test/> [clips] [skip]`, with HOLECOUNT_URL, HOLECOUNT_MODEL and HOLECOUNT_KEY for the second half.
use std::{collections::HashMap, path::Path, sync::atomic::AtomicBool, time::Instant};

use holecount_engine::{Problem, model::Server, speech, store::{Book, Desk}, talk::{self, Line, Person, Talk}};

fn plain(s: &str) -> Vec<String> { s.chars().filter(|c| !matches!(c, '\u{200b}'..='\u{200d}')).map(|c| if c.is_alphanumeric() || ('\u{900}'..='\u{963}').contains(&c) { c } else { ' ' }).collect::<String>().to_lowercase().split_whitespace().map(str::to_owned).collect() }
fn edits(a: &[String], b: &[String]) -> usize { let mut d: Vec<usize> = (0..=b.len()).collect(); for (i, x) in a.iter().enumerate() { let mut p = d[0]; d[0] = i + 1; for (j, y) in b.iter().enumerate() { let n = (p + usize::from(x != y)).min(d[j] + 1).min(d[j + 1] + 1); p = d[j + 1]; d[j + 1] = n; } } d[b.len()] }

fn main() -> Result<(), Problem> {
    let a: Vec<String> = std::env::args().collect();
    let n = |i: usize, or: usize| a.get(i).map_or(or, |n| n.parse().unwrap());
    let said: HashMap<String, String> = std::fs::read_to_string(format!("{}/test.tsv", a[2]))?.lines().filter_map(|l| { let f: Vec<&str> = l.split('\t').collect(); Some((f.get(1)?.to_string(), f.get(3)?.to_string())) }).collect();
    // figures are written 25 in the reference and spoken in words, so those clips can't be scored fairly
    let mut clips: Vec<(String, &String)> = said.iter().filter(|(_, t)| !t.contains(|c: char| c.is_numeric())).map(|(n, t)| (format!("{}/test/{n}", a[2]), t)).filter(|c| Path::new(&c.0).exists()).collect();
    clips.sort();
    let clips: Vec<_> = clips.into_iter().skip(n(4, 0)).take(n(3, 60)).collect();
    // one long recording with a second of nothing between the clips
    let stop = AtomicBool::new(false);
    let (mut sound, mut at) = (vec![], vec![]);
    for c in &clips { let s = speech::read(&c.0, &std::fs::read(&c.0)?, &stop)?; at.push((sound.len(), sound.len() + s.len())); sound.extend(s); sound.extend(vec![0.0; speech::RATE]); }
    let t = Instant::now();
    let words = speech::hear(Path::new(&a[1]), "nepali", "", &sound, &[], &stop, &|_, _| ())?;
    println!("{:.0} s of sound in {:.1?}", sound.len() as f32 / speech::RATE as f32, t.elapsed());
    let sec = |x: usize| x as f32 / speech::RATE as f32;
    let lines: Vec<Line> = at.iter().map(|&(a, b)| { let text = words.iter().filter(|w| w.start >= sec(a) - 0.5 && w.start < sec(b) + 0.5).map(|w| w.text.as_str()).collect::<Vec<_>>().join(" "); Line { start: sec(a), end: sec(b), heard: text.clone(), text, ..Default::default() } }).collect();
    let mut talk = Talk { people: vec![Person { name: "Speaker 1".into(), asks: false }], lines, ..Default::default() };
    let score = |t: &Talk| { let (mut wrong, mut all) = (0, 0); for (l, c) in t.lines.iter().zip(&clips) { let r = plain(c.1); wrong += edits(&r, &plain(&l.text)); all += r.len(); } (wrong, all, 100.0 * wrong as f64 / all as f64) };
    println!("heard: {:?}", score(&talk));
    let Ok(url) = std::env::var("HOLECOUNT_URL") else { return Ok(()) };
    let model = Server::new(&url, &std::env::var("HOLECOUNT_MODEL").unwrap(), std::env::var("HOLECOUNT_KEY").ok());
    let file = std::env::temp_dir().join(format!("wer-{}", std::process::id()));
    let book = Book::open(&file)?;
    let t = Instant::now();
    talk::fix(&Desk { book: &book, model: &model, stop: &stop, step: "fix", tell: &|_, _, _| {} }, &mut talk, "")?;
    println!("{} suggestions in {:.1?}, {} lines unanswered, tokens {:?}", talk.waiting(), t.elapsed(), talk.missed, book.spent());
    if std::env::var("RAW").is_ok() { for l in book.logged(i64::MAX, 2)? { println!("--- {} in, {} out\n{}\n>>>\n{}", l.input, l.output, l.prompt, l.reply); } }
    let (mut better, mut worse) = (0, 0);
    for (l, c) in talk.lines.iter().zip(&clips) { if let Some(f) = &l.fix { let r = plain(c.1); let (a, b) = (edits(&r, &plain(&l.text)), edits(&r, &plain(f))); better += usize::from(b < a); worse += usize::from(b > a); if std::env::var("SHOW").is_ok() { println!("{a}->{b}\n  said  {}\n  heard {}\n  fix   {f}", c.1, l.text); } } }
    talk.settle(true);
    println!("all accepted: {:?}; better {better}, worse {worse}", score(&talk));
    let _ = std::fs::remove_file(file);
    Ok(())
}
