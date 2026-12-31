//! Respondents who shouldn't count: copies, people who rushed, clicked straight down, or typed rubbish.
//! Everything is a flag with a reason. Leaving someone out takes two different reasons, or one that can't be innocent.

use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};

use crate::re;
use crate::tables::Survey;
use crate::text::{plain, words};
use crate::vars::{Kind, Part, duration};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Fault { Copy, Fast, Straight, Rubbish, Pasted, Machine, Recited, Blank }

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Flag { pub row: usize, pub fault: Fault, pub detail: String }

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Report { pub flags: Vec<Flag>, pub suggested: Vec<usize>, pub median_time: Option<f64>, pub checks: Vec<Fault> }

pub fn check(s: &Survey) -> Report {
    let n = s.data.rows;
    let mut r = Report::default();
    copies(s, &mut r);

    if let Some(d) = duration(&s.data) {
        let v = s.data.columns[d].numbers();
        let mut on: Vec<f64> = v.iter().copied().filter(|x| *x > 0.0).collect();
        on.sort_by(f64::total_cmp);
        if on.len() >= 20 {
            r.checks.push(Fault::Fast);
            let median = on[on.len() / 2];
            r.median_time = Some(median);
            for (i, &x) in v.iter().enumerate() { if x > 0.0 && x < median / 3.0 { r.flags.push(Flag { row: i, fault: Fault::Fast, detail: format!("{:.0}%", 100.0 * x / median) }); } }
        }
    }

    // the same answer to every item of a battery, in most of the batteries they saw
    let mut grids: HashMap<&str, Vec<&crate::vars::Question>> = HashMap::new();
    for q in s.questions.iter().filter(|q| matches!(q.kind, Kind::Scale | Kind::Single)) { if let Some(g) = &q.grid { grids.entry(g).or_default().push(q); } }
    let grids: Vec<_> = grids.into_values().filter(|g| g.len() >= 5).collect();
    if grids.len() >= 2 || grids.iter().any(|g| g.len() >= 12) {
        r.checks.push(Fault::Straight);
        // a battery most people answer the same way ("never" to twenty rare foods) says nothing about anybody
        let flat: Vec<Vec<Option<bool>>> = grids.iter().map(|g| (0..n).map(|i| {
            let mut given = g.iter().filter_map(|q| { let a = &s.answers[&q.id]; a.given.iter().position(|c| c[i]) }).collect::<Vec<_>>();
            if given.len() < 5 { return None; }
            given.dedup();
            Some(given.len() == 1)
        }).collect()).filter(|f: &Vec<Option<bool>>| { let seen = f.iter().flatten().count(); f.iter().flatten().filter(|x| **x).count() * 5 < seen }).collect();
        for i in 0..n {
            let seen: Vec<bool> = flat.iter().filter_map(|f| f[i]).collect();
            let bad = seen.iter().filter(|x| **x).count();
            if bad * 2 >= seen.len() && (bad >= 2 || bad == 1 && flat.len() == 1) { r.flags.push(Flag { row: i, fault: Fault::Straight, detail: format!("{bad}/{}", seen.len()) }); }
        }
    }

    let texts: Vec<&crate::vars::Question> = s.questions.iter().filter(|q| q.kind == Kind::Text).collect();
    if !texts.is_empty() {
        r.checks.extend([Fault::Rubbish, Fault::Pasted, Fault::Machine, Fault::Recited]);
        for q in texts {
            let v = s.data.columns.iter().find(|c| c.name == q.columns[0]).unwrap().texts();
            let mut same: HashMap<String, Vec<usize>> = HashMap::new();
            let mut long: Vec<usize> = v.iter().map(|t| words(t)).filter(|n| *n > 0).collect();
            long.sort_unstable();
            let usual = long.get(long.len() / 2).copied().unwrap_or(0);
            for (i, t) in v.iter().enumerate() {
                if t.is_empty() { continue; }
                if rubbish(t) { r.flags.push(Flag { row: i, fault: Fault::Rubbish, detail: crate::text::short(t, 60) }); }
                if re!(r"(?i)\bas an ai(?: language)? (?:model|assistant)\b|\bi(?: am|'m) (?:an ai|a language model)\b|\bi (?:cannot|can't|don't) have personal (?:experience|opinion|preference)s?\b|^(?:certainly|sure)[!,] here(?:'s| is)\b|\bhere(?:'s| is) a (?:possible|sample|suggested) (?:answer|response)\b|\bals ki-?(?:sprach)?modell\b|\ben tant qu'ia\b").is_match(t) { r.flags.push(Flag { row: i, fault: Fault::Machine, detail: crate::text::short(t, 60) }); }
                // a long lecture among short answers, with nobody speaking in it, was probably looked up or generated
                if !t.is_empty() && words(t) >= 25.max(usual * 4) && !crate::text::personal(t) { r.flags.push(Flag { row: i, fault: Fault::Recited, detail: crate::text::short(t, 60) }); }
                // shorter than this and two people can well have said the same
                if words(t) >= 12 { same.entry(plain(t)).or_default().push(i); }
            }
            for rows in same.into_values().filter(|r| r.len() > 1) { for &i in &rows { r.flags.push(Flag { row: i, fault: Fault::Pasted, detail: format!("{} × {}", rows.len(), crate::text::short(&v[i], 50)) }); } }
        }
    }

    // left empty what nearly everyone answered
    let asked: Vec<&Vec<bool>> = s.questions.iter().filter(|q| q.closed()).map(|q| &s.answers[&q.id].base).filter(|b| b.iter().filter(|x| **x).count() * 10 >= n * 9).collect();
    if asked.len() >= 10 {
        r.checks.push(Fault::Blank);
        for i in 0..n { let gaps = asked.iter().filter(|b| !b[i]).count(); if gaps * 2 > asked.len() { r.flags.push(Flag { row: i, fault: Fault::Blank, detail: format!("{gaps}/{}", asked.len()) }); } }
    }

    let mut why: HashMap<usize, HashSet<Fault>> = HashMap::new();
    for f in &r.flags { why.entry(f.row).or_default().insert(f.fault); }
    r.suggested = why.iter().filter(|(_, w)| w.len() >= 2 || w.contains(&Fault::Copy) || w.contains(&Fault::Machine) || w.contains(&Fault::Blank)).map(|(i, _)| *i).collect();
    r.suggested.sort_unstable();
    r.flags.sort_by_key(|f| (f.row, f.fault));
    r
}

