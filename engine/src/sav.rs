//! SPSS system files, .sav and .zsav, read and written. The format isn't published;
//! this follows the PSPP project's description of it.

use std::collections::HashMap;
use std::io::Read;

use encoding_rs::{Encoding, UTF_8, WINDOWS_1252};

use crate::Problem;
use crate::data::{Cells, Column, Data, Measure, Missing, Set};

const DAMAGED: Problem = Problem("damaged");

struct Bytes<'a> { b: &'a [u8], at: usize, big: bool }
impl<'a> Bytes<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], Problem> {
        let s = self.b.get(self.at..self.at.checked_add(n).ok_or(DAMAGED)?).ok_or(DAMAGED)?;
        self.at += n;
        Ok(s)
    }
    fn i32(&mut self) -> Result<i32, Problem> { let b = self.take(4)?.try_into().unwrap(); Ok(if self.big { i32::from_be_bytes(b) } else { i32::from_le_bytes(b) }) }
    fn i64(&mut self) -> Result<i64, Problem> { let b = self.take(8)?.try_into().unwrap(); Ok(if self.big { i64::from_be_bytes(b) } else { i64::from_le_bytes(b) }) }
    fn f64(&mut self) -> Result<f64, Problem> { let b = self.take(8)?.try_into().unwrap(); Ok(if self.big { f64::from_be_bytes(b) } else { f64::from_le_bytes(b) }) }
    fn size(&mut self) -> Result<usize, Problem> { usize::try_from(self.i32()?).map_err(|_| DAMAGED) }
}

/// One variable record. A long text takes several.
struct Var { short: String, label: Vec<u8>, width: usize, first: usize, missing: Vec<Missing>, date: bool }

/// What the 8 bytes of a case hold, one entry per element.
#[derive(Clone, Copy)]
enum Slot { Number(usize), Text(usize), Skip }

