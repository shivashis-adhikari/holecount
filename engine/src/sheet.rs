//! CSV and Excel exports from survey platforms, with their one, two or three heading rows.

use std::collections::HashSet;

use calamine::{Data as Cell, DataType, Reader, open_workbook_auto_from_rs};
use encoding_rs::{UTF_8, UTF_16BE, UTF_16LE};

use crate::data::{Cells, Column, Data};
use crate::{Problem, re};

/// Text in whatever encoding the file turned up in.
pub fn decode(b: &[u8]) -> String {
    if let Some((e, n)) = encoding_rs::Encoding::for_bom(b) { return e.decode_without_bom_handling(&b[n..]).0.into_owned(); }
    if let Ok(s) = std::str::from_utf8(b) { return s.to_owned(); }
    // UTF-16 without a mark: every other byte of plain text is zero
    let zeros = |odd: usize| b.iter().skip(odd).step_by(2).take(500).filter(|x| **x == 0).count();
    if zeros(1) > 200.min(b.len() / 8) { return UTF_16LE.decode_without_bom_handling(b).0.into_owned(); }
    if zeros(0) > 200.min(b.len() / 8) { return UTF_16BE.decode_without_bom_handling(b).0.into_owned(); }
    let mut d = chardetng::EncodingDetector::new(chardetng::Iso2022JpDetection::Deny);
    d.feed(b, true);
    let e = d.guess(None, chardetng::Utf8Detection::Allow);
    (if e == UTF_8 { encoding_rs::WINDOWS_1252 } else { e }).decode_without_bom_handling(b).0.into_owned()
}

pub fn csv(b: &[u8]) -> Result<Data, Problem> {
    let text = decode(b);
    let text = text.strip_prefix("sep=").and_then(|t| t.split_once('\n')).map_or(text.as_str(), |t| t.1);
    // the separator that splits the first lines into the most columns, evenly
    let split = |sep: u8| -> Vec<Vec<String>> {
        ::csv::ReaderBuilder::new().has_headers(false).flexible(true).delimiter(sep).from_reader(text.as_bytes())
            .records().filter_map(Result::ok).map(|r| r.iter().map(str::to_owned).collect()).collect()
    };
    let head: String = text.lines().take(60).collect::<Vec<_>>().join("\n");
    let score = |sep: u8| {
        let rows: Vec<usize> = ::csv::ReaderBuilder::new().has_headers(false).flexible(true).delimiter(sep).from_reader(head.as_bytes()).records().filter_map(Result::ok).map(|r| r.len()).collect();
        let first = rows.first().copied().unwrap_or(0);
        if first < 2 { 0.0 } else { rows.iter().filter(|&&n| n == first).count() as f64 / rows.len() as f64 * (first as f64).ln_1p() }
    };
    let sep = [b',', b';', b'\t', b'|'].into_iter().max_by(|&a, &b| score(a).total_cmp(&score(b))).unwrap();
    build(split(sep))
}

pub fn excel(b: &[u8]) -> Result<Data, Problem> {
    let mut book = open_workbook_auto_from_rs(std::io::Cursor::new(b)).map_err(|_| Problem("damaged"))?;
    // the sheet with the most in it: many exports put a cover page first
    let sheet = book.worksheets().into_iter().max_by_key(|(_, r)| r.used_cells().count()).ok_or(Problem("empty"))?.1;
    build(sheet.rows().map(|r| r.iter().map(|c| match c {
        Cell::Empty | Cell::Error(_) => String::new(),
        Cell::Float(x) => x.to_string(),
        Cell::Bool(x) => u8::from(*x).to_string(),
        other => other.as_string().unwrap_or_else(|| other.to_string()),
    }).collect()).collect())
}

fn number(s: &str, comma: bool) -> Option<f64> {
    let s = s.trim();
    let s = s.strip_suffix('%').unwrap_or(s).trim_end();
    // "nan" and "inf" parse as numbers, and "007" is a code
    if re!(r"^0\d").is_match(s) { return None; }
    if comma { return re!(r"^[-+]?\d+(?:,\d+)?$").is_match(s).then(|| s.replace(',', ".").parse().ok()).flatten(); }
    if re!(r"^[-+]?\d{1,3}(?:,\d{3})+(?:\.\d+)?$").is_match(s) { return s.replace(',', "").parse().ok(); }
    if !re!(r"^[-+]?(?:\d+\.?\d*|\.\d+)(?:[eE][-+]?\d+)?$").is_match(s) { return None; }
    s.parse().ok()
}
const BLANK: [&str; 9] = ["#n/a", "#null!", "na", "n/a", "nan", "null", "none", "-", "."];

