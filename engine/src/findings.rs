//! What the data says, worked out by code. Every figure in a report comes from one of these facts.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::coding::{Coding, Unit, empty};
use crate::stats;
use crate::tables::{Group, Line, SMALL, Spec, Survey, Table, build, passes};
use crate::text::{personal, plain, short, words};
use crate::vars::{Answers, Code, Kind, Part, Question};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Sort { Share, Average, Nps, Battery, Gap, Driver, Theme, Voice }

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Fact {
    pub id: String,
    pub sort: Sort,
    /// The plain sentence, with {a}, {b}... where its values go.
    pub text: String,
    pub values: BTreeMap<String, Value>,
    /// The questions it's about, the first being the one that was asked.
    pub about: Vec<String>,
    /// The table it can be checked in.
    pub spec: Option<Spec>,
    pub p: Option<f64>,
    /// How big: points between 0 and 1 for shares, so facts can be put in order.
    pub size: f64,
    /// Shares of coded text that no person has checked.
    #[serde(default)]
    pub unchecked: bool,
    /// Which theme, for quotations.
    #[serde(default)]
    pub theme: Option<u32>,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Value { pub shown: String, pub raw: f64, /// Who or what the figure belongs to, in the words the sentence uses.
    #[serde(default)] pub of: String }

/// Text that has been coded, and where it came from.
pub struct Coded<'a> { pub id: &'a str, pub title: &'a str, pub coding: &'a Coding, pub units: &'a [Unit], pub interviews: bool, pub people: usize }

pub const THEMES: &str = "themes:";

pub fn percent(x: f64) -> String { if x > 0.0 && x < 0.005 { "under 1%".into() } else { format!("{:.0}%", x * 100.0) } }
pub fn decimal(x: f64) -> String { let x = if x.abs() < 0.05 { 0.0 } else { x }; if x.abs() >= 1000.0 { format!("{x:.0}") } else if x.abs() >= 100.0 || x.fract() == 0.0 { format!("{x:.0}") } else { format!("{x:.1}") } }
pub fn whole(n: usize) -> String { let s = n.to_string(); let mut o = String::new(); for (i, c) in s.chars().enumerate() { if i > 0 && (s.len() - i) % 3 == 0 { o.push(','); } o.push(c); } o }

fn val(shown: String, raw: f64, of: &str) -> Value { Value { shown, raw, of: of.to_owned() } }
fn share(x: f64, of: &str) -> Value { val(percent(x), x, of) }
fn quote(s: &str) -> String { format!("“{}”", short(&s.split_whitespace().collect::<Vec<_>>().join(" ").replace(['{', '}'], ""), 110).trim_matches(['"', '“', '”', '"'])) }

/// The question as a reader would name it.
pub fn title(q: &Question) -> String {
    match (&q.grid, &q.item) { (Some(g), Some(i)) if !g.is_empty() => format!("{}{} {}", short(g, 90), if g.ends_with(['?', ':', '.', '!']) { "" } else { ":" }, i), _ => q.text.clone() }
}

/// Coded answers become a question with a tick for each theme.
pub fn as_question(s: &Survey, id: &str, text: &str, c: &Coding, units: &[Unit]) -> (Question, Answers) {
    let mut base = vec![false; s.data.rows];
    let mut given = vec![vec![false; s.data.rows]; c.themes.len()];
    for (i, u) in units.iter().enumerate() {
        if empty(&u.text) || c.coded.get(i).is_some_and(|c| c.lost) { continue; }
        base[u.from] = true;
        for t in c.themes_of(i) { if let Some(k) = c.themes.iter().position(|x| x.id == t) { given[k][u.from] = true; } }
    }
    let codes = c.themes.iter().map(|t| Code { label: t.name.clone(), part: Part::Answer, value: f64::from(t.id), rank: f64::from(t.id), word: None, column: 0 }).collect();
    (Question { id: format!("{THEMES}{id}"), text: text.to_owned(), kind: Kind::Multi, columns: vec![], codes, grid: None, item: None, reversed: false, about: false, split: None }, Answers { base, given, value: None })
}

/// The questions to cut everything by: who people are, in groups big enough to compare.
pub fn banner(s: &Survey) -> Vec<String> {
    let mut on: Vec<(bool, &Question)> = s.questions.iter().filter(|q| q.about && matches!(q.kind, Kind::Single | Kind::Scale)).filter(|q| {
        let a = &s.answers[&q.id];
        let sizes: Vec<usize> = q.answers().map(|(k, _)| a.given[k].iter().zip(&s.included).filter(|x| *x.0 && *x.1).count()).collect();
        let used = sizes.iter().filter(|n| **n > 0).count();
        let asked = a.base.iter().filter(|b| **b).count();
        (2..=9).contains(&used) && sizes.iter().filter(|n| **n >= SMALL).count() >= 2 && asked * 2 >= s.data.rows
    }).map(|q| (!crate::re!(r"(?i)\b(?:gender|sex|age|region|geschlecht|geslacht|leeftijd|alter|sexe|âge|sexo|edad)").is_match(&q.text), q)).collect();
    on.sort_by_key(|x| x.0);
    // two versions of the same question, such as age in five bands and in three, tell the same story
    let mut names = BTreeSet::new();
    on.retain(|(_, q)| names.insert(plain(&q.text).split_whitespace().take(3).collect::<Vec<_>>().join(" ")));
    on.into_iter().take(5).map(|x| x.1.id.clone()).collect()
}

/// The question the study turns on: overall satisfaction, recommending, buying again.
pub fn outcomes(s: &Survey) -> Vec<&Question> {
    s.questions.iter().filter(|q| !q.about && q.kind == Kind::Scale && q.codes.iter().filter(|c| c.part == Part::Answer).count() >= 4
        && (q.is_nps() || q.grid.is_none() && crate::re!(r"(?i)\boverall\b|satisf|recommend|likel(?:y|ihood)|\bintend|again\b|zufrieden|weiterempf|tevreden|aanbevel|satisfait|satisfech|recomend").is_match(&q.text))).collect()
}

pub fn facts(s: Option<&Survey>, texts: &[Coded], cut: &[String]) -> Vec<Fact> {
    let mut out = vec![];
    if let Some(s) = s {
        let on: Vec<&Question> = s.questions.iter().filter(|q| !matches!(q.kind, Kind::Text | Kind::Date | Kind::Id | Kind::Weight | Kind::Skip) && !q.about && !q.id.starts_with(THEMES)).collect();
        out.extend(crate::each(&on, crate::cores(), |q| topline(s, q)).into_iter().flatten());
        out.extend(batteries(s));
        out.extend(gaps(s, cut, texts));
        out.extend(driven(s));
    }
    for t in texts { out.extend(themes(s, t)); }
    for (i, f) in out.iter_mut().enumerate() { f.id = format!("F{}", i + 1); }
    out
}

fn fact(sort: Sort, text: String, values: Vec<(&str, Value)>, about: Vec<String>, spec: Option<Spec>, size: f64) -> Fact {
    Fact { id: String::new(), sort, text, values: values.into_iter().map(|(k, v)| (k.to_owned(), v)).collect(), about, spec, p: None, size, unchecked: false, theme: None }
}
fn plain_spec(q: &Question) -> Spec { Spec { question: q.id.clone(), ..Default::default() } }

fn topline(s: &Survey, q: &Question) -> Option<Fact> {
    let spec = plain_spec(q);
    let t = build(s, &spec)?;
    let n = t.columns[0].n;
    if n < 5 { return None; }
    let name = quote(&title(q));
    let base = ("n", val(whole(n), n as f64, ""));
    let row = |k: Line| t.rows.iter().find(|r| r.kind == k);
    let at = |r: &crate::tables::Row| r.cells[0].value.unwrap_or(0.0);
    let about = vec![q.id.clone()];
    if q.is_nps() && let Some(r) = row(Line::Nps) {
        let nets: Vec<f64> = t.rows.iter().filter(|r| r.kind == Line::Net).map(at).collect();
        return Some(fact(Sort::Nps, "The Net Promoter Score is {s}: {a} are promoters and {b} are detractors (n = {n}).".into(), vec![("s", val(format!("{:+.0}", at(r)), at(r), "Net Promoter Score")), ("a", share(nets[0], "promoters")), ("b", share(nets[1], "detractors")), base], about, Some(spec), 1.0));
    }
    if q.kind == Kind::Number {
        let (m, d) = (row(Line::Mean)?, row(Line::Median)?);
        return Some(fact(Sort::Average, format!("On {name}, the average is {{m}} and the middle value is {{d}} (n = {{n}})."), vec![("m", val(decimal(at(m)), at(m), "average")), ("d", val(decimal(at(d)), at(d), "middle value")), base], about, Some(spec), 0.2));
    }
    if q.kind == Kind::Scale && let Some((top, k)) = q.top() {
        let nets: Vec<f64> = t.rows.iter().filter(|r| r.kind == Line::Net).map(at).collect();
        let list = |codes: &[usize]| { let l: Vec<String> = codes.iter().map(|&c| quote(&q.codes[c].label)).collect(); if l.len() > 2 { format!("{} to {}", l[l.len() - 1], l[0]) } else { l.join(" or ") } };
        let low: Vec<usize> = t.rows.iter().filter(|r| r.kind == Line::Net).nth(1).map(|r| r.codes.clone()).unwrap_or_default();
        let (hi, lo) = (list(&top), list(&low));
        let mut v = vec![("a", share(nets[0], &hi)), base];
        let mut text = format!("On {name}, {{a}} answer {hi}");
        if let Some(b) = nets.get(1) { v.push(("b", share(*b, &lo))); text += &format!(" and {{b}} answer {lo}"); }
        let _ = k;
        return Some(fact(Sort::Share, text + " (n = {n}).", v, about, Some(spec), 0.5));
    }
    let mut rows: Vec<(&str, f64)> = t.rows.iter().filter(|r| r.kind == Line::Answer && r.code.is_some_and(|c| q.codes[c].part == Part::Answer)).map(|r| (r.label.as_str(), at(r))).collect();
    rows.sort_by(|a, b| b.1.total_cmp(&a.1));
    rows.retain(|r| r.1 > 0.0);
    let labels: Vec<String> = rows.iter().take(3).map(|r| quote(r.0)).collect();
    let mut v: Vec<(&str, Value)> = ["a", "b", "c"].into_iter().zip(&rows).zip(&labels).map(|((k, r), l)| (k, share(r.1, l))).collect();
    let text = match labels.as_slice() {
        [] => return None,
        [a] => format!("On {name}, {{a}} answer {a} (n = {{n}})."),
        [a, b] => format!("On {name}, {{a}} answer {a} and {{b}} {b} (n = {{n}})."),
        [a, b, c, ..] => format!("On {name}, {{a}} answer {a}, {{b}} {b} and {{c}} {c} (n = {{n}})."),
    };
    v.push(base);
    Some(fact(Sort::Share, text, v, about, Some(spec), 0.4))
}

/// Of the things rated the same way, the highest and the lowest.
fn batteries(s: &Survey) -> Vec<Fact> {
    let mut grids: Vec<&String> = vec![];
    for q in &s.questions { if let Some(g) = &q.grid && !grids.contains(&g) && !q.about { grids.push(g); } }
    grids.into_iter().filter_map(|g| {
        let items: Vec<&Question> = s.questions.iter().filter(|q| q.grid.as_ref() == Some(g) && q.kind == Kind::Scale).collect();
        if items.len() < 3 { return None; }
        let (_, k) = items[0].top()?;
        let everyone = Group::of((0..s.data.rows).filter(|&i| s.included[i]), &s.weights);
        let mut on: Vec<(&Question, f64, Vec<usize>)> = items.iter().filter_map(|q| {
            let (top, _) = q.top()?;
            let a = &s.answers[&q.id];
            let people: Vec<usize> = everyone.people.iter().copied().filter(|&i| a.base[i]).collect();
            let group = Group::of(people.iter().copied(), &s.weights);
            (people.len() >= SMALL).then(|| (*q, group.share(|i| top.iter().any(|&t| a.given[t][i]), &s.weights).0, people))
        }).collect();
        if on.len() < 3 { return None; }
        on.sort_by(|a, b| b.1.total_cmp(&a.1));
        let (hi, lo) = (&on[0], &on[on.len() - 1]);
        let size = |p: &[usize]| Group::of(p.iter().copied(), &s.weights).size();
        let both: Vec<usize> = hi.2.iter().copied().filter(|i| lo.2.binary_search(i).is_ok()).collect();
        // the best and worst of k items were picked for being so, which is k(k-1)/2 comparisons
        let p = (stats::proportions(hi.1, size(&hi.2), lo.1, size(&lo.2), size(&both)) * (on.len() * (on.len() - 1) / 2) as f64).min(1.0);
        if p >= 0.05 { return None; }
        let name = |q: &Question| quote(q.item.as_deref().unwrap_or(&q.text));
        let mut f = fact(Sort::Battery, format!("Of the {{k}} items under {}, {} is highest, with {{a}} giving a top {k} answer, and {} lowest, with {{b}}.", quote(g), name(hi.0), name(lo.0)),
            vec![("k", val(on.len().to_string(), on.len() as f64, "")), ("a", share(hi.1, &name(hi.0))), ("b", share(lo.1, &name(lo.0)))], on.iter().map(|x| x.0.id.clone()).collect(), Some(Spec { question: hi.0.id.clone(), grid: true, ..Default::default() }), hi.1 - lo.1);
        f.p = Some(p);
        Some(f)
    }).collect()
}

/// Differences between groups that survive having looked everywhere for them.
fn gaps(s: &Survey, cut: &[String], texts: &[Coded]) -> Vec<Fact> {
    let on: Vec<&Question> = s.questions.iter().filter(|q| (q.closed() || q.kind == Kind::Number) && !cut.contains(&q.id) && !q.about).collect();
    let tables: Vec<Option<Table>> = crate::each(&on, crate::cores(), |q| build(s, &Spec { question: q.id.clone(), banner: cut.to_vec(), ..Default::default() }));
    let mut found: Vec<(usize, usize, f64)> = vec![];
    for (i, t) in tables.iter().enumerate() { if let Some(t) = t { for (b, o) in t.overall.iter().enumerate() { if o.1.is_finite() { found.push((i, b, o.1)); } } } }
    let q = stats::discovery(&found.iter().map(|f| f.2).collect::<Vec<_>>());
    let mut out = vec![];
    for ((i, b, _), fdr) in found.into_iter().zip(q) {
        if fdr >= 0.05 { continue; }
        let t = tables[i].as_ref().unwrap();
        let by = &t.overall[b].0;
        let cols: Vec<usize> = (1..t.columns.len()).filter(|&c| t.columns[c].question.as_ref() == Some(by) && t.columns[c].n >= SMALL).collect();
        let pairs = cols.len() * cols.len().saturating_sub(1) / 2;
        // a scale is spoken of by its top answers, anything else answer by answer
        let rows: Vec<&crate::tables::Row> = if on[i].is_nps() || on[i].kind == Kind::Number { t.rows.iter().filter(|r| r.kind == if on[i].is_nps() { Line::Nps } else { Line::Mean }).collect() }
            else if on[i].kind == Kind::Scale && on[i].top().is_some() { t.rows.iter().filter(|r| r.kind == Line::Net).take(1).collect() }
            else { t.rows.iter().filter(|r| r.kind == Line::Answer && r.code.is_some_and(|c| on[i].codes[c].part == Part::Answer)).collect() };
        let averages = on[i].is_nps() || on[i].kind == Kind::Number;
        let mut best: Option<(f64, &crate::tables::Row, usize, usize)> = None;
        for r in &rows {
            for &x in &cols { for &y in &cols {
                let (Some(a), Some(c)) = (r.cells[x].value, r.cells[y].value) else { continue };
                if a <= c { continue; }
                // averages were tested when the table was made; a capital letter is all that's needed here
                let p = if averages { if r.cells[x].higher.contains(t.columns[y].letter.as_str()) { t.overall[b].1 } else { 1.0 } } else { stats::proportions(a, t.columns[x].effective, c, t.columns[y].effective, 0.0) * (pairs * rows.len()) as f64 };
                if p < 0.05 && best.is_none_or(|z| p < z.0 || p == z.0 && a - c > z.1.cells[z.2].value.unwrap() - z.1.cells[z.3].value.unwrap()) { best = Some((p, r, x, y)); }
            } }
        }
        let Some((p, r, x, y)) = best else { continue };
        let (a, c) = (r.cells[x].value.unwrap(), r.cells[y].value.unwrap());
        let size = if averages { t.overall[b].2 } else { a - c };
        // all of one group and none of the other is the same question asked twice
        if size < 0.05 || t.overall[b].2 > 0.9 { continue; }
        let (gx, gy) = (quote(&t.columns[x].label), quote(&t.columns[y].label));
        let group = quote(&s.question(by).map_or(String::new(), |q| q.text.clone()));
        let what = quote(&title(on[i]));
        let coded = texts.iter().find(|t| on[i].id == format!("{THEMES}{}", t.id));
        let theme = coded.and_then(|t| Some(t.coding.themes.get(r.code?)?.id));
        let (text, v) = if averages {
            let show = |v: f64| if on[i].is_nps() { format!("{v:+.0}") } else { decimal(v) };
            (format!("On {what}, the {} is {{a}} among {gx} and {{b}} among {gy} ({group}).", if on[i].is_nps() { "Net Promoter Score" } else { "average" }), vec![("a", val(show(a), a, &gx)), ("b", val(show(c), c, &gy))])
        } else if coded.is_some() { (format!("{} comes up in the answers of {{a}} of {gx} and {{b}} of {gy} ({group}).", quote(&r.label)), vec![("a", share(a, &gx)), ("b", share(c, &gy))]) }
        else {
            let answer = if r.kind == Line::Net { let (top, _) = on[i].top().unwrap(); let l: Vec<String> = top.iter().map(|&k| quote(&on[i].codes[k].label)).collect(); if l.len() > 2 { format!("{} to {}", l[l.len() - 1], l[0]) } else { l.join(" or ") } } else { quote(&r.label) };
            (format!("On {what}, {{a}} of {gx} answer {answer}, against {{b}} of {gy} ({group})."), vec![("a", share(a, &gx)), ("b", share(c, &gy))])
        };
        let mut f = fact(Sort::Gap, text, v, vec![on[i].id.clone(), by.clone()], Some(Spec { question: on[i].id.clone(), banner: vec![by.clone()], ..Default::default() }), size);
        f.p = Some(p.min(1.0));
        f.theme = theme;
        // a coder that is wrong more often for one group than another would make a gap of its own
        f.unchecked = coded.is_some_and(|c| theme.is_none_or(|t| !trusted(c.coding, t)));
        out.push(f);
    }
    out.sort_by(|a, b| b.size.total_cmp(&a.size));
    out
}
/// The sample shows the model and the person agreeing well on this theme.
pub fn trusted(c: &Coding, theme: u32) -> bool {
    let on = c.checked(theme);
    let (a, b): (Vec<bool>, Vec<bool>) = on.iter().map(|(u, y)| (c.ai(*u, theme), *y)).unzip();
    on.len() >= 50 && stats::kappa(&a, &b) >= 0.7
}

fn driven(s: &Survey) -> Vec<Fact> {
    let mut out = vec![];
    for y in outcomes(s).into_iter().take(3) {
        let Some(yv) = &s.answers[&y.id].value else { continue };
        let mut grids: Vec<&String> = vec![];
        for q in &s.questions { if let Some(g) = &q.grid && q.kind == Kind::Scale && !q.about && q.id != y.id && !grids.contains(&g) { grids.push(g); } }
        for g in grids {
            let items: Vec<&Question> = s.questions.iter().filter(|q| q.grid.as_ref() == Some(g) && q.kind == Kind::Scale && q.id != y.id && s.answers[&q.id].value.is_some()).collect();
            if !(3..=20).contains(&items.len()) || y.grid.as_ref() == Some(g) { continue; }
            let x: Vec<Vec<f64>> = items.iter().map(|q| s.answers[&q.id].value.clone().unwrap()).collect();
            let w: Vec<f64> = (0..s.data.rows).map(|i| if s.included[i] { s.weights[i] } else { 0.0 }).collect();
            let Some(d) = stats::drivers(&x, yv, &w) else { continue };
            if d.r2 < 0.1 { continue; }
            let mut order: Vec<usize> = (0..items.len()).collect();
            order.sort_by(|&a, &b| d.share[b].total_cmp(&d.share[a]));
            let name = |k: usize| quote(items[order[k]].item.as_deref().unwrap_or(&items[order[k]].text));
            let mut f = fact(Sort::Driver, format!("Of the {{k}} items under {}, {} is tied most closely to {}: it accounts for {{a}} of what they explain together, ahead of {} at {{b}}. Together they explain {{r}} of the differences between people.", quote(g), name(0), quote(&title(y)), name(1)),
                vec![("k", val(items.len().to_string(), items.len() as f64, "")), ("a", share(d.share[order[0]], &name(0))), ("b", share(d.share[order[1]], &name(1))), ("r", share(d.r2, "")), ("n", val(whole(d.n), d.n as f64, ""))],
                std::iter::once(y.id.clone()).chain(order.iter().map(|&k| items[k].id.clone())).collect(), None, d.r2);
            f.p = None;
            out.push(f);
        }
    }
    out
}

/// One theme's share: what the model coded, put right by the random sample a person coded, if there is one.
#[derive(Clone, Debug, Serialize)]
pub struct Share { pub theme: u32, pub count: usize, pub people: usize, pub base: usize, pub share: f64, pub low: Option<f64>, pub high: Option<f64>, pub plain: f64, pub checked: usize, pub kappa: Option<f64>, pub alpha: Option<f64> }

pub fn shares(s: Option<&Survey>, t: &Coded) -> Vec<Share> {
    let c = t.coding;
    let on: Vec<usize> = (0..t.units.len()).filter(|&i| !empty(&t.units[i].text) && !c.coded.get(i).is_some_and(|c| c.lost) && s.is_none_or(|s| t.interviews || s.included[t.units[i].from] && s.weights[t.units[i].from] > 0.0)).collect();
    let w: Vec<f64> = on.iter().map(|&i| if t.interviews { 1.0 } else { s.map_or(1.0, |s| s.weights[t.units[i].from]) }).collect();
    let at: std::collections::HashMap<usize, usize> = on.iter().enumerate().map(|(k, i)| (*i, k)).collect();
    let mut out: Vec<Share> = c.themes.iter().map(|x| {
        let (count, weight) = on.iter().zip(&w).filter(|(i, _)| c.themes_of(**i).contains(&x.id)).fold((0, 0.0), |(n, a), (_, w)| (n + 1, a + w));
        let people = on.iter().filter(|&&i| c.themes_of(i).contains(&x.id)).map(|&i| t.units[i].from).collect::<BTreeSet<_>>().len();
        let plain = weight / w.iter().sum::<f64>().max(1e-9);
        let sample: Vec<(usize, bool)> = c.checked(x.id).into_iter().filter_map(|(u, y)| at.get(&u).map(|k| (*k, y))).collect();
        let (a, b): (Vec<bool>, Vec<bool>) = sample.iter().map(|(k, y)| (c.ai(on[*k], x.id), *y)).unzip();
        let some = |v: f64| v.is_finite().then_some(v);
        let mut out = Share { theme: x.id, count, people, base: on.len(), share: plain, low: None, high: None, plain, checked: sample.len(), kappa: some(stats::kappa(&a, &b)), alpha: some(stats::alpha(&a, &b)) };
        if !t.interviews && sample.len() >= 30 {
            let model: Vec<bool> = on.iter().map(|&i| c.ai(i, x.id)).collect();
            let r = stats::corrected(&model, &w, &sample);
            if r.share.is_finite() { (out.share, out.low, out.high) = (r.share, Some(r.low), Some(r.high)); }
        }
        out
    }).collect();
    out.sort_by(|a, b| b.share.total_cmp(&a.share).then(b.people.cmp(&a.people)));
    out
}

fn themes(s: Option<&Survey>, t: &Coded) -> Vec<Fact> {
    if t.coding.coded.is_empty() { return vec![]; }
    shares(s, t).into_iter().filter(|x| x.count > 0).map(|x| {
        let name = quote(&t.coding.theme(x.theme).unwrap().name);
        let mut f = if t.interviews {
            fact(Sort::Voice, format!("{{a}} of the {{n}} people interviewed talk about {name}."), vec![("a", val(x.people.to_string(), x.people as f64, &name)), ("n", val(t.people.to_string(), t.people as f64, ""))], vec![t.id.to_owned()], None, x.people as f64 / t.people.max(1) as f64)
        } else {
            let mut v = vec![("a", share(x.share, &name)), ("n", val(whole(x.base), x.base as f64, ""))];
            let mut text = format!("Asked {}, {{a}} mention {name}", quote(t.title));
            if let (Some(l), Some(h)) = (x.low, x.high) { v.push(("l", share(l, ""))); v.push(("h", share(h, ""))); text += " (95% interval {l} to {h}; {n} answers)."; } else { text += " (n = {n})."; }
            fact(Sort::Theme, text, v, vec![format!("{THEMES}{}", t.id)], Some(Spec { question: format!("{THEMES}{}", t.id), ..Default::default() }), x.share)
        };
        f.unchecked = x.low.is_none() && !t.interviews;
        f.theme = Some(x.theme);
        f
    }).collect()
}

/// The picture behind a fact: bars, with the ones it speaks of standing out.
#[derive(Clone, Debug, Serialize)]
pub struct Chart { pub title: String, pub base: usize, pub percent: bool, pub bars: Vec<Bar> }
#[derive(Clone, Debug, Serialize)]
pub struct Bar { pub label: String, pub value: f64, pub on: bool }

pub fn chart(s: Option<&Survey>, f: &Fact, texts: &[Coded]) -> Option<Chart> {
    let named = |label: &str| f.values.values().any(|v| v.of.split(['“', '”']).any(|p| plain(p) == plain(&short(label, 110))));
    let bar = |label: &str, value: f64| Bar { label: label.split_whitespace().collect::<Vec<_>>().join(" "), value, on: named(label) };
    if matches!(f.sort, Sort::Theme | Sort::Voice) {
        let t = texts.iter().find(|t| t.id == f.about[0].trim_start_matches(THEMES))?;
        let list = shares(s, t);
        let bars: Vec<Bar> = list.iter().filter(|x| x.count > 0).take(10).map(|x| { let name = &t.coding.theme(x.theme).unwrap().name; Bar { label: name.clone(), value: if t.interviews { x.people as f64 } else { x.share }, on: Some(x.theme) == f.theme } }).collect();
        return Some(Chart { title: if t.interviews { "People who talk about each theme".into() } else { t.title.to_owned() }, base: if t.interviews { t.people } else { list.first()?.base }, percent: !t.interviews, bars });
    }
    let s = s?;
    let spec = f.spec.as_ref()?;
    let q = s.question(&spec.question)?;
    let t = build(s, spec)?;
    let at = |r: &crate::tables::Row, c: usize| r.cells[c].value.unwrap_or(0.0);
    match f.sort {
        Sort::Battery => {
            let mut bars: Vec<Bar> = t.rows.iter().filter(|r| r.cells[0].value.is_some()).map(|r| bar(&r.label, at(r, 0))).collect();
            bars.sort_by(|a, b| b.value.total_cmp(&a.value));
            // the ends are what it's about, so a long battery loses its middle
            if bars.len() > 12 { let tail = bars.split_off(bars.len() - 6); bars.truncate(6); bars.extend(tail); }
            Some(Chart { title: format!("{} ({})", t.title, t.item.unwrap_or_default().to_lowercase()), base: t.columns[0].n, percent: q.kind != Kind::Number, bars })
        }
        Sort::Gap => {
            let want = |r: &&crate::tables::Row| f.values.values().filter(|v| !v.of.is_empty()).all(|v| r.cells.iter().any(|c| c.value.is_some_and(|x| (x - v.raw).abs() < 1e-9)));
            let r = t.rows.iter().find(want)?;
            let percent = !matches!(r.kind, Line::Mean | Line::Nps | Line::Median);
            let answer = match r.kind { Line::Net => q.top().map_or(r.label.clone(), |(top, _)| top.iter().map(|&k| q.codes[k].label.clone()).collect::<Vec<_>>().join(" or ")), _ => r.label.clone() };
            let bars = (1..t.columns.len()).filter(|&c| t.columns[c].n >= SMALL).map(|c| bar(&t.columns[c].label, at(r, c))).collect();
            Some(Chart { title: format!("{}: {}", short(&title(q), 140), short(&answer, 80)), base: t.columns[0].n, percent, bars })
        }
        Sort::Share | Sort::Nps => {
            let mut bars: Vec<Bar> = t.rows.iter().filter(|r| r.kind == Line::Answer).map(|r| bar(&r.label, at(r, 0))).collect();
            if q.kind != Kind::Scale { bars.sort_by(|a, b| b.value.total_cmp(&a.value)); bars.truncate(12); }
            Some(Chart { title: title(q), base: t.columns[0].n, percent: true, bars })
        }
        _ => None,
    }
}

/// The clearest things people said about a theme, from as many different people as there are.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Quote { pub text: String, pub from: usize, pub speaker: String, pub unit: usize, pub source: String, #[serde(default)] pub english: Option<String> }
pub fn quotes(t: &Coded, theme: u32, most: usize, s: Option<&Survey>) -> Vec<Quote> {
    let mut on: Vec<(f64, Quote)> = vec![];
    for (i, u) in t.units.iter().enumerate() {
        if s.is_some_and(|s| !t.interviews && !passes(s, &[], u.from)) || !t.coding.themes_of(i).contains(&theme) { continue; }
        let Some(m) = t.coding.coded.get(i).and_then(|c| c.marks.iter().find(|m| m.theme == theme)) else { continue };
        let text = around(&u.text, m.start, m.end);
        let n = words(&text);
        if n < 4 { continue; }
        // a sentence or two reads best, in somebody's own voice and not out of an encyclopedia
        let fit = -((n as f64 / 20.0).ln().abs()) + if text.contains('[') { -2.0 } else { 0.0 } + if t.coding.said.contains_key(&i) || t.coding.fixed.contains_key(&i) { 0.5 } else { 0.0 } + if personal(&text) { 0.7 } else { 0.0 } - if !t.interviews && words(&u.text) >= 25 && !personal(&u.text) { 5.0 } else { 0.0 };
        on.push((fit, Quote { text, from: u.from, speaker: u.speaker.clone(), unit: i, source: t.id.to_owned(), english: None }));
    }
    on.sort_by(|a, b| b.0.total_cmp(&a.0));
    let mut people = BTreeSet::new();
    let mut said = BTreeSet::new();
    on.into_iter().map(|x| x.1).filter(|q| people.insert(q.from) && said.insert(plain(&q.text))).take(most).collect()
}
/// Interviews down the side, themes across the top, and in each box what that person said about it.
#[derive(Clone, Debug, Serialize)]
pub struct Matrix { pub themes: Vec<(u32, String)>, pub rows: Vec<MatrixRow> }
#[derive(Clone, Debug, Serialize)]
pub struct MatrixRow { pub name: String, pub group: String, pub cells: Vec<Option<Said>> }
#[derive(Clone, Debug, Serialize)]
pub struct Said { pub n: usize, pub unit: usize, pub text: String }
pub fn matrix(t: &Coded, who: &[(String, String)]) -> Matrix {
    let mut rows: Vec<MatrixRow> = who.iter().map(|(n, g)| MatrixRow { name: n.clone(), group: g.clone(), cells: vec![None; t.coding.themes.len()] }).collect();
    for (i, u) in t.units.iter().enumerate() {
        let Some(row) = rows.get_mut(u.from) else { continue };
        for theme in t.coding.themes_of(i) {
            let Some(k) = t.coding.themes.iter().position(|x| x.id == theme) else { continue };
            let said = t.coding.coded.get(i).and_then(|c| c.marks.iter().find(|m| m.theme == theme)).map_or_else(|| short(&u.text, 220), |m| around(&u.text, m.start, m.end));
            match &mut row.cells[k] {
                Some(b) => { b.n += 1; if words(&b.text) < 6 && words(&said) > words(&b.text) { (b.text, b.unit) = (said, i); } }
                c => *c = Some(Said { n: 1, unit: i, text: said }),
            }
        }
    }
    Matrix { themes: t.coding.themes.iter().map(|x| (x.id, x.name.clone())).collect(), rows }
}

/// A passage as a quotation: all of it when it's short, else the part that was marked, else its beginning.
pub fn passage(t: &Coded, unit: usize) -> Quote {
    let u = &t.units[unit];
    let (from, to) = t.coding.coded.get(unit).and_then(|c| c.marks.iter().max_by_key(|m| m.end - m.start)).map_or((0, u.text.len()), |m| (m.start, m.end));
    let text = if words(&u.text) <= 60 { u.text.split_whitespace().collect::<Vec<_>>().join(" ") } else { around(&u.text, from, to) };
    Quote { text, from: u.from, speaker: u.speaker.clone(), unit, source: t.id.to_owned(), english: None }
}

/// The whole sentences a mark is in, cut to a readable length around the mark itself.
fn around(text: &str, start: usize, end: usize) -> String {
    let mut from = 0;
    let mut out = String::new();
    for s in crate::docs::sentences(text) {
        let at = text[from..].find(s).map_or(from, |a| from + a);
        let stop = at + s.len();
        if at < end && stop > start { if !out.is_empty() { out.push(' '); } out.push_str(s.trim()); }
        from = stop;
    }
    if words(&out) <= 55 && !out.is_empty() { return out; }
    let cut = text.get(start..end).unwrap_or("").trim();
    format!("{}{}{}", if start == 0 { "" } else { "… " }, short(cut, 320), if end >= text.trim_end().len() || cut.ends_with(['.', '!', '?']) || cut.chars().count() > 320 { "" } else { " …" })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::{Cells, Column, Data};
    use std::sync::Arc;

    fn survey(n: usize, yes: impl Fn(usize) -> bool) -> Survey {
        let mut g = Column::new("sex", Cells::Number((0..n).map(|i| (i % 2) as f64 + 1.0).collect()));
        g.label = "What is your gender?".into();
        g.labels = vec![(1.0, "Woman".into()), (2.0, "Man".into())];
        let mut q = Column::new("q1", Cells::Number((0..n).map(|i| if yes(i) { 1.0 } else { 2.0 }).collect()));
        q.label = "Do you eat pulses?".into();
        q.labels = vec![(1.0, "Yes".into()), (2.0, "No".into())];
        let d = Data { columns: vec![g, q], rows: n, ..Default::default() };
        let qs = crate::vars::find(&d);
        Survey::new(Arc::new(d), qs, None, vec![true; n])
    }
    #[test]
    fn a_real_gap_is_found_and_put_the_right_way_round() {
        let s = survey(400, |i| if i % 2 == 0 { i % 10 < 8 } else { i % 10 < 3 });
        let cut = banner(&s);
        assert_eq!(cut, ["sex"]);
        let f = facts(Some(&s), &[], &cut);
        let g = f.iter().find(|f| f.sort == Sort::Gap).unwrap();
        // women: 0,2,4,6 of 0,2,4,6,8; men: 1 of 1,3,5,7,9
        assert_eq!((g.values["a"].shown.as_str(), g.values["a"].of.as_str(), g.values["b"].shown.as_str()), ("80%", "“Woman”", "20%"));
        assert!(survey(400, |i| i % 4 < 2).questions.len() == 2 && facts(Some(&survey(400, |i| i % 4 < 2)), &[], &cut).iter().all(|f| f.sort != Sort::Gap));
    }
    #[test]
    fn quotations_keep_whole_sentences() {
        let t = "I moved here in May. The staff were kind to me, always. I left.";
        assert_eq!(around(t, 25, 40), "The staff were kind to me, always.");
    }
}