pub fn read(b: &[u8]) -> Result<Data, Problem> {
    let zipped = match b.get(..4) { Some(b"$FL2") => false, Some(b"$FL3") => true, _ => return Err(Problem("kind")) };
    let mut r = Bytes { b, at: 64, big: false };
    let layout = r.i32()?;
    r.big = !(1..=3).contains(&layout);
    r.i32()?; // elements per case, which some writers get wrong
    let compression = r.i32()?;
    let weight_at = r.i32()?;
    r.i32()?; // cases, -1 when unknown
    let bias = r.f64()?;
    r.take(84)?;

    let mut vars: Vec<Var> = vec![];
    let mut elements = 0;
    let mut labels: Vec<(Vec<([u8; 8], Vec<u8>)>, Vec<usize>)> = vec![];
    let mut code_page = 0;
    let mut encoding_name = String::new();
    let (mut long_names, mut very_long, mut display, mut sets, mut long_labels) = (vec![], vec![], vec![], vec![], vec![]);
    loop {
        match r.i32()? {
            2 => {
                let width = r.i32()?;
                let (labelled, missing) = (r.i32()?, r.i32()?);
                let print = r.i32()?;
                r.i32()?;
                let short = String::from_utf8_lossy(r.take(8)?).trim_end().to_owned();
                let label = if labelled == 1 { let n = r.size()?; let l = r.take(n)?.to_vec(); r.take(n.next_multiple_of(4) - n)?; l } else { vec![] };
                let mut values = vec![];
                for _ in 0..missing.unsigned_abs().min(3) { values.push(r.f64()?); }
                if width >= 0 {
                    // text columns only ever declare blanks and the like as missing
                    let missing = if width > 0 { vec![] } else if missing < 0 && values.len() >= 2 {
                        let mut m = vec![Missing::Range(values[0], values[1])];
                        m.extend(values.get(2).map(|&v| Missing::Value(v)));
                        m
                    } else { values.into_iter().map(Missing::Value).collect() };
                    let format = (print >> 16) & 0xff;
                    vars.push(Var { short, label, width: width as usize, first: elements, missing, date: matches!(format, 20 | 22 | 23 | 24 | 38 | 39 | 41) });
                }
                elements += 1;
            }
            3 => {
                let n = r.size()?;
                let mut set = vec![];
                for _ in 0..n {
                    let value: [u8; 8] = r.take(8)?.try_into().unwrap();
                    let len = r.take(1)?[0] as usize;
                    let text = r.take(len)?.to_vec();
                    r.take((len + 1).next_multiple_of(8) - len - 1)?;
                    set.push((value, text));
                }
                if r.i32()? != 4 { return Err(DAMAGED); }
                let n = r.size()?;
                let mut to = vec![];
                for _ in 0..n { to.push(r.size()?); }
                labels.push((set, to));
            }
            6 => { let n = r.size()?; r.take(n.checked_mul(80).ok_or(DAMAGED)?)?; }
            7 => {
                let kind = r.i32()?;
                let (size, count) = (r.size()?, r.size()?);
                let body = r.take(size.checked_mul(count).ok_or(DAMAGED)?)?;
                match kind {
                    3 if count >= 8 => { let mut p = Bytes { b: body, at: 28, big: r.big }; code_page = p.i32()?; }
                    7 | 19 => sets.extend_from_slice(body),
                    11 => { let mut p = Bytes { b: body, at: 0, big: r.big }; for _ in 0..count { display.push(p.i32()?); } }
                    13 => long_names = body.to_vec(),
                    14 => very_long = body.to_vec(),
                    20 => encoding_name = String::from_utf8_lossy(body).trim().to_owned(),
                    21 => long_labels = body.to_vec(),
                    _ => {}
                }
            }
            999 => { r.i32()?; break; }
            _ => return Err(DAMAGED),
        }
    }

    let encoding = Encoding::for_label(encoding_name.as_bytes())
        .or_else(|| match code_page { 65001 => Some(UTF_8), 1250..=1258 => Encoding::for_label(format!("windows-{code_page}").as_bytes()), 932 => Some(encoding_rs::SHIFT_JIS), 936 => Some(encoding_rs::GBK), 949 => Some(encoding_rs::EUC_KR), 950 => Some(encoding_rs::BIG5), 874 => Some(encoding_rs::WINDOWS_874), 28591 => Some(WINDOWS_1252), 28592 => Some(encoding_rs::ISO_8859_2), 28605 => Some(encoding_rs::ISO_8859_15), _ => None })
        .unwrap_or(if std::str::from_utf8(&b[..r.at.min(b.len())]).is_ok() { UTF_8 } else { WINDOWS_1252 });
    let say = |b: &[u8]| encoding.decode_without_bom_handling(b).0.trim_end_matches([' ', '\0', '\u{FFFD}']).to_owned();

    // SHORT=long, tab between
    let pairs = |b: &[u8]| -> HashMap<String, String> { say(b).split(['\t', '\0']).filter_map(|p| p.split_once('=')).map(|(k, v)| (k.trim().to_uppercase(), v.trim().to_owned())).collect() };
    let names = pairs(&long_names);
    let widths: HashMap<String, usize> = pairs(&very_long).into_iter().filter_map(|(k, v)| Some((k, v.parse().ok()?))).collect();

    // Texts over 255 bytes are split over several variables, 252 bytes of width to each.
    let mut slots = vec![Slot::Skip; elements];
    let mut columns: Vec<(Column, Vec<usize>)> = vec![]; // with the elements each starts at
    let mut at = 0;
    while at < vars.len() {
        let v = &vars[at];
        let width = widths.get(&v.short.to_uppercase()).copied().filter(|&w| w > 255).unwrap_or(v.width);
        let parts = if width > 255 { width.div_ceil(252).min(vars.len() - at) } else { 1 };
        let mut c = Column::new(names.get(&v.short.to_uppercase()).unwrap_or(&v.short).clone(), if width == 0 { Cells::Number(vec![]) } else { Cells::Text(vec![]) });
        c.label = say(&v.label);
        c.missing.clone_from(&v.missing);
        c.date = v.date;
        c.measure = match display.len() / vars.len().max(1) { n @ 2..=3 => match display[at * n] { 1 => Measure::Nominal, 2 => Measure::Ordinal, 3 => Measure::Scale, _ => Measure::Unknown }, _ => Measure::Unknown };
        let index = columns.len();
        let mut starts = vec![];
        for p in &vars[at..at + parts] {
            starts.push(p.first);
            if width == 0 { slots[p.first] = Slot::Number(index); } else {
                for e in p.first..(p.first + p.width.div_ceil(8)).min(elements) { slots[e] = Slot::Text(index); }
            }
        }
        columns.push((c, starts));
        at += parts;
    }
    let by_element: HashMap<usize, usize> = columns.iter().enumerate().map(|(i, c)| (c.1[0], i)).collect();
    let by_name: HashMap<String, usize> = columns.iter().enumerate().flat_map(|(i, c)| [(c.0.name.to_uppercase(), i), (vars.iter().find(|v| v.first == c.1[0]).unwrap().short.to_uppercase(), i)]).collect();

    for (set, to) in &labels {
        for e in to {
            let Some(&i) = e.checked_sub(1).and_then(|e| by_element.get(&e)) else { continue };
            let c = &mut columns[i].0;
            for (value, text) in set {
                match c.cells {
                    Cells::Number(_) => c.labels.push((if r.big { f64::from_be_bytes(*value) } else { f64::from_le_bytes(*value) }, say(text))),
                    Cells::Text(_) => c.words.push((say(value), say(text))),
                }
            }
        }
    }
    read_long_labels(&long_labels, r.big, &say, |name, value, text| if let Some(&i) = by_name.get(&name.to_uppercase()) { columns[i].0.words.push((value, text)); });
    let sets = read_sets(&say(&sets), &by_name);

    let mut inflated = vec![];
    if zipped {
        inflate(b, r.at, r.big, &mut inflated)?;
        r = Bytes { b: &inflated, at: 0, big: r.big };
    }
    let rows = read_cases(&mut r, compression != 0, bias, &slots, &mut columns, &say)?;
    let weight = usize::try_from(weight_at).ok().and_then(|w| by_element.get(&w.checked_sub(1)?).copied());
    Ok(Data { columns: columns.into_iter().map(|c| c.0).collect(), rows, weight, sets })
}

