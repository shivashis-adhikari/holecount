//! Turns columns into questions: which belong together, what kind each is, which codes are answers and which aren't.
//! Survey files rarely say, so it's worked out from names, labels and values. The user can change every guess.

use std::collections::{BTreeMap, HashMap, HashSet};

use serde::{Deserialize, Serialize};

use crate::data::{Cells, Column, Data, Measure};
use crate::re;
use crate::text::plain;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind { Single, Scale, Multi, Number, Text, Date, Id, Weight, Skip }

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Part {
    /// An answer.
    Answer,
    /// "Don't know": in the base, left out of averages.
    Aside,
    /// Not asked, not answered, refused: out of the base.
    Missing,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Code {
    pub label: String,
    pub part: Part,
    /// The number in the file; for ticked boxes the number that means ticked.
    pub value: f64,
    /// Where it stands on the scale, and what averages use. Nearly always the same number, but some files
    /// code "never" as 8, after "more than once a day".
    pub rank: f64,
    /// The same when the file has words.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub word: Option<String>,
    /// Which of the question's columns it's in: ticked boxes have one each.
    #[serde(default)]
    pub column: usize,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Question {
    pub id: String,
    pub text: String,
    pub kind: Kind,
    pub columns: Vec<String>,
    pub codes: Vec<Code>,
    /// Rating questions asked about several things: what they share, and this one's thing.
    #[serde(default)]
    pub grid: Option<String>,
    #[serde(default)]
    pub item: Option<String>,
    /// A scale's good end is its first code, as in "1 = very satisfied".
    #[serde(default)]
    pub reversed: bool,
    /// Who the respondents are, as against what they think.
    #[serde(default)]
    pub about: bool,
    /// Several answers in one text column, with this between them.
    #[serde(default)]
    pub split: Option<char>,
}

impl Question {
    pub fn closed(&self) -> bool { matches!(self.kind, Kind::Single | Kind::Scale | Kind::Multi) }
    pub fn answers(&self) -> impl Iterator<Item = (usize, &Code)> { self.codes.iter().enumerate().filter(|c| c.1.part != Part::Missing) }
    /// The codes that make up the good end, and what that's called: top 2 of 5, top 3 of 11.
    pub fn top(&self) -> Option<(Vec<usize>, usize)> {
        if self.kind != Kind::Scale { return None; }
        let mut on: Vec<usize> = (0..self.codes.len()).filter(|&i| self.codes[i].part == Part::Answer).collect();
        on.sort_by(|&a, &b| self.codes[a].rank.total_cmp(&self.codes[b].rank));
        if !self.reversed { on.reverse(); }
        let n = match on.len() { 0..4 => return None, 4..=8 => 2, _ => 3 };
        on.truncate(n);
        Some((on, n))
    }
    /// 0 to 10, likelihood to recommend.
    pub fn is_nps(&self) -> bool {
        let on: Vec<f64> = self.codes.iter().filter(|c| c.part == Part::Answer).map(|c| c.value).collect();
        on.len() >= 10 && on.contains(&0.0) && on.contains(&10.0) && on.iter().all(|v| (0.0..=10.0).contains(v)) && re!(r"(?i)recommend|\bnps\b|weiterempf|recomend|recommand|aanbevel|raccomand").is_match(&self.text)
    }
}

/// Words that mean there's no answer here. Checked against whole labels.
fn part_of(label: &str) -> Part {
    let l = plain(label);
    let l = l.trim_matches(|c: char| !c.is_alphanumeric() && c != '/');
    if re!(r"^(?:not answered|no answer|not asked|no information|not applicable|not available|inapplicable|refus(?:ed|al)|prefer not to (?:say|answer|disclose)|rather not say|missing|skipped|system missing|n/?a|dna|no response|not stated|blank|legitimate skip|does not apply|unanswered|keine (?:angabe|antwort)|k\. ?a|nicht (?:zutreffend|beantwortet|gestellt)|geen (?:antwoord|opgave)|niet van toepassing|wil ik niet zeggen|sans réponse|non réponse|refus|pas de réponse|ne souhaite pas répondre|sin respuesta|no contesta|prefiero no (?:decir|contestar|responder)|nessuna risposta|sem resposta|prefiro não responder|brak odpowiedzi|उत्तर नहीं|जवाब नहीं)$").is_match(l)
        || re!(r"^(?:not answered|no answer|refused|not asked|not applicable|skipped)\b").is_match(l) { return Part::Missing; }
    if re!(r"^(?:i )?(?:don'?t|do not|dont|don`t|cannot|can't|can not) (?:know|say|remember|recall|have an opinion)\b").is_match(l)
        || re!(r"^(?:dk|dk/na|dk/ref|unsure|not sure|undecided|no opinion|unknown|hard to say|weiß (?:ich )?nicht|ich weiß (?:es )?nicht|kann ich nicht (?:sagen|beurteilen)|weet (?:ik )?niet|(?:ik )?weet (?:het |ik )?niet|geen mening|ne sais? pas|je ne sais pas|nsp|sans opinion|no s[eé]|no sabe|ns|ns/nc|non so|não sei|nie wiem|trudno powiedzieć|पता नहीं|मालूम नहीं)\b").is_match(l) { return Part::Aside; }
    Part::Answer
}

fn is_none(label: &str) -> bool {
    re!(r"(?i)^\W*(?:none|no(?:ne|thing) of (?:the|these|them)|neither|nothing|not? any|keine?s?(?: davon| der)?|nichts|geen(?: van)?|aucun|ninguno|ninguna|nessuno|nenhum|इनमें से कोई नहीं)\b").is_match(label)
}

const NO: &str = r"(?i)\b(?:not|no|never|nor|dis\w+|un(?:likely|satisf|happy|important|pleasant|trust|fair)\w*|very (?:bad|poor|low|difficult)|bad|poor|worst|worse|terrible|hate|least|lowest|nicht|nie|niemals|un\w+|niet|nooit|zeker niet|pas|jamais|insatisf\w+|nunca|mal|malo|mauvais|schlecht|slecht|weak|hard|decreas\w+|less|rarely|strongly disagree)\b";
/// Labels in the order of a scale, whichever language: used to tell opinions and frequencies from plain categories.
const SCALE: &str = r"(?i)\b(?:agree|disagree|satisf\w+|dissatisf\w+|likely|unlikely|important|unimportant|often|sometimes|rarely|never|always|excellent|good|fair|poor|bad|very|quite|extremely|somewhat|slightly|moderately|neither|neutral|times? (?:per|a)|\d*x (?:per|in)|daily|once|every (?:day|week|month)|weekly|monthly|per (?:day|week|month)|stimme|zufrieden|wahrscheinlich|wichtig|eher|sehr|teils|nie|selten|manchmal|oft|immer|eens|oneens|waarschijnlijk|zeker|tevreden|d'accord|satisfait|probable|importante?|acuerdo|satisfecho|trust|confident|concerned|interested|familiar|increase|decrease|agree\w*|low|high|easy|difficult|better|worse)\b";
const ABOUT: &str = r"(?i)\b(?:age|age ?group|ages|gender|sex|region|state|province|district|country|city|town|urban|rural|area type|settlement|income|education|educational|qualification|degree|occupation|employment|employed|working status|marital|married|children|household size|household composition|ethnic\w*|race|religion|religi\w*|kind of place|type of place|where do you live|caste|class|segment|quota|wave|sec|social grade|language|federal state|party id|migration|alter|geschlecht|bundesland|einkommen|bildung|schulabschluss|beruf|familienstand|haushaltsgröße|leeftijd|geslacht|provincie|opleiding|diploma|statuut|burgerlijke|inkomen|âge|sexe|région|revenu|diplôme|profession|edad|sexo|género|región|ingresos|educación|età|genere|sesso|idade|gênero|renda|escolaridade|wiek|płeć|आयु|लिंग|ward|municipality|palika|village|tole|mother tongue|उमेर|लिङ्ग|वडा|पालिका|नगरपालिका|गाउँपालिका|जिल्ला|प्रदेश|गाउँ|टोल|जात|जाति|जातजाति|धर्म|पेशा|शिक्षा|शैक्षिक|वैवाहिक)\b";

/// A name split into its question and its place in it: Q77__3, V05_V05A, S3r12, Q5_1_TEXT, brand.2
fn stem(name: &str) -> Option<(&str, &str)> {
    let c = re!(r"^(.*?[^_.\s])(?:_{1,2}|\.|\s)([A-Za-z]{0,6}\d{0,4}[A-Za-z]{0,5}|NONE|OTHER|other|none)$").captures(name)
        .or_else(|| re!(r"^([A-Za-z]+\d+)([a-z]|r\d+|[A-Z]\d*)$").captures(name))
        .or_else(|| re!(r"^([A-Za-z_]*[A-Za-z_])(\d+)$").captures(name))?;
    Some((c.get(1)?.as_str(), c.get(2)?.as_str()))
}

/// The wording several labels share, and what is particular to each.
fn shared(labels: &[&str]) -> (String, Vec<String>) {
    // LimeSurvey: [Option] Question
    let boxed: Vec<_> = labels.iter().filter_map(|l| re!(r"(?s)^\s*\[(.+?)\s*\]\s*(.*)$").captures(l)).collect();
    if boxed.len() == labels.len() {
        // long labels get cut off in the file, so the question may end at different places
        let start = |c: &regex::Captures| c[2].trim().chars().take(20).collect::<String>();
        let whole = boxed.iter().map(|c| c[2].trim()).max_by_key(|t| t.len()).unwrap();
        if !whole.is_empty() && boxed.iter().all(|c| start(c) == start(&boxed[0])) { return (whole.to_owned(), boxed.iter().map(|c| c[1].trim().to_owned()).collect()); }
    }
    let first: Vec<char> = labels[0].chars().collect();
    let same = |f: &dyn Fn(&str) -> Vec<char>| { let a = f(labels[0]); labels.iter().skip(1).fold(a.len(), |n, l| f(l).iter().zip(&a).take(n).take_while(|(x, y)| x == y).count()) };
    let mut front = same(&|s| s.chars().collect());
    let mut back = same(&|s| s.chars().rev().collect());
    // only whole words count as shared, and the parts must leave something
    let edge = |c: char| c.is_whitespace() || matches!(c, '_' | '-' | ':' | '.' | '/' | '?' | ')' | ']' | '(' | '[' | '–' | '…' | ',' | ';');
    while front > 0 && !edge(first[front - 1]) { front -= 1; }
    while back > 0 && !edge(first[first.len() - back]) { back -= 1; }
    let short = labels.iter().map(|l| l.chars().count()).min().unwrap_or(0);
    if front + back >= short { if front >= back { back = 0; front = front.min(short.saturating_sub(1)); while front > 0 && !edge(first[front - 1]) { front -= 1; } } else { front = 0; back = back.min(short.saturating_sub(1)); while back > 0 && !edge(first[first.len() - back]) { back -= 1; } } }
    let tidy = |s: String| s.trim().trim_matches(|c: char| matches!(c, '_' | '-' | ':' | '–' | '/' | '|' | ';' | ',')).trim().to_owned();
    let parts = labels.iter().map(|l| { let c: Vec<char> = l.chars().collect(); tidy(c[front..c.len() - back].iter().collect()) }).collect();
    let (a, b) = (tidy(first[..front].iter().collect()), tidy(first[first.len() - back..].iter().collect()));
    let common = if a.is_empty() || b.is_empty() { a + &b } else { format!("{a} … {b}") };
    (common, parts)
}

/// "FFQ legume home_dried_frequency" reads better with its underscores gone.
fn readable(s: &str) -> String {
    let s = if s.contains(' ') || s.matches('_').count() > 1 { s.replace('_', " ") } else { s.to_owned() };
    re!(r"\s+").replace_all(re!(r"<[^>]{1,60}>|&nbsp;").replace_all(&s, " ").trim(), " ").into_owned()
}

struct Seen { values: Vec<(f64, usize)>, full: usize }
fn seen(c: &Column) -> Seen {
    let mut m: BTreeMap<u64, (f64, usize)> = BTreeMap::new();
    let mut full = 0;
    for &x in c.numbers() { if !c.is_missing(x) { full += 1; m.entry((x + 0.0).to_bits()).or_insert((x, 0)).1 += 1; } }
    let mut values: Vec<_> = m.into_values().collect();
    values.sort_by(|a, b| a.0.total_cmp(&b.0));
    Seen { values, full }
}

fn says_yes(l: &str) -> bool { re!(r"^(?:yes|y|ja|oui|s[ií]|sim|tak|да|हाँ|हां|हो|छ|selected|checked|ticked|chosen|mentioned|genannt|quoted|geselecteerd|gewählt|true)$").is_match(l) }
fn says_no(l: &str) -> bool { re!(r"^(?:no|n|nein|nee|non|não|nie|нет|नहीं|होइन|छैन|not (?:selected|checked|ticked|chosen|mentioned|quoted)|unchecked|unselected|nicht (?:genannt|gewählt)|niet geselecteerd|false|0)$").is_match(l) }

/// The value that means ticked, if this column is one box out of several.
fn ticked(c: &Column, s: &Seen) -> Option<f64> {
    let label = |v: f64| c.labels.iter().find(|l| l.0 == v).map(|l| plain(&l.1));
    let values: Vec<f64> = s.values.iter().map(|v| v.0).filter(|&v| label(v).is_none_or(|l| part_of(&l) == Part::Answer)).collect();
    if values.len() > 2 || c.labels.iter().filter(|l| part_of(&l.1) == Part::Answer).count() > 2 { return None; }
    if let Some(l) = c.labels.iter().find(|l| says_yes(&plain(&l.1))) { return Some(l.0); }
    match values[..] {
        [] | [0.0] | [1.0] | [0.0, 1.0] => (c.labels.iter().all(|l| l.0 == 0.0 || l.0 == 1.0 || part_of(&l.1) != Part::Answer)).then_some(1.0),
        // some exports write the option's own number in its column and leave the rest empty
        [x] if s.full < c.len() => Some(x),
        [a, b] => if label(a).is_some_and(|l| says_no(&l)) { Some(b) } else if label(b).is_some_and(|l| says_no(&l)) { Some(a) } else { None },
        _ => None,
    }
}

fn unique(id: &str, used: &mut HashSet<String>) -> String {
    let mut out = id.to_owned();
    for n in 2.. { if used.insert(out.clone()) { break; } out = format!("{id}-{n}"); }
    out
}

pub fn find(d: &Data) -> Vec<Question> {
    let looks: Vec<Seen> = d.columns.iter().map(seen).collect();
    let mut taken = vec![false; d.columns.len()];
    let mut out: BTreeMap<usize, Question> = BTreeMap::new();
    let mut used = HashSet::new();
    let name = |i: usize| d.columns[i].name.clone();

    let boxes = |cols: &[usize], label: Option<&str>, id: &str, ticks: &[f64], out: &mut BTreeMap<usize, Question>, used: &mut HashSet<String>| {
        let labels: Vec<&str> = cols.iter().map(|&i| if d.columns[i].label.is_empty() { d.columns[i].name.as_str() } else { d.columns[i].label.as_str() }).collect();
        let (common, mut parts) = shared(&labels);
        // the label of the ticked value is the option's proper name, when each column has its own
        let own: Vec<Option<&str>> = cols.iter().zip(ticks).map(|(&i, t)| d.columns[i].labels.iter().find(|l| l.0 == *t).map(|l| l.1.trim())).collect();
        let different: HashSet<_> = own.iter().flatten().collect();
        if own.iter().all(Option::is_some) && different.len() == cols.len() { parts = own.iter().map(|o| o.unwrap().to_owned()).collect(); }
        let codes = parts.iter().enumerate().map(|(k, p)| Code { label: if p.is_empty() { labels[k].to_owned() } else { readable(p) }, part: Part::Answer, value: ticks[k], rank: k as f64, word: None, column: k }).collect();
        let text = label.filter(|l| !l.is_empty()).map_or(common, str::to_owned);
        out.insert(cols[0], Question { id: unique(id, used), text: if text.is_empty() { id.to_owned() } else { readable(&text) }, kind: Kind::Multi, columns: cols.iter().map(|&i| name(i)).collect(), codes, grid: None, item: None, reversed: false, about: false, split: None });
    };

    for s in &d.sets {
        if s.columns.iter().any(|&i| taken[i]) { continue; }
        let Some(counted) = s.counted.as_ref().and_then(|c| c.parse::<f64>().ok()) else { continue };
        for &i in &s.columns { taken[i] = true; }
        boxes(&s.columns, Some(&s.label), &s.name, &vec![counted; s.columns.len()], &mut out, &mut used);
    }

    // Runs of ticked boxes that share a name.
    let mut at = 0;
    while at < d.columns.len() {
        let Some((base, _)) = stem(&d.columns[at].name).filter(|_| !taken[at]) else { at += 1; continue };
        let mut run = vec![];
        let mut ticks = vec![];
        let mut end = at;
        while end < d.columns.len() && !taken[end] && stem(&d.columns[end].name).is_some_and(|s| s.0 == base) {
            // the "other, please say" text sits among the boxes
            if matches!(d.columns[end].cells, Cells::Text(_)) { if run.is_empty() { break; } end += 1; continue; }
            let Some(t) = ticked(&d.columns[end], &looks[end]) else { break };
            run.push(end);
            ticks.push(t);
            end += 1;
        }
        // yes/no questions that only share a prefix are questions of their own
        let labels: Vec<&str> = run.iter().map(|&i| d.columns[i].label.as_str()).collect();
        let apart = run.len() >= 2 && shared(&labels).0.chars().count() < 4 && labels.iter().any(|l| l.contains('?'));
        if run.len() >= 2 && !apart && run.iter().any(|&i| looks[i].full > 0) {
            for &i in &run { taken[i] = true; }
            let head = d.columns.iter().position(|c| c.name == base && matches!(c.cells, Cells::Text(_)));
            boxes(&run, None, base, &ticks, &mut out, &mut used);
            // Alongside its boxes the platform wrote the same answers as "2;3;5".
            if let Some(h) = head.filter(|&h| !taken[h] && is_code_list(&d.columns[h])) { taken[h] = true; }
        }
        at = end.max(at + 1);
    }

    // The same in a plain spreadsheet, where only the headings tell: "Why not? Too far", "Why not? No money", or Kobo's "why_not/far".
    let asked = |i: usize| -> Option<&str> {
        let c = &d.columns[i];
        let s = if c.label.is_empty() { &c.name } else { &c.label };
        let (at, n) = s.find('?').map(|a| (a, 1)).filter(|(a, n)| !s[a + n..].trim().is_empty()).or_else(|| s.rfind('/').map(|a| (a, 1)).filter(|(a, n)| *a > 0 && !s[a + n..].trim().is_empty()))?;
        (!taken[i]).then_some(&s[..at + n])
    };
    // in a spreadsheet the words themselves are in the cells
    let tick = |i: usize| match &d.columns[i].cells {
        Cells::Number(_) => ticked(&d.columns[i], &looks[i]).filter(|_| looks[i].full > 0),
        Cells::Text(v) => { let mut on = v.iter().map(|x| plain(x)).filter(|x| !x.is_empty()).peekable(); (on.peek().is_some() && on.all(|x| says_yes(&x) || says_no(&x))).then_some(1.0) }
    };
    let mut runs: Vec<(Vec<usize>, Vec<f64>)> = vec![];
    let mut at = 0;
    while at < d.columns.len() {
        let (mut run, mut ticks) = (vec![], vec![]);
        if let Some(q) = asked(at) { while let Some(t) = (at + run.len() < d.columns.len() && asked(at + run.len()) == Some(q)).then(|| tick(at + run.len())).flatten() { run.push(at + run.len()); ticks.push(t); } }
        at += run.len().max(1);
        if run.len() >= 3 { runs.push((run, ticks)); }
    }
    for (run, ticks) in runs {
        for &i in &run { taken[i] = true; }
        boxes(&run, None, &name(run[0]), &ticks, &mut out, &mut used);
    }

    for (i, c) in d.columns.iter().enumerate() {
        if taken[i] { continue; }
        let mut q = Question { id: unique(&c.name, &mut used), text: if c.label.is_empty() { c.name.clone() } else { readable(&c.label) }, kind: Kind::Skip, columns: vec![name(i)], codes: vec![], grid: None, item: None, reversed: false, about: false, split: None };
        match &c.cells {
            Cells::Number(_) => number_question(d, i, &looks[i], &mut q),
            Cells::Text(v) => text_question(c, v, &mut q),
        }
        out.insert(i, q);
    }

    let mut all: Vec<Question> = out.into_values().collect();
    grids(&mut all, d);
    for q in &mut all { q.about = q.closed() && q.grid.is_none() && (re!(ABOUT).is_match(&q.text) && crate::text::words(&q.text) <= 14 || re!(r"(?i)^(?:age|sex|gender|region|income|educ\w*)\d*(?:_?(?:cat|group|grp|rec\w*))?$").is_match(&q.id)) && !matches!(q.kind, Kind::Multi) && !re!(SCALE).is_match(q.codes.first().map_or("", |c| &c.label)); }
    all
}

fn number_question(d: &Data, i: usize, s: &Seen, q: &mut Question) {
    let c = &d.columns[i];
    if s.full == 0 { return; }
    if c.date { q.kind = Kind::Date; return; }
    if paradata(c) { return; }
    let about = format!("{} {}", c.name, c.label);
    let weighty = re!(r"(?i)(?:^|[\W_])(?:weight\w*|wgt\w*|wt\w*|gewicht\w*|poids|peso|ponder\w*|raking|rim)(?:$|[\W_\d])").is_match(&about) && !re!(r"(?i)\b(?:kg|kilo|lbs?|pounds?|body|gain|loss|bmi)\b").is_match(&about);
    if d.weight == Some(i) || weighty && c.labels.is_empty() && s.values[0].0 >= 0.0 && s.values.len() > 5 && s.values.iter().any(|v| v.0.fract() != 0.0) { q.kind = Kind::Weight; return; }
    let whole = s.values.iter().all(|v| v.0.fract() == 0.0);
    let counts_up = whole && s.full == c.len() && s.values.len() == c.len() && c.len() > 20;
    if c.labels.is_empty() && (counts_up || re!(r"(?i)^(?:id|resp(?:ondent)?_?(?:id|nr|no)|case_?(?:id|no)?|record_?id|serial)$").is_match(&c.name)) { q.kind = Kind::Id; return; }

    let label = |v: f64| c.labels.iter().find(|l| l.0 == v).map(|l| l.1.trim());
    // values with a label that says there is no answer, or that the file declares missing
    let mut codes: Vec<Code> = c.labels.iter().map(|(v, l)| Code { label: l.trim().to_owned(), part: if c.is_missing(*v) { match part_of(l) { Part::Aside => Part::Aside, _ => Part::Missing } } else { part_of(l) }, value: *v, rank: *v, word: None, column: 0 }).collect();
    let answers: Vec<f64> = s.values.iter().map(|v| v.0).filter(|&v| label(v).is_none_or(|l| part_of(l) == Part::Answer)).collect();
    let bare = answers.iter().filter(|&&v| label(v).is_none()).count();
    // a slider with names on its ends, or an age
    if !whole || answers.len() > 12 && bare * 2 > answers.len() {
        q.kind = Kind::Number;
        q.codes = codes.into_iter().filter(|c| c.part != Part::Answer).collect();
        return;
    }
    for &v in &answers { if label(v).is_none() { codes.push(Code { label: format!("{v}"), part: Part::Answer, value: v, rank: v, word: None, column: 0 }); } }
    // files list labels for codes nobody chose; keep those, but drop unlabelled negatives posing as answers
    if codes.iter().any(|c| c.part == Part::Answer && c.value > 0.0) { for c in &mut codes { if c.value < 0.0 && label(c.value).is_none() { c.part = Part::Missing; } } }
    codes.sort_by(|a, b| a.value.total_cmp(&b.value));
    let on: Vec<&Code> = codes.iter().filter(|c| c.part == Part::Answer).collect();
    let mean_like = on.iter().filter(|c| re!(SCALE).is_match(&c.label)).count();
    let digits = on.iter().filter(|c| re!(r"^\W*\d+\W*$").is_match(&c.label)).count();
    let steps = on.windows(2).all(|w| w[1].value - w[0].value == 1.0);
    let rating = on.len() >= 3 && on.len() <= 11 && (steps && (digits >= on.len() - 2 || digits + mean_like.min(3) >= on.len() - 1) && digits > 0 && on[0].value <= 1.0 && (bare == 0 || on.len() >= 4) || mean_like * 2 >= on.len());
    let ordered = c.measure == Measure::Ordinal && on.len() >= 3 && !re!(ABOUT).is_match(&q.text);
    q.kind = if rating || ordered { Kind::Scale } else { Kind::Single };
    if q.kind == Kind::Scale && let (Some(a), Some(b)) = (on.first(), on.last()) { q.reversed = re!(NO).is_match(&b.label) && !re!(NO).is_match(&a.label); }
    q.codes = codes;
    let on: Vec<usize> = (0..q.codes.len()).filter(|&i| q.codes[i].part == Part::Answer).collect();
    if q.kind == Kind::Scale && on.len() >= 4 {
        let never = |i: usize| re!(r"(?i)^\W*(?:never|not at all|nie|niemals|nooit|jamais|nunca|mai|कभी नहीं)\b").is_match(&q.codes[i].label);
        let often = |i: usize| re!(r"(?i)\b(?:daily|per (?:day|week|month)|a (?:day|week|month)|every day|always|often|times|täglich|dagelijks)\b").is_match(&q.codes[i].label);
        let (first, last) = (on[0], on[on.len() - 1]);
        // rising up to "several times a day" and then "never"
        if never(last) && often(on[on.len() - 2]) && often(first) && re!(r"(?i)\b(?:less|once|1x|month|year|rarely|seldom)\b").is_match(&q.codes[first].label) {
            q.codes[last].rank = q.codes[first].rank - 1.0;
            q.reversed = false;
        }
    }
}

/// What the survey platform wrote about the session, which nobody answered.
fn paradata(c: &Column) -> bool {
    timed(c) || re!(r"(?i)^(?:lastpage|submitdate|startdate|datestamp|startlanguage|seed|token|ipaddr\w*|refurl|user_?agent|interviewtime|(?:session_?)?duration\w*|.*_?duration_?(?:in_)?(?:sec|min|ms)\w*|loi|minutes|seconds|progress|finished|status|recorded_?date|(?:response_?|session_?)?time_?spent|total_?time|(?:start|end)_?time|latitude|longitude|location(?:latitude|longitude)|distribution_?channel|q_\w+)$").is_match(&c.name)
}
/// Its label says it is the length of the interview, whatever its name is.
fn timed(c: &Column) -> bool {
    matches!(c.cells, Cells::Number(_)) && c.labels.is_empty() && re!(r"(?i)\b(?:interview|survey|questionnaire|session|response|completion)\b.{0,20}\b(?:duration|length|time)\b|\b(?:duration|length|time) (?:of|taken for|spent on|to complete) (?:the )?(?:interview|survey|questionnaire)\b|^(?:total )?duration(?: \(?in (?:seconds|minutes|ms|milliseconds)\)?)?$|\b(?:interviewdauer|bearbeitungszeit|interviewduur|durée (?:de l'|du )(?:entretien|interview|questionnaire)|duración de la (?:entrevista|encuesta))\b").is_match(&c.label)
}
/// The column that says how long the interview took.
pub fn duration(d: &Data) -> Option<usize> {
    d.columns.iter().position(|c| matches!(c.cells, Cells::Number(_)) && re!(r"(?i)^(?:interviewtime|(?:session_?)?duration\w*|.*duration.*|loi|total_?time|(?:response_?|session_?)?time_?spent|minutes|seconds)$").is_match(&c.name) && seen(c).values.len() > 10).or_else(|| d.columns.iter().position(|c| timed(c) && seen(c).values.len() > 10))
}

/// Ages in years get a second column with them in bands, which is what tables are cut by.
pub fn add_age_bands(d: &mut Data) {
    let banded = |c: &Column| c.labels.iter().filter(|l| re!(r"\d\d\s*(?:-|–|to|bis|tot|à)\s*\d\d").is_match(&l.1)).count() >= 2 && re!(r"(?i)\b(?:age|alter|leeftijd|edad|âge|età|idade)").is_match(&format!("{} {}", c.name, c.label));
    if d.columns.iter().any(banded) { return; }
    let is_age = |c: &Column| re!(r"(?i)^(?:.*\b(?:your age|how old|age in years|hoe oud|wie alt|quel âge|cu[aá]ntos años|quanti anni)\b.*|age|alter|leeftijd|edad|età|idade|(?:exact|current|respondent'?s?) age|age of respondent)\W*$").is_match(if c.label.is_empty() { &c.name } else { &c.label });
    let Some(i) = d.columns.iter().position(|c| {
        let s = seen(c);
        is_age(c) && s.values.len() > 12 && s.values.iter().all(|v| (10.0..=110.0).contains(&v.0) || part_of(c.labels.iter().find(|l| l.0 == v.0).map_or("", |l| &l.1)) != Part::Answer)
    }) else { return };
    const EDGES: [f64; 7] = [18.0, 25.0, 35.0, 45.0, 55.0, 65.0, 200.0];
    let c = &d.columns[i];
    let cells = c.numbers().iter().map(|&x| if c.is_missing(x) || x < 10.0 || x > 110.0 { f64::NAN } else { EDGES.iter().position(|e| x < *e).unwrap() as f64 }).collect::<Vec<_>>();
    let mut band = Column::new(format!("{}_band", c.name), Cells::Number(cells.clone()));
    band.label = "Age group".into();
    band.measure = Measure::Nominal;
    band.labels = ["Under 18", "18-24", "25-34", "35-44", "45-54", "55-64", "65 and over"].iter().enumerate().filter(|(k, _)| cells.contains(&(*k as f64))).map(|(k, l)| (k as f64, (*l).to_owned())).collect();
    d.columns.insert(i + 1, band);
    for s in &mut d.sets { for k in &mut s.columns { if *k > i { *k += 1; } } }
    if let Some(w) = &mut d.weight && *w > i { *w += 1; }
}

/// "2;3;5", or "1" and "none" in a column where others have several.
fn is_code_list(c: &Column) -> bool {
    let full: Vec<&String> = c.texts().iter().filter(|v| !v.is_empty()).collect();
    !full.is_empty() && full.iter().all(|v| re!(r"(?i)^(?:\d{1,3}|none|other)(?:\s*[;,|]\s*(?:\d{1,3}|none|other))*$").is_match(v))
}

fn text_question(c: &Column, v: &[String], q: &mut Question) {
    let full: Vec<&str> = v.iter().map(|s| s.trim()).filter(|s| !s.is_empty()).collect();
    if full.is_empty() { return; }
    if c.date { q.kind = Kind::Date; return; }
    if paradata(c) { return; }
    let mut count: HashMap<&str, usize> = HashMap::new();
    for s in &full { *count.entry(s).or_default() += 1; }
    let named: HashMap<&str, &str> = c.words.iter().map(|(a, b)| (a.trim(), b.trim())).collect();
    let long = full.iter().map(|s| crate::text::words(s)).sum::<usize>() as f64 / full.len() as f64;
    if named.is_empty() && count.len() == full.len() && full.len() == v.len() && long <= 1.2 && v.len() > 20 { q.kind = Kind::Id; return; }

    let code = |word: &str| Code { label: named.get(word).unwrap_or(&word).to_string(), part: part_of(named.get(word).unwrap_or(&word)), value: 0.0, rank: 0.0, word: Some(word.to_owned()), column: 0 };
    // several answers in one cell
    for sep in [';', '|', ','] {
        let several = full.iter().filter(|s| s.contains(sep)).count();
        if several * 20 < full.len() || several < 5 { continue; }
        let mut parts: HashMap<&str, usize> = HashMap::new();
        for s in &full { for p in s.split(sep).map(str::trim).filter(|p| !p.is_empty()) { *parts.entry(p).or_default() += 1; } }
        let common: usize = parts.values().filter(|&&n| n * 100 >= full.len() && n >= 2).sum();
        // commas are also just commas: every piece has to be one of a few set phrases
        if parts.len() >= 2 && parts.len() <= 40 && parts.len() * 3 <= full.len().max(12) && common as f64 >= 0.95 * parts.values().sum::<usize>() as f64 {
            let mut words: Vec<(&str, usize)> = parts.into_iter().collect();
            words.sort_by(|a, b| a.0.parse::<f64>().unwrap_or(f64::MAX).total_cmp(&b.0.parse::<f64>().unwrap_or(f64::MAX)).then(b.1.cmp(&a.1)).then(a.0.cmp(b.0)));
            q.kind = Kind::Multi;
            q.split = Some(sep);
            q.codes = words.iter().map(|w| code(w.0)).collect();
            return;
        }
    }
    let few = count.len() <= 30 && (count.len() * 5 <= full.len() || count.len() <= 3 && full.len() >= 6) && long < 8.0;
    if !named.is_empty() || few {
        let mut words: Vec<(&str, usize)> = count.into_iter().collect();
        words.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
        q.codes = words.iter().map(|w| code(w.0)).collect();
        q.kind = Kind::Single;
        order_words(q);
        return;
    }
    q.kind = Kind::Text;
}

/// Puts worded answers into their natural order when they have one: a known scale, or "18-24", "25-34".
fn order_words(q: &mut Question) {
    const LADDERS: [&[&str]; 11] = [
        &["strongly disagree", "disagree|somewhat disagree|tend to disagree|slightly disagree", "neither agree nor disagree|neutral|neither|undecided", "agree|somewhat agree|tend to agree|slightly agree", "strongly agree"],
        &["very dissatisfied|extremely dissatisfied", "dissatisfied|somewhat dissatisfied|fairly dissatisfied", "neither satisfied nor dissatisfied|neutral|neither", "satisfied|somewhat satisfied|fairly satisfied", "very satisfied|extremely satisfied"],
        &["very unlikely|extremely unlikely|definitely not", "unlikely|somewhat unlikely|fairly unlikely|probably not", "neither likely nor unlikely|neutral|might or might not", "likely|somewhat likely|fairly likely|probably", "very likely|extremely likely|definitely"],
        &["never", "rarely|seldom|hardly ever", "sometimes|occasionally", "often|frequently|usually", "always|very often"],
        &["very poor|terrible", "poor|bad", "fair|average|okay|ok", "good", "very good", "excellent"],
        &["not at all important|very unimportant", "slightly important|not very important|unimportant", "moderately important|neutral", "important|fairly important", "very important|extremely important"],
        &["not at all", "a little|slightly|not much", "somewhat|moderately", "quite a bit|quite|a lot", "very much|very|a great deal|extremely"],
        &["never", "less often|less than monthly|once a year", "monthly|once a month", "2-3 times a month", "weekly|once a week", "2-3 times a week|several times a week", "daily|every day", "several times a day"],
        &["much worse", "worse|somewhat worse", "about the same|same", "better|somewhat better", "much better"],
        &["low", "medium|middle", "high"],
        &["no", "maybe|not sure", "yes"],
    ];
    let answers: Vec<String> = q.codes.iter().filter(|c| c.part == Part::Answer).map(|c| plain(&c.label)).collect();
    let mut rank: Option<Vec<f64>> = None;
    for ladder in LADDERS {
        let at: Option<Vec<f64>> = answers.iter().map(|a| ladder.iter().position(|r| r.split('|').any(|w| w == a)).map(|i| i as f64 + 1.0)).collect();
        if let Some(at) = at && at.iter().map(|x| *x as usize).collect::<HashSet<_>>().len() == at.len() && at.len() >= 2 { rank = Some(at); break; }
    }
    let scale = rank.is_some() && answers.len() >= 3;
    // "Under 18", "18-24", "65+", "£20,000 to £30,000", "3. Tend to agree"
    let lead = |a: &String| -> Option<f64> {
        let n: f64 = re!(r"\d[\d,. ]*").find(a)?.as_str().replace([',', ' '], "").trim_end_matches('.').parse().ok()?;
        Some(if re!(r"^(?:under|below|less|up to|<|unter|moins|menos|bis)").is_match(a) { n - 0.5 } else if re!(r"^(?:over|above|more|>|über|plus)").is_match(a) { n + 0.5 } else { n })
    };
    if rank.is_none() { rank = answers.iter().map(lead).collect::<Option<Vec<_>>>().filter(|r| { let s: HashSet<u64> = r.iter().map(|x| x.to_bits()).collect(); s.len() == r.len() }); }
    let mut n = 0;
    for c in &mut q.codes { c.value = if c.part == Part::Answer { n += 1; rank.as_ref().map_or(n as f64, |r| r[n - 1]) } else { 1e6 }; }
    q.codes.sort_by(|a, b| a.value.total_cmp(&b.value));
    for (i, c) in q.codes.iter_mut().enumerate() { c.value = i as f64 + 1.0; c.rank = c.value; }
    if scale { q.kind = Kind::Scale; }
}

/// Neighbouring questions with the same answers are one question asked about several things.
fn grids(all: &mut [Question], d: &Data) {
    let label = |q: &Question| d.columns.iter().find(|c| c.name == q.columns[0]).map(|c| if c.label.is_empty() { c.name.clone() } else { c.label.clone() }).unwrap_or_default();
    let on = |q: &Question| -> Vec<(String, u64)> { q.codes.iter().filter(|c| c.part == Part::Answer).map(|c| (plain(&c.label), c.value.to_bits())).collect() };
    let base = |q: &Question| stem(&q.id).map(|s| s.0.to_owned());
    let mut at = 0;
    while at < all.len() {
        let mut end = at + 1;
        if matches!(all[at].kind, Kind::Scale | Kind::Number | Kind::Single) {
            let first = on(&all[at]);
            let same = |b: &Question| all[at].kind == b.kind && if b.kind == Kind::Number { !b.codes.is_empty() && all[at].codes == b.codes } else { first.len() >= 2 && first == on(b) };
            while end < all.len() && same(&all[end]) { end += 1; }
        }
        // two batteries on the same scale, one after the other
        let turn = (at + 1..end).find(|&i| base(&all[i]) != base(&all[i - 1]));
        if let Some(t) = turn && t - at >= 2 && end - t >= 2 && base(&all[t]) == base(&all[t + 1]) { end = t; }
        let run = &mut all[at..end];
        let answers = on(&run[0]).len();
        let enough = match run[0].kind { Kind::Single => run.len() >= 3 && answers <= 7, _ => run.len() >= 2 };
        if enough {
            let labels: Vec<String> = run.iter().map(label).collect();
            let (common, parts) = shared(&labels.iter().map(String::as_str).collect::<Vec<_>>());
            let distinct = parts.iter().filter(|p| !p.is_empty()).collect::<HashSet<_>>().len() == parts.len();
            let named = base(&run[0]).is_some() && run.iter().all(|q| base(q) == base(&run[0]));
            if distinct && (named || common.chars().count() >= 8) {
                let title = if common.is_empty() { base(&run[0]).unwrap_or_default() } else { readable(&common) };
                let graded = run[0].kind == Kind::Single && answers >= 4 && shares_a_word(&run[0]);
                for (q, p) in run.iter_mut().zip(parts) {
                    q.grid = Some(title.clone());
                    q.item = Some(readable(&p));
                    if graded { q.kind = Kind::Scale; }
                }
            }
        }
        at = end;
    }
}
/// "Not comfortable", "a little comfortable", "very comfortable": in any language a scale repeats itself.
fn shares_a_word(q: &Question) -> bool {
    let labels: Vec<HashSet<String>> = q.codes.iter().filter(|c| c.part == Part::Answer).map(|c| plain(&c.label).split(|c: char| !c.is_alphanumeric()).filter(|w| w.chars().count() >= 4).map(str::to_owned).collect()).collect();
    labels.iter().flatten().any(|w| labels.iter().filter(|l| l.contains(w)).count() * 2 > labels.len())
}

/// Everyone's answers to one question: who is in the base, who gave each answer, and the number to average.
pub struct Answers { pub base: Vec<bool>, pub given: Vec<Vec<bool>>, pub value: Option<Vec<f64>> }

pub fn answers(d: &Data, q: &Question) -> Answers {
    let n = d.rows;
    let cols: Vec<&Column> = q.columns.iter().filter_map(|name| d.columns.iter().find(|c| &c.name == name)).collect();
    let mut base = vec![false; n];
    let mut given = vec![vec![false; n]; q.codes.len()];
    let mut value = None;
    if cols.len() != q.columns.len() || cols.is_empty() { return Answers { base, given, value }; }
    match q.kind {
        Kind::Multi if q.split.is_none() => {
            for (k, code) in q.codes.iter().enumerate() {
                let Some(c) = cols.get(code.column) else { continue };
                if let Cells::Text(v) = &c.cells { for (i, x) in v.iter().enumerate() { let x = plain(x); given[k][i] = says_yes(&x); base[i] |= given[k][i] || says_no(&x); } continue; }
                let out: Vec<f64> = c.labels.iter().filter(|l| part_of(&l.1) == Part::Missing).map(|l| l.0).collect();
                for (i, &x) in c.numbers().iter().enumerate() {
                    if !c.is_missing(x) && !out.contains(&x) { base[i] = true; given[k][i] = x == code.value; }
                }
            }
            // With a "none of these" box, someone who ticked nothing at all was never asked.
            // Files where only ticks are written say nothing about who was asked, so there it's whoever ticked something.
            let only_ticks = q.codes.iter().all(|k| match &cols[k.column].cells { Cells::Number(v) => v.iter().all(|x| x.is_nan() || *x == k.value), Cells::Text(v) => v.iter().all(|x| !says_no(&plain(x))) });
            if only_ticks || q.codes.iter().any(|c| is_none(&c.label)) { for i in 0..n { base[i] &= given.iter().any(|g| g[i]); } }
        }
        Kind::Multi => {
            let at: HashMap<&str, usize> = q.codes.iter().enumerate().filter_map(|(k, c)| Some((c.word.as_deref()?, k))).collect();
            for (i, s) in cols[0].texts().iter().enumerate() {
                for p in s.split(q.split.unwrap()) { if let Some(&k) = at.get(p.trim()) { given[k][i] = true; base[i] |= q.codes[k].part != Part::Missing; } }
            }
        }
        Kind::Single | Kind::Scale => {
            let mut v = vec![f64::NAN; n];
            let mut put = |i: usize, k: usize| {
                let code = &q.codes[k];
                if code.part == Part::Missing { return; }
                base[i] = true;
                given[k][i] = true;
                if code.part == Part::Answer { v[i] = code.rank; }
            };
            match &cols[0].cells {
                Cells::Number(x) => {
                    let at: HashMap<u64, usize> = q.codes.iter().enumerate().map(|(k, c)| ((c.value + 0.0).to_bits(), k)).collect();
                    for (i, x) in x.iter().enumerate() { if let Some(&k) = at.get(&(x + 0.0).to_bits()) { put(i, k); } }
                }
                Cells::Text(x) => {
                    let at: HashMap<&str, usize> = q.codes.iter().enumerate().filter_map(|(k, c)| Some((c.word.as_deref()?, k))).collect();
                    for (i, x) in x.iter().enumerate() { if let Some(&k) = at.get(x.trim()) { put(i, k); } }
                }
            }
            if q.kind == Kind::Scale { value = Some(v); }
        }
        Kind::Number | Kind::Weight => {
            let out: HashSet<u64> = q.codes.iter().filter(|c| c.part != Part::Answer).map(|c| (c.value + 0.0).to_bits()).collect();
            let v: Vec<f64> = cols[0].numbers().iter().map(|&x| if cols[0].is_missing(x) || out.contains(&(x + 0.0).to_bits()) { f64::NAN } else { x }).collect();
            for (b, x) in base.iter_mut().zip(&v) { *b = x.is_finite(); }
            value = Some(v);
        }
        Kind::Text => for (b, s) in base.iter_mut().zip(cols[0].texts()) { *b = !s.trim().is_empty(); },
        _ => {}
    }
    Answers { base, given, value }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn number(name: &str, label: &str, v: &[f64], labels: &[(f64, &str)]) -> Column {
        let mut c = Column::new(name, Cells::Number(v.to_vec()));
        c.label = label.into();
        c.labels = labels.iter().map(|l| (l.0, l.1.to_owned())).collect();
        c
    }
    fn data(columns: Vec<Column>) -> Data { Data { rows: columns[0].len(), columns, weight: None, sets: vec![] } }
    fn cycle(v: &[f64], n: usize) -> Vec<f64> { v.iter().copied().cycle().take(n).collect() }

    #[test]
    fn missing_codes_leave_the_base_and_dont_knows_leave_the_mean() {
        let d = data(vec![number("q", "How satisfied are you?", &cycle(&[1.0, 5.0, 5.0, 8.0, -9.0], 50), &[(1.0, "Very dissatisfied"), (2.0, "Dissatisfied"), (3.0, "Neither"), (4.0, "Satisfied"), (5.0, "Very satisfied"), (8.0, "Don't know"), (-9.0, "Not answered")])]);
        let q = &find(&d)[0];
        let a = answers(&d, q);
        assert_eq!((q.kind, q.reversed, a.base.iter().filter(|b| **b).count()), (Kind::Scale, false, 40));
        assert_eq!(a.value.unwrap().iter().filter(|x| x.is_finite()).count(), 30);
        assert_eq!(q.top().unwrap(), (vec![4, 5].into_iter().map(|i| q.codes.iter().position(|c| c.value == i as f64).unwrap()).rev().collect(), 2));
    }
    #[test]
    fn a_scale_that_starts_with_its_good_end() {
        let d = data(vec![number("q", "", &cycle(&[1.0, 2.0, 3.0, 4.0], 40), &[(1.0, "Strongly agree"), (2.0, "Agree"), (3.0, "Disagree"), (4.0, "Strongly disagree")])]);
        assert!(find(&d)[0].reversed);
    }
    #[test]
    fn never_after_daily_goes_to_the_bottom() {
        let d = data(vec![number("q", "", &cycle(&[1.0, 2.0, 3.0, 4.0], 40), &[(1.0, "Less than once a month"), (2.0, "Once a week"), (3.0, "Every day"), (4.0, "Never")])]);
        let q = &find(&d)[0];
        assert_eq!(answers(&d, q).value.unwrap()[..4], [1.0, 2.0, 3.0, 0.0]);
    }
    #[test]
    fn ticked_boxes_with_a_none_box_leave_out_whoever_was_not_asked() {
        let l = [(0.0, "not selected"), (1.0, "x")];
        let d = data(vec![
            number("Q4__1", "Brands known - Acme", &cycle(&[1.0, 0.0, 0.0, 1.0], 40), &l),
            number("Q4__2", "Brands known - Bolt", &cycle(&[1.0, 0.0, 0.0, 0.0], 40), &l),
            number("Q4__3", "Brands known - None of these", &cycle(&[0.0, 1.0, 0.0, 0.0], 40), &l),
        ]);
        let q = &find(&d)[0];
        assert_eq!((q.kind, q.text.as_str(), q.codes[1].label.as_str()), (Kind::Multi, "Brands known", "Bolt"));
        assert_eq!(answers(&d, q).base.iter().filter(|b| **b).count(), 30);
    }
    #[test]
    fn boxes_known_only_by_their_headings() {
        let l = [(0.0, "No"), (1.0, "Yes")];
        for heads in [["What kept you? Too far", "What kept you? No medicine", "What kept you? Staff are rude"], ["kept/far", "kept/medicine", "kept/staff"]] {
            let mut c: Vec<_> = heads.iter().enumerate().map(|(i, h)| number(&format!("Q{}", i + 4), h, &cycle(&[1.0, 0.0, 0.0, 1.0], 40), &l)).collect();
            c.push(number("Q9", "Did you go? ", &cycle(&[1.0, 0.0], 40), &l));
            let q = find(&data(c));
            assert_eq!((q.len(), q[0].kind, q[0].codes.len(), q[1].kind), (2, Kind::Multi, 3, Kind::Single), "{heads:?}");
            let words = |w: [&str; 4]| heads.iter().map(|h| Column::new(*h, Cells::Text((0..40).map(|i| w[i % 4].into()).collect()))).collect::<Vec<_>>();
            let d = data(words(["Yes", "No", "", "yes"]));
            let q = find(&d);
            let a = answers(&d, &q[0]);
            let n = |v: &[bool]| v.iter().filter(|b| **b).count();
            assert_eq!((q.len(), q[0].kind, n(&a.base), n(&a.given[2])), (1, Kind::Multi, 30, 20), "{heads:?}");
            assert_eq!(find(&data(words(["It was closed", "No", "", "yes"]))).len(), 3);
        }
    }
    #[test]
    fn several_answers_in_one_cell() {
        let v: Vec<String> = ["Price;Taste", "Taste", "", "Price;Taste;Other"].iter().cycle().take(60).map(|s| (*s).into()).collect();
        let d = data(vec![Column::new("why", Cells::Text(v))]);
        let q = &find(&d)[0];
        assert_eq!((q.kind, q.codes.len()), (Kind::Multi, 3));
        assert_eq!(answers(&d, q).base.iter().filter(|b| **b).count(), 45);
    }
    #[test]
    fn worded_answers_get_their_order_back() {
        let v: Vec<String> = ["25-34", "18-24", "65+", "Under 18"].iter().cycle().take(60).map(|s| (*s).into()).collect();
        let w: Vec<String> = ["Agree", "Strongly agree", "Neutral", "Disagree"].iter().cycle().take(60).map(|s| (*s).into()).collect();
        let q = find(&data(vec![Column::new("Age", Cells::Text(v)), Column::new("Q1", Cells::Text(w))]));
        assert_eq!(q[0].codes.iter().map(|c| c.label.as_str()).collect::<Vec<_>>(), ["Under 18", "18-24", "25-34", "65+"]);
        assert_eq!((q[0].about, q[1].kind, q[1].codes[3].label.as_str()), (true, Kind::Scale, "Strongly agree"));
    }
    #[test]
    fn ages_get_bands() {
        let mut d = data(vec![number("age", "How old are you?", &cycle(&(17..70).map(f64::from).collect::<Vec<_>>(), 200), &[])]);
        add_age_bands(&mut d);
        let q = find(&d);
        assert_eq!((q[0].kind, q[1].text.as_str(), q[1].codes.len(), q[1].about), (Kind::Number, "Age group", 7, true));
    }
}