/// Two people who gave the same answers to nearly everything. The first is kept.
fn copies(s: &Survey, r: &mut Report) {
    // only questions people disagree on can tell two people apart
    let asked: Vec<Vec<u8>> = s.questions.iter().filter(|q| matches!(q.kind, Kind::Single | Kind::Scale) && !q.about).filter_map(|q| {
        let a = &s.answers[&q.id];
        let v: Vec<u8> = (0..s.data.rows).map(|i| a.given.iter().position(|g| g[i]).map_or(0, |k| (k + 1).min(255) as u8)).collect();
        let most = (0..=q.codes.len().min(254)).map(|k| v.iter().filter(|&&x| x as usize == k).count()).max().unwrap_or(0);
        (most * 10 < v.len() * 7 && q.codes.iter().filter(|c| c.part == Part::Answer).count() >= 3).then_some(v)
    }).collect();
    if asked.len() < 15 { return; }
    r.checks.push(Fault::Copy);
    let rows: Vec<Vec<u8>> = (0..s.data.rows).map(|i| asked.iter().map(|v| v[i]).collect()).collect();
    let allowed = rows[0].len() / 20;
    // ponytail: every pair is compared, 5 s at 20,000 people; sort by blocks of answers first if files get bigger
    let all: Vec<usize> = (0..rows.len()).collect();
    let found = crate::each(&all, crate::cores(), |&i| (0..i).find(|&j| {
        let mut apart = 0;
        for (a, b) in rows[i].iter().zip(&rows[j]) { apart += usize::from(a != b); if apart > allowed { return false; } }
        // two blanks are alike without being copies
        rows[i].iter().filter(|x| **x != 0).count() * 2 > rows[i].len() && alike(&s.data, i, j)
    }));
    for (i, j) in found.into_iter().enumerate() { if let Some(j) = j { r.flags.push(Flag { row: i, fault: Fault::Copy, detail: (j + 1).to_string() }); } }
}

