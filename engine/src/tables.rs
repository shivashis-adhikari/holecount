//! Crosstabs with weighted percentages, nets, averages and significance letters.

use std::collections::HashMap;
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::data::Data;
use crate::stats::{self, effective};
use crate::vars::{Answers, Kind, Part, Question, answers};

/// Below this many people a column is shown but not tested.
pub const SMALL: usize = 30;

/// Everything a table needs: the file, what its questions are, who counts and for how much.
pub struct Survey {
    pub data: Arc<Data>,
    pub questions: Vec<Question>,
    pub answers: HashMap<String, Answers>,
    pub weights: Vec<f64>,
    pub included: Vec<bool>,
}

impl Survey {
    pub fn new(data: Arc<Data>, questions: Vec<Question>, weights: Option<Vec<f64>>, included: Vec<bool>) -> Self {
        let list = crate::each(&questions, crate::cores(), |q| (q.id.clone(), answers(&data, q)));
        let weights = weights.unwrap_or_else(|| vec![1.0; data.rows]);
        Self { answers: list.into_iter().collect(), data, questions, weights, included }
    }
    pub fn question(&self, id: &str) -> Option<&Question> { self.questions.iter().find(|q| q.id == id) }
    pub fn weighted(&self) -> bool { self.weights.windows(2).any(|w| w[0] != w[1]) }
    /// Coded text joins in as a question with a tick for each theme.
    pub fn add(&mut self, q: Question, a: Answers) {
        self.answers.insert(q.id.clone(), a);
        match self.questions.iter_mut().find(|x| x.id == q.id) { Some(x) => *x = q, None => self.questions.push(q) }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Filter { pub question: String, pub codes: Vec<usize>, #[serde(default)] pub not: bool }

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Spec {
    pub question: String,
    #[serde(default)]
    pub banner: Vec<String>,
    #[serde(default)]
    pub filter: Vec<Filter>,
    /// The whole battery the question belongs to, one row an item.
    #[serde(default)]
    pub grid: bool,
}

#[derive(Clone, Debug, Serialize)]
pub struct Col { pub question: Option<String>, pub code: Option<usize>, pub label: String, pub letter: String, pub n: usize, pub weighted: f64, pub effective: f64 }
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Line { Answer, Net, Mean, Deviation, Median, Nps }
#[derive(Clone, Debug, Default, Serialize)]
pub struct Cell {
    /// A share from 0 to 1, or an average.
    pub value: Option<f64>,
    pub count: usize,
    /// Letters of the columns this one is higher than: capitals at 95%, small at 90%.
    pub higher: String,
}
#[derive(Clone, Debug, Serialize)]
pub struct Row { pub kind: Line, pub label: String, pub code: Option<usize>, pub question: Option<String>, pub codes: Vec<usize>, pub cells: Vec<Cell> }
#[derive(Clone, Debug, Serialize)]
pub struct Table {
    pub spec: Spec, pub title: String, pub item: Option<String>, pub kind: Kind, pub columns: Vec<Col>, pub rows: Vec<Row>,
    /// For each banner question, whether the answers differ across it at all: p, and how strongly.
    pub overall: Vec<(String, f64, f64)>,
    pub weighted: bool,
}

pub fn letters(mut n: usize) -> String {
    let mut s = String::new();
    loop { s.insert(0, (b'A' + (n % 26) as u8) as char); if n < 26 { return s; } n = n / 26 - 1; }
}

/// One group of people within one base.
pub struct Group { pub people: Vec<usize>, pub w: f64, pub w2: f64 }
impl Group {
    pub fn of(people: impl Iterator<Item = usize>, weights: &[f64]) -> Self {
        let people: Vec<usize> = people.filter(|&i| weights[i] > 0.0).collect();
        let (w, w2) = people.iter().fold((0.0, 0.0), |(a, b), &i| (a + weights[i], b + weights[i] * weights[i]));
        Self { people, w, w2 }
    }
    pub fn size(&self) -> f64 { effective(self.w, self.w2) }
    pub fn share(&self, given: impl Fn(usize) -> bool, weights: &[f64]) -> (f64, usize) {
        let (w, n) = self.people.iter().filter(|&&i| given(i)).fold((0.0, 0), |(w, n), &i| (w + weights[i], n + 1));
        (if self.w > 0.0 { w / self.w } else { 0.0 }, n)
    }
    /// Weighted mean, variance (as if a random sample) and effective size of those with a number.
    pub fn mean(&self, v: &[f64], weights: &[f64]) -> Option<(f64, f64, f64, usize)> {
        let on: Vec<usize> = self.people.iter().copied().filter(|&i| v[i].is_finite()).collect();
        let (w, w2) = on.iter().fold((0.0, 0.0), |(a, b), &i| (a + weights[i], b + weights[i] * weights[i]));
        if on.len() < 2 || w <= 0.0 { return None; }
        let m = on.iter().map(|&i| weights[i] * v[i]).sum::<f64>() / w;
        let e = effective(w, w2);
        let var = on.iter().map(|&i| weights[i] * (v[i] - m).powi(2)).sum::<f64>() / w * if e > 1.0 { e / (e - 1.0) } else { 1.0 };
        Some((m, var, e, on.len()))
    }
}

pub fn passes(s: &Survey, filter: &[Filter], i: usize) -> bool {
    s.included[i] && filter.iter().all(|f| s.answers.get(&f.question).is_some_and(|a| f.codes.iter().any(|&k| a.given.get(k).is_some_and(|g| g[i])) != f.not && (!f.not || a.base[i])))
}

/// The columns: everyone, then each answer to each banner question.
fn columns(s: &Survey, spec: &Spec) -> Vec<(Option<(String, usize)>, String)> {
    let mut out = vec![(None, "Total".to_owned())];
    for b in &spec.banner {
        // a question split by its own answers says nothing
        let Some(q) = s.question(b).filter(|q| q.closed() && q.id != spec.question) else { continue };
        out.extend(q.answers().filter(|(k, _)| s.answers[b].given[*k].iter().any(|x| *x)).map(|(k, c)| (Some((b.clone(), k)), c.label.clone())));
    }
    out
}

pub fn build(s: &Survey, spec: &Spec) -> Option<Table> {
    let q = s.question(&spec.question)?;
    if spec.grid && let Some(grid) = &q.grid {
        let items: Vec<&Question> = s.questions.iter().filter(|x| x.grid.as_ref() == Some(grid) && x.kind == q.kind).collect();
        return Some(battery(s, spec, grid, &items));
    }
    let a = s.answers.get(&q.id)?;
    let cols = columns(s, spec);
    let groups: Vec<Group> = cols.iter().map(|(c, _)| Group::of((0..s.data.rows).filter(|&i| a.base[i] && passes(s, &spec.filter, i) && c.as_ref().is_none_or(|(b, k)| s.answers[b].given[*k][i])), &s.weights)).collect();
    let mut rows = vec![];
    if q.closed() {
        for (k, c) in q.answers() { rows.push(share_row(s, &groups, &cols, Line::Answer, c.label.clone(), vec![k], None)(&a.given)); }
        if q.is_nps() {
            let pick = |f: &dyn Fn(f64) -> bool| -> Vec<usize> { q.answers().filter(|c| c.1.part == Part::Answer && f(c.1.value)).map(|c| c.0).collect() };
            let (up, down) = (pick(&|v| v >= 9.0), pick(&|v| v <= 6.0));
            rows.push(share_row(s, &groups, &cols, Line::Net, "Promoters (9-10)".into(), up.clone(), None)(&a.given));
            rows.push(share_row(s, &groups, &cols, Line::Net, "Detractors (0-6)".into(), down.clone(), None)(&a.given));
            let v: Vec<f64> = (0..s.data.rows).map(|i| if !a.base[i] || !q.answers().any(|(k, c)| c.part == Part::Answer && a.given[k][i]) { f64::NAN } else if up.iter().any(|&k| a.given[k][i]) { 100.0 } else if down.iter().any(|&k| a.given[k][i]) { -100.0 } else { 0.0 }).collect();
            rows.extend(mean_rows(s, &groups, &cols, &v, None).into_iter().take(1).map(|mut r| { r.kind = Line::Nps; r.label = "Net Promoter Score".into(); r }));
        } else if let Some((top, n)) = q.top() {
            rows.push(share_row(s, &groups, &cols, Line::Net, format!("Top {n}"), top.clone(), None)(&a.given));
            let mut on: Vec<usize> = q.answers().filter(|c| c.1.part == Part::Answer && !top.contains(&c.0)).map(|c| c.0).collect();
            on.sort_by(|&x, &y| q.codes[x].rank.total_cmp(&q.codes[y].rank));
            if q.reversed { on.reverse(); }
            if on.len() >= n { on.truncate(n); rows.push(share_row(s, &groups, &cols, Line::Net, format!("Bottom {n}"), on, None)(&a.given)); }
        }
    }
    if let Some(v) = &a.value { rows.extend(mean_rows(s, &groups, &cols, v, None)); }
    let overall = overall(s, q, a, &cols, &groups);
    Some(Table { spec: spec.clone(), title: q.grid.clone().unwrap_or_else(|| q.text.clone()), item: q.item.clone(), kind: q.kind, columns: heads(&cols, &groups), rows, overall, weighted: s.weighted() })
}

fn heads(cols: &[(Option<(String, usize)>, String)], groups: &[Group]) -> Vec<Col> {
    cols.iter().zip(groups).enumerate().map(|(i, ((c, label), g))| Col { question: c.as_ref().map(|c| c.0.clone()), code: c.as_ref().map(|c| c.1), label: label.clone(), letter: if i == 0 { String::new() } else { letters(i - 1) }, n: g.people.len(), weighted: g.w, effective: g.size() }).collect()
}

/// Marks each cell with the letters of the columns it beats, within one banner question.
fn mark(cells: &mut [Cell], cols: &[(Option<(String, usize)>, String)], sizes: &[usize], p: impl Fn(usize, usize) -> f64) {
    for i in 1..cells.len() {
        for j in 1..cells.len() {
            let same = matches!((&cols[i].0, &cols[j].0), (Some(a), Some(b)) if a.0 == b.0);
            if i == j || !same || sizes[i] < SMALL || sizes[j] < SMALL { continue; }
            let (Some(x), Some(y)) = (cells[i].value, cells[j].value) else { continue };
            if x <= y { continue; }
            let p = p(i, j);
            if p < 0.05 { cells[i].higher.push_str(&letters(j - 1)); } else if p < 0.10 { cells[i].higher.push_str(&letters(j - 1).to_lowercase()); }
        }
    }
}

/// People in both of two columns, which only happens when the banner allows several answers.
fn overlap(a: &Group, b: &Group, weights: &[f64]) -> f64 {
    if a.people.is_empty() || b.people.is_empty() { return 0.0; }
    let mut j = 0;
    let both = a.people.iter().copied().filter(|&i| { while j < b.people.len() && b.people[j] < i { j += 1; } j < b.people.len() && b.people[j] == i });
    Group::of(both.collect::<Vec<_>>().into_iter(), weights).size()
}

type Heads<'a> = &'a [(Option<(String, usize)>, String)];
fn share_row<'a>(s: &'a Survey, groups: &'a [Group], cols: Heads<'a>, kind: Line, label: String, codes: Vec<usize>, question: Option<String>) -> impl FnOnce(&[Vec<bool>]) -> Row + 'a {
    move |given| {
        let mut cells: Vec<Cell> = groups.iter().map(|g| { let (v, count) = g.share(|i| codes.iter().any(|&k| given[k][i]), &s.weights); Cell { value: (!g.people.is_empty()).then_some(v), count, higher: String::new() } }).collect();
        let shares: Vec<f64> = cells.iter().map(|c| c.value.unwrap_or(0.0)).collect();
        let sizes: Vec<usize> = groups.iter().map(|g| g.people.len()).collect();
        mark(&mut cells, cols, &sizes, |i, j| stats::proportions(shares[i], groups[i].size(), shares[j], groups[j].size(), overlap(&groups[i], &groups[j], &s.weights)));
        Row { kind, label, code: (codes.len() == 1).then(|| codes[0]), question, codes, cells }
    }
}

fn mean_rows(s: &Survey, groups: &[Group], cols: Heads, v: &[f64], question: Option<&Question>) -> Vec<Row> {
    let found: Vec<_> = groups.iter().map(|g| g.mean(v, &s.weights)).collect();
    let mut cells: Vec<Cell> = found.iter().map(|m| Cell { value: m.map(|m| m.0), count: m.map_or(0, |m| m.3), higher: String::new() }).collect();
    let sizes: Vec<usize> = found.iter().map(|m| m.map_or(0, |m| m.3)).collect();
    // overlapping columns aren't tested on averages
    mark(&mut cells, cols, &sizes, |i, j| match (found[i], found[j]) { (Some(a), Some(b)) if overlap(&groups[i], &groups[j], &s.weights) == 0.0 => stats::means(a.0, a.1, a.2, b.0, b.1, b.2), _ => f64::NAN });
    let id = question.map(|q| q.id.clone());
    let row = |kind, label: &str, cells| Row { kind, label: label.into(), code: None, question: id.clone(), codes: vec![], cells };
    let plain = |f: &dyn Fn(usize) -> Option<f64>| groups.iter().enumerate().map(|(i, _)| Cell { value: f(i), count: sizes[i], higher: String::new() }).collect::<Vec<_>>();
    vec![
        row(Line::Mean, "Mean", cells),
        row(Line::Deviation, "Standard deviation", plain(&|i| found[i].map(|m| m.1.sqrt()))),
        row(Line::Median, "Median", plain(&|i| median(&groups[i], v, &s.weights))),
    ]
}
fn median(g: &Group, v: &[f64], w: &[f64]) -> Option<f64> {
    let mut on: Vec<usize> = g.people.iter().copied().filter(|&i| v[i].is_finite()).collect();
    on.sort_by(|&a, &b| v[a].total_cmp(&v[b]));
    let half = on.iter().map(|&i| w[i]).sum::<f64>() / 2.0;
    let mut run = 0.0;
    for (k, &i) in on.iter().enumerate() {
        run += w[i];
        if (run - half).abs() < 1e-9 { return Some((v[i] + on.get(k + 1).map_or(v[i], |&j| v[j])) / 2.0); }
        if run > half { return Some(v[i]); }
    }
    None
}

/// Is there any difference across the banner question, before asking where?
fn overall(s: &Survey, q: &Question, a: &Answers, cols: Heads, groups: &[Group]) -> Vec<(String, f64, f64)> {
    let mut out: Vec<(String, f64, f64)> = vec![];
    let mut at = 1;
    while at < cols.len() {
        let id = cols[at].0.as_ref().unwrap().0.clone();
        let end = (at..cols.len()).find(|&i| cols[i].0.as_ref().unwrap().0 != id).unwrap_or(cols.len());
        let on: Vec<&Group> = groups[at..end].iter().filter(|g| g.people.len() >= SMALL).collect();
        let banner = s.question(&id).unwrap();
        let (p, v) = if banner.kind == Kind::Multi || on.len() < 2 { (f64::NAN, 0.0) } else if let Some(values) = a.value.as_ref() {
            let g: Vec<_> = on.iter().filter_map(|g| g.mean(values, &s.weights).map(|m| (m.0, m.1, m.2))).collect();
            // eta: how much of the spread is between the groups
            let (n, m) = (g.iter().map(|g| g.2).sum::<f64>(), g.iter().map(|g| g.0 * g.2).sum::<f64>() / g.iter().map(|g| g.2).sum::<f64>());
            let between = g.iter().map(|g| g.2 * (g.0 - m).powi(2)).sum::<f64>() / n;
            let within = g.iter().map(|g| g.2 * g.1).sum::<f64>() / n;
            (stats::anova(&g), (between / (between + within).max(1e-12)).sqrt())
        } else if q.closed() {
            let size: f64 = on.iter().map(|g| g.size()).sum::<f64>() / on.iter().map(|g| g.w).sum::<f64>();
            let count = |k: usize| on.iter().map(|g| g.people.iter().filter(|&&i| a.given[k][i]).map(|&i| s.weights[i]).sum()).collect::<Vec<f64>>();
            if q.kind == Kind::Multi {
                // each tick is a yes/no table of its own; the clearest one speaks for the question
                let one: Vec<(f64, f64)> = q.answers().map(|(k, _)| { let yes = count(k); let no: Vec<f64> = on.iter().zip(&yes).map(|(g, y)| g.w - y).collect(); stats::crosstab(&[yes, no], size) }).collect();
                let p = stats::holm(&one.iter().map(|x| x.0).collect::<Vec<_>>());
                (p.into_iter().filter(|p| p.is_finite()).fold(f64::NAN, f64::min), one.iter().map(|x| x.1).fold(0.0, f64::max))
            } else { stats::crosstab(&q.answers().map(|(k, _)| count(k)).collect::<Vec<_>>(), size) }
        } else { (f64::NAN, 0.0) };
        out.push((id, p, v));
        at = end;
    }
    out
}

/// A battery at a glance: one row an item, its top answers or its average.
fn battery(s: &Survey, spec: &Spec, grid: &str, items: &[&Question]) -> Table {
    let cols = columns(s, spec);
    let mut rows = vec![];
    let mut all: Vec<Group> = vec![];
    for q in items {
        let a = &s.answers[&q.id];
        let groups: Vec<Group> = cols.iter().map(|(c, _)| Group::of((0..s.data.rows).filter(|&i| a.base[i] && passes(s, &spec.filter, i) && c.as_ref().is_none_or(|(b, k)| s.answers[b].given[*k][i])), &s.weights)).collect();
        let name = q.item.clone().unwrap_or_else(|| q.text.clone());
        let codes = q.top().map(|t| t.0).or_else(|| (q.kind == Kind::Single).then(|| q.answers().take(1).map(|c| c.0).collect()));
        match (codes, &a.value) {
            (Some(codes), _) => rows.push(share_row(s, &groups, &cols, Line::Net, name, codes, Some(q.id.clone()))(&a.given)),
            (None, Some(v)) => rows.extend(mean_rows(s, &groups, &cols, v, Some(q)).into_iter().take(1).map(|mut r| { r.label = name.clone(); r })),
            _ => {}
        }
        if all.is_empty() || groups[0].people.len() > all[0].people.len() { all = groups; }
    }
    let shown = items.first().map_or(String::new(), |q| match q.top() { Some((_, n)) => format!("Top {n}"), None if q.kind == Kind::Single => q.answers().next().map_or(String::new(), |c| c.1.label.clone()), None => "Mean".into() });
    Table { spec: spec.clone(), title: grid.to_owned(), item: Some(shown), kind: items.first().map_or(Kind::Scale, |q| q.kind), columns: heads(&cols, &all), rows, overall: vec![], weighted: s.weighted() }
}