fn read_cases(r: &mut Bytes, compressed: bool, bias: f64, slots: &[Slot], columns: &mut [(Column, Vec<usize>)], say: &impl Fn(&[u8]) -> String) -> Result<usize, Problem> {
    let mut commands: &[u8] = &[];
    let mut rows = 0;
    let mut text: Vec<Vec<u8>> = vec![vec![]; columns.len()];
    if slots.is_empty() { return Ok(0); }
    'cases: loop {
        for t in &mut text { t.clear(); }
        for (e, slot) in slots.iter().enumerate() {
            let mut number = None;
            let mut raw = [b' '; 8];
            if compressed {
                loop {
                    if commands.is_empty() {
                        if r.at + 8 > r.b.len() { if e > 0 { return Err(DAMAGED); } break 'cases; }
                        commands = r.take(8)?;
                    }
                    let c = commands[0];
                    commands = &commands[1..];
                    match c {
                        0 => continue,
                        252 => { if e > 0 { return Err(DAMAGED); } break 'cases; }
                        253 => raw = r.take(8)?.try_into().unwrap(),
                        254 => {}
                        255 => number = Some(f64::NAN),
                        c => number = Some(f64::from(c) - bias),
                    }
                    break;
                }
            } else {
                if r.at >= r.b.len() && e == 0 { break 'cases; }
                raw = r.take(8)?.try_into().unwrap();
            }
            match *slot {
                Slot::Number(i) => {
                    let x = number.unwrap_or_else(|| if r.big { f64::from_be_bytes(raw) } else { f64::from_le_bytes(raw) });
                    if let Cells::Number(v) = &mut columns[i].0.cells { v.push(if x == -f64::MAX { f64::NAN } else { x }); }
                }
                Slot::Text(i) => {
                    // each 256-byte part carries 255 bytes of text
                    if columns[i].1.len() > 1 && columns[i].1.contains(&e) && e != columns[i].1[0] { text[i].pop(); }
                    text[i].extend_from_slice(&raw);
                }
                Slot::Skip => {}
            }
        }
        for (i, (c, _)) in columns.iter_mut().enumerate() { if let Cells::Text(v) = &mut c.cells { v.push(say(&text[i])); } }
        rows += 1;
    }
    Ok(rows)
}

fn inflate(b: &[u8], at: usize, big: bool, out: &mut Vec<u8>) -> Result<(), Problem> {
    let mut h = Bytes { b, at, big };
    h.i64()?;
    let trailer = usize::try_from(h.i64()?).map_err(|_| DAMAGED)?;
    let mut t = Bytes { b, at: trailer, big };
    t.take(20)?;
    for _ in 0..t.size()? {
        t.i64()?;
        let from = usize::try_from(t.i64()?).map_err(|_| DAMAGED)?;
        let (full, packed) = (t.size()?, t.size()?);
        let part = b.get(from..from.checked_add(packed).ok_or(DAMAGED)?).ok_or(DAMAGED)?;
        flate2::read::ZlibDecoder::new(part).take(full as u64).read_to_end(out).map_err(|_| DAMAGED)?;
    }
    Ok(())
}

fn read_long_labels(b: &[u8], big: bool, say: &impl Fn(&[u8]) -> String, mut add: impl FnMut(String, String, String)) {
    let mut r = Bytes { b, at: 0, big };
    let mut one = || -> Result<(), Problem> {
        let n = r.size()?;
        let name = say(r.take(n)?);
        r.size()?;
        for _ in 0..r.size()? {
            let n = r.size()?;
            let value = say(r.take(n)?);
            let n = r.size()?;
            add(name.clone(), value, say(r.take(n)?));
        }
        Ok(())
    };
    while one().is_ok() {}
}

/// `$name=D1 1 5 label Q1A Q1B` for ticked boxes, `$name=C 5 label Q1 Q2` for several answers in several columns.
fn read_sets(s: &str, names: &HashMap<String, usize>) -> Vec<Set> {
    let mut sets = vec![];
    for line in s.split('\n') {
        let Some((name, rest)) = line.split_once('=') else { continue };
        let mut rest = rest;
        let counted_text = |rest: &mut &str| -> Option<String> {
            let (n, after) = rest.split_once(' ')?;
            let n: usize = n.trim().parse().ok()?;
            let out = after.get(..n)?.to_owned();
            *rest = after.get(n..)?.trim_start();
            Some(out)
        };
        let counted = match rest.chars().next() {
            Some('C') => { rest = rest[1..].trim_start(); None }
            Some('D') => { rest = &rest[1..]; counted_text(&mut rest).map(|s| s.trim().to_owned()) }
            // "E 11 ..." says where the labels come from first
            Some('E') => { rest = rest[1..].trim_start(); rest = rest.split_once(' ').map_or("", |x| x.1); counted_text(&mut rest).map(|s| s.trim().to_owned()) }
            _ => continue,
        };
        let Some(label) = counted_text(&mut rest) else { continue };
        let columns: Vec<usize> = rest.split_whitespace().filter_map(|n| names.get(&n.to_uppercase()).copied()).collect();
        if columns.len() > 1 { sets.push(Set { name: name.trim_start_matches('$').to_owned(), label, columns, counted }); }
    }
    sets
}

/// Writes an uncompressed UTF-8 file that SPSS, PSPP, R and Python all read.
pub fn write(d: &Data) -> Vec<u8> {
    let mut o: Vec<u8> = vec![];
    let int = |o: &mut Vec<u8>, x: usize| o.extend((x as i32).to_le_bytes());
    let pad = |o: &mut Vec<u8>, s: &[u8], n: usize| { let s = &s[..s.len().min(n)]; o.extend(s); o.resize(o.len() + n - s.len(), b' '); };
    let cut = |s: &str, n: usize| -> String { let mut e = s.len().min(n); while !s.is_char_boundary(e) { e -= 1; } s[..e].to_owned() };
    let width = |c: &Column| match &c.cells { Cells::Number(_) => 0, Cells::Text(v) => v.iter().map(String::len).max().unwrap_or(1).clamp(1, 32_767) };
    // (column, part, width of the part, short name)
    let mut parts = vec![];
    for (i, c) in d.columns.iter().enumerate() {
        let w = width(c);
        let n = if w > 255 { w.div_ceil(252) } else { 1 };
        for p in 0..n { parts.push((i, p, if n == 1 { w } else if p + 1 < n { 255 } else { w - 252 * (n - 1) }, format!("V{:X}", parts.len()))); }
    }
    let elements: usize = parts.iter().map(|p| p.2.div_ceil(8).max(1)).sum();
    let mut starts = vec![0; d.columns.len()];
    let mut e = 1;
    for (i, p, w, _) in &parts { if *p == 0 { starts[*i] = e; } e += w.div_ceil(8).max(1); }

    o.extend(b"$FL2");
    pad(&mut o, b"@(#) SPSS DATA FILE Holecount", 60);
    int(&mut o, 2); int(&mut o, elements); int(&mut o, 0); int(&mut o, d.weight.map_or(0, |w| starts[w])); int(&mut o, d.rows);
    o.extend(100f64.to_le_bytes());
    pad(&mut o, b"01 Jan 2600:00:00", 17);
    pad(&mut o, b"", 64);
    o.extend([0; 3]);
    for (i, p, w, short) in &parts {
        let c = &d.columns[*i];
        int(&mut o, 2); int(&mut o, *w);
        let label = cut(&c.label, 252);
        int(&mut o, usize::from(*p == 0 && !label.is_empty()));
        let missing: Vec<f64> = c.missing.iter().filter_map(|m| if let Missing::Value(v) = m { Some(*v) } else { None }).take(3).collect();
        let range = c.missing.iter().find_map(|m| if let Missing::Range(a, b) = m { Some((*a, *b)) } else { None });
        let (n, list): (i32, Vec<f64>) = match range { _ if *w > 0 => (0, vec![]), Some((a, b)) => { let mut l = vec![a, b]; l.extend(missing.first()); (-(l.len() as i32), l) } None => (missing.len() as i32, missing) };
        o.extend(n.to_le_bytes());
        let decimals = usize::from(c.numbers().iter().any(|x| x.is_finite() && x.fract() != 0.0)) * 2;
        let format = if *w > 0 { (1 << 16) | (w << 8) } else if c.date { (22 << 16) | (20 << 8) } else { (5 << 16) | (8 << 8) | decimals };
        int(&mut o, format); int(&mut o, format);
        pad(&mut o, short.as_bytes(), 8);
        if *p == 0 && !label.is_empty() { int(&mut o, label.len()); pad(&mut o, label.as_bytes(), label.len().next_multiple_of(4)); }
        for v in list { o.extend(v.to_le_bytes()); }
        for _ in 1..w.div_ceil(8).max(1) { int(&mut o, 2); o.extend((-1i32).to_le_bytes()); o.extend([0; 16]); pad(&mut o, b"", 8); }
    }
    for (i, c) in d.columns.iter().enumerate() {
        if c.labels.is_empty() { continue; }
        int(&mut o, 3); int(&mut o, c.labels.len());
        for (v, l) in &c.labels {
            let l = cut(l, 120);
            o.extend(v.to_le_bytes()); o.push(l.len() as u8);
            pad(&mut o, l.as_bytes(), (l.len() + 1).next_multiple_of(8) - 1);
        }
        int(&mut o, 4); int(&mut o, 1); int(&mut o, starts[i]);
    }
    let extra = |o: &mut Vec<u8>, kind, size, body: &[u8]| { int(o, 7); int(o, kind); int(o, size); int(o, body.len() / size); o.extend(body); };
    extra(&mut o, 3, 4, &[1, 0, 0, -1, 1, 1, 2, 65001i32].map(i32::to_le_bytes).concat());
    extra(&mut o, 4, 8, &[-f64::MAX, f64::MAX, -f64::MAX.next_down()].map(f64::to_le_bytes).concat());
    let shown: Vec<u8> = parts.iter().flat_map(|(i, _, w, _)| [match d.columns[*i].measure { Measure::Ordinal => 2, Measure::Scale => 3, _ => 1 }, 8.max(*w as i32 / 8).min(40), i32::from(*w == 0)]).flat_map(i32::to_le_bytes).collect();
    extra(&mut o, 11, 4, &shown);
    let mut taken = std::collections::HashSet::new();
    let long: Vec<String> = parts.iter().filter(|p| p.1 == 0).map(|(i, _, _, short)| {
        let base = safe_name(&d.columns[*i].name);
        let mut name = base.clone();
        for n in 2.. { if taken.insert(name.to_uppercase()) { break; } name = format!("{}_{n}", cut(&base, 58)); }
        format!("{short}={name}")
    }).collect();
    extra(&mut o, 13, 1, long.join("\t").as_bytes());
    let very: String = parts.iter().filter(|p| p.1 == 0 && width(&d.columns[p.0]) > 255).map(|(i, _, _, short)| format!("{short}={:05}\0\t", width(&d.columns[*i]))).collect();
    if !very.is_empty() { extra(&mut o, 14, 1, very.as_bytes()); }
    extra(&mut o, 20, 1, b"UTF-8");
    int(&mut o, 999); int(&mut o, 0);
    for r in 0..d.rows {
        for (i, p, w, _) in &parts {
            match &d.columns[*i].cells {
                Cells::Number(v) => o.extend(if v[r].is_nan() { -f64::MAX } else { v[r] }.to_le_bytes()),
                Cells::Text(v) => { let s = v[r].as_bytes(); pad(&mut o, &s[(p * 255).min(s.len())..((p * 255) + w).min(s.len())], w.next_multiple_of(8)); }
            }
        }
    }
    o
}

fn safe_name(s: &str) -> String {
    let mut n: String = s.chars().map(|c| if c.is_alphanumeric() || matches!(c, '_' | '.' | '@' | '#' | '$') { c } else { '_' }).collect();
    if !n.starts_with(|c: char| c.is_alphabetic() || c == '@') { n.insert(0, 'V'); }
    let mut end = n.len().min(64);
    while !n.is_char_boundary(end) { end -= 1; }
    n[..end].trim_end_matches(['.', '_']).to_owned()
}