/// Nine in ten of everything either of them has in the file is the same. Two people who merely agree share about half.
fn alike(d: &crate::data::Data, i: usize, j: usize) -> bool {
    let (mut same, mut all) = (0, 0);
    for c in &d.columns {
        let (filled, equal) = match &c.cells {
            crate::data::Cells::Number(v) => (!v[i].is_nan() || !v[j].is_nan(), v[i] == v[j]),
            crate::data::Cells::Text(v) => (!v[i].trim().is_empty() || !v[j].trim().is_empty(), v[i] == v[j]),
        };
        all += usize::from(filled);
        same += usize::from(filled && equal);
    }
    same * 10 >= all * 9
}

/// Keyboard mashing. Short real answers, codes and other scripts must get through, so it only looks at Latin letters.
pub fn rubbish(s: &str) -> bool {
    let t = plain(s);
    let letters: Vec<char> = t.chars().filter(|c| c.is_alphabetic()).collect();
    if letters.is_empty() { return t.chars().count() >= 1 && !t.chars().any(|c| c.is_numeric()) && !re!(r"^[-./–—?]{1,3}$").is_match(&t); }
    if letters.iter().any(|c| !matches!(c, 'a'..='z' | 'à'..='ÿ' | 'ā'..='ž')) { return false; }
    // one letter over and over
    if letters.len() >= 4 && letters.iter().all(|c| *c == letters[0]) { return true; }
    let vowel = |c: char| "aeiouyàáâãäåæèéêëìíîïòóôõöøùúûüýÿāēīōūąęěůűő".contains(c);
    let bad = |w: &str| {
        let c: Vec<char> = w.chars().filter(|c| c.is_alphabetic()).collect();
        if c.len() < 5 { return false; }
        let run = c.split(|x| vowel(*x)).map(<[char]>::len).max().unwrap_or(0);
        // "Angstschweiß" has eight consonants in a row
        let mash = ["asdf", "sdfg", "dfgh", "fghj", "ghjk", "hjkl", "jklö", "qwer", "wert", "erty", "qwertz", "zxcv", "xcvb", "cvbn"].iter().filter(|m| w.contains(*m)).count();
        !c.iter().any(|x| vowel(*x)) || run >= 7 && c.len() < 12 || mash >= 1 && (w.contains("asdf") || w.contains("qwer") || w.contains("hjkl") || mash >= 2)
    };
    let w: Vec<&str> = t.split_whitespace().collect();
    let n = w.iter().filter(|x| bad(x)).count();
    n > 0 && n * 2 >= w.len()
}

#[cfg(test)]
mod tests {
    use super::rubbish;
    #[test]
    fn tells_mashing_from_answers() {
        for s in ["asdfgh", "sdkfjhsdkf jhsdkfjh", "aaaaaaa", "????!!", "qwertz qwertz", "xcvbnm"] { assert!(rubbish(s), "{s}"); }
        for s in ["Angstschweiß", "ok", "BBQ", "KFC", "none", "Erbsen, Bohnen", "nichts", "Strength", "rhythm", "10", "-", "n/a", "किंमत", "价格", "IKEA HEMNES", "Krks", "prvních", "Preis", "expertise", "Schwert"] { assert!(!rubbish(s), "{s}"); }
    }
}