fn build(mut rows: Vec<Vec<String>>) -> Result<Data, Problem> {
    for r in &mut rows { for c in r { if c.trim().is_empty() { c.clear(); } } }
    rows.retain(|r| r.iter().any(|c| !c.is_empty()));
    if rows.len() < 2 { return Err(Problem("empty")); }
    let wide = rows.iter().map(Vec::len).max().unwrap();
    for r in &mut rows { r.resize(wide, String::new()); }
    // a title above the headings
    while rows.len() > 2 && rows[0].iter().filter(|c| !c.is_empty()).count() <= 1 && rows[1].iter().filter(|c| !c.is_empty()).count() > 2 { rows.remove(0); }

    let first = rows.remove(0);
    let (mut names, mut labels) = (first.clone(), vec![String::new(); wide]);
    if rows.len() > 2 && rows[1].iter().any(|c| c.contains("\"ImportId\"")) {
        // Qualtrics: names, wording, then a row of its own ids
        labels = rows.remove(0);
        rows.remove(0);
    } else if rows.len() > 2 && first.iter().filter(|c| c.is_empty()).count() * 4 > wide && rows[0].iter().filter(|c| !c.is_empty()).count() * 3 > wide
        || rows[0].iter().any(|c| re!(r"^(?:Open-Ended Response|Response)$").is_match(c)) {
        // SurveyMonkey: the question over its first column only, the options underneath
        let under = rows.remove(0);
        let mut over = String::new();
        for i in 0..wide {
            if !first[i].is_empty() { over.clone_from(&first[i]); }
            let option = under[i].trim();
            let plain = option.is_empty() || re!(r"^(?:Open-Ended Response|Response)$").is_match(option);
            labels[i] = if plain { over.clone() } else { format!("[{option}] {over}") };
            names[i] = String::new();
        }
        // every column of one question shares a stem, so the set can be found again
        let (mut q, mut part, mut last) = (0, 0, String::new());
        for i in 0..wide {
            let stem = labels[i].rsplit("] ").next().unwrap().to_owned();
            if stem != last || q == 0 { q += 1; part = 0; last = stem; }
            part += 1;
            names[i] = if labels[i].starts_with('[') { format!("Q{q}_{part}") } else { format!("Q{q}") };
        }
    }

    let mut used = HashSet::new();
    let mut columns = vec![];
    for i in 0..wide {
        let values: Vec<&str> = rows.iter().map(|r| r[i].as_str()).collect();
        let full: Vec<&str> = values.iter().copied().filter(|v| !v.is_empty() && !BLANK.contains(&v.to_lowercase().as_str())).collect();
        if full.is_empty() && names[i].is_empty() { continue; }
        // a heading that is a whole question is wording, not a name
        let wording = names[i].chars().count() > 40 || names[i].contains(' ');
        if wording && labels[i].is_empty() { labels[i].clone_from(&names[i]); }
        let base = if wording || names[i].is_empty() { format!("Q{}", i + 1) } else { names[i].trim().to_owned() };
        let mut name = base.clone();
        for n in 2.. { if used.insert(name.to_lowercase()) { break; } name = format!("{base}.{n}"); }
        let share = |comma| full.iter().filter(|v| number(v, comma).is_some()).count() as f64 / full.len().max(1) as f64;
        let comma = share(true) > share(false);
        let cells = if !full.is_empty() && share(comma) == 1.0 { Cells::Number(values.iter().map(|v| number(v, comma).unwrap_or(f64::NAN)).collect()) } else {
            Cells::Text(values.iter().map(|v| v.trim().to_owned()).collect())
        };
        let mut c = Column::new(name, cells);
        c.label = labels[i].trim().to_owned();
        c.date = full.len() > 1 && full.iter().all(|v| re!(r"^\d{1,4}[-/.]\d{1,2}[-/.]\d{1,4}(?:[ T]\d{1,2}:\d{2}.*)?$").is_match(v));
        columns.push(c);
    }
    Ok(Data { columns, rows: rows.len(), weight: None, sets: vec![] })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decimal_commas_and_semicolons() {
        let d = csv("id;score;ort\n1;3,5;Köln\n2;4,0;Bonn\n3;;Köln\n".as_bytes()).unwrap();
        assert_eq!(d.columns[1].numbers()[..2], [3.5, 4.0]);
        assert!(d.columns[1].numbers()[2].is_nan());
        assert_eq!(d.columns[2].texts()[0], "Köln");
    }
    #[test]
    fn old_encodings() {
        let (b, ..) = encoding_rs::WINDOWS_1252.encode("id,ville\n1,Orléans\n2,Besançon\n3,Mâcon\n");
        assert_eq!(csv(&b).unwrap().columns[1].texts()[1], "Besançon");
    }
    #[test]
    fn qualtrics_headings() {
        let d = csv(b"Q1,Q2\n\"How old are you?\",\"Why, exactly?\"\n\"{\"\"ImportId\"\":\"\"QID1\"\"}\",\"{\"\"ImportId\"\":\"\"QID2\"\"}\"\n34,\"Price, mostly\"\n41,Taste\n").unwrap();
        assert_eq!((d.rows, d.columns[0].label.as_str(), d.columns[1].texts()[0].as_str()), (2, "How old are you?", "Price, mostly"));
    }
    #[test]
    fn surveymonkey_headings() {
        let d = csv(b"Respondent ID,Which brands do you know?,,,Why?\n,Acme,Bolt,Crux,Open-Ended Response\n1,Acme,,Crux,Cheap\n2,,Bolt,,Good\n").unwrap();
        assert_eq!(d.columns.iter().map(|c| c.label.as_str()).collect::<Vec<_>>(), ["Respondent ID", "[Acme] Which brands do you know?", "[Bolt] Which brands do you know?", "[Crux] Which brands do you know?", "Why?"]);
        assert_eq!(d.columns[2].name, "Q2_2");
    }
    #[test]
    fn leading_zeros_are_codes() {
        assert!(matches!(csv(b"zip,x\n01234,1\n04321,2\n").unwrap().columns[0].cells, Cells::Text(_)));
    }
}
