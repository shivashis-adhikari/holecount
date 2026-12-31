//! Writes out a recording from the command line, the way the app would.
//! `cargo run --release --example hear -- <models folder> <recording> [people] [nepali|nepali-small|whisper] [language]`
use holecount_engine::{Problem, speech};
use std::{path::Path, sync::atomic::AtomicBool, time::Instant};

fn main() -> Result<(), Problem> {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let (dir, file) = (Path::new(&a[0]), &a[1]);
    let people = a.get(2).map_or(0, |n| n.parse().unwrap());
    let pack = a.get(3).map_or("nepali", String::as_str);
    let stop = AtomicBool::new(false);
    for p in ["voices", pack] { speech::pack(p).unwrap().fetch(dir, &stop, &|_| ())?; }
    let t = Instant::now();
    let sound = speech::read(file, &std::fs::read(file)?, &stop)?;
    eprintln!("{:.1} s of sound, read in {:.1?}", sound.len() as f32 / speech::RATE as f32, t.elapsed());
    let t = Instant::now();
    let spans = speech::voices(dir, &sound, people, &|_, _| ())?;
    eprintln!("voices in {:.1?}", t.elapsed());
    if std::env::var("SPANS").is_ok() { for s in &spans { println!("{:.2}\t{:.2}\t{}", s.start, s.end, s.who); } return Ok(()); }
    let t = Instant::now();
    let words = speech::hear(dir, pack, a.get(4).map_or("", String::as_str), &sound, &spans, &stop, &|_, _| ())?;
    eprintln!("words in {:.1?}", t.elapsed());
    for (s, text) in speech::lines(&words, &spans) { println!("{:7.1} {:7.1}  {}  {text}", s.start, s.end, s.who + 1); }
    Ok(())
}
