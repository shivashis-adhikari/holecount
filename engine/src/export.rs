//! What leaves the app: tables in Excel, the report in Word and PowerPoint with charts that can be edited there,
//! and the data with everything that was done to it.

use std::collections::BTreeSet;
use std::io::{Cursor, Write};

use rust_xlsxwriter::{Color, Format, FormatAlign, FormatBorder, Url, Workbook, XlsxError};

use crate::Problem;
use crate::coding::empty;
use crate::data::{Cells, Column, Data};
use crate::findings::{Chart, Coded, Fact, Matrix, Quote, THEMES, chart, shares, title};
use crate::report::Report;
use crate::talk::{Talk, clock};
use crate::tables::{Line, Spec, Survey, Table, build};
use crate::text::short;
use crate::vars::Kind;

impl From<XlsxError> for Problem { fn from(e: XlsxError) -> Self { eprintln!("{e}"); Self("disk") } }

const DARK: u32 = 0x3D_3D3D;
const INK: u32 = 0x1F_1F1F;
const GREY: u32 = 0x6B_6B6B;

// ---- Excel ----

/// Every question by every banner column: percentages, letters, bases, averages.
pub fn tables(s: &Survey, cut: &[String], name: &str, texts: &[Coded]) -> Result<Vec<u8>, Problem> {
    let mut specs: Vec<Spec> = vec![];
    let mut grids = BTreeSet::new();
    for q in s.questions.iter().filter(|q| q.closed() || q.kind == Kind::Number) {
        if let Some(g) = &q.grid && q.kind != Kind::Multi && s.questions.iter().filter(|x| x.grid.as_ref() == Some(g) && x.kind == q.kind).count() > 1 && grids.insert(g.clone()) {
            specs.push(Spec { question: q.id.clone(), banner: cut.to_vec(), grid: true, ..Default::default() });
        }
        specs.push(Spec { question: q.id.clone(), banner: cut.to_vec(), ..Default::default() });
    }
    let made: Vec<Table> = crate::each(&specs, crate::cores(), |x| build(s, x)).into_iter().flatten().filter(|t| t.columns[0].n > 0 && !t.rows.is_empty()).collect();
    if made.is_empty() { return Err(Problem("notable")); }

    let font = |f: Format| f.set_font_name("Calibri").set_font_size(10).set_font_color(Color::RGB(INK));
    let plain = font(Format::new());
    let bold = font(Format::new()).set_bold();
    let grey = font(Format::new()).set_font_color(Color::RGB(GREY));
    let head = font(Format::new()).set_text_wrap().set_align(FormatAlign::Center).set_align(FormatAlign::VerticalCenter);
    let over = head.clone().set_bold().set_border_bottom(FormatBorder::Thin);
    let letter = grey.clone().set_align(FormatAlign::Center);
    let line = letter.clone().set_border_bottom(FormatBorder::Thin);
    let share = plain.clone().set_num_format("0%");
    let net = bold.clone().set_num_format("0%");
    let number = plain.clone().set_num_format("0.00");
    let nps = bold.clone().set_num_format("+0;-0;0");
    let count = grey.clone().set_num_format("#,##0");
    let mark = font(Format::new()).set_font_size(8).set_font_color(Color::RGB(DARK)).set_bold();
    let link = font(Format::new()).set_font_color(Color::RGB(DARK));

    let mut book = Workbook::new();
    let mut index = rust_xlsxwriter::Worksheet::new();
    index.set_name("Index")?.set_screen_gridlines(false);
    let mut sheet = rust_xlsxwriter::Worksheet::new();
    sheet.set_name("Tables")?.set_screen_gridlines(false);
    index.write_with_format(0, 0, name, &font(Format::new()).set_font_size(14).set_bold())?;
    let n = s.included.iter().filter(|x| **x).count();
    index.write_with_format(1, 0, format!("{n} people{}. Letters mark a column that is higher than the column with that letter: capitals at the 95% level, small letters at 90%. Columns under 30 people are not tested.", if s.weighted() { ", weighted" } else { "" }), &grey)?;
    index.set_column_width(0, 8)?.set_column_width(1, 100)?.set_column_width(2, 12)?;
    index.write_with_format(3, 0, "Table", &bold)?.write_with_format(3, 1, "Question", &bold)?.write_with_format(3, 2, "Base", &bold)?;
    index.set_freeze_panes(4, 0)?;
    sheet.set_column_width(0, 46)?;
    sheet.set_freeze_panes(0, 1)?;

    let mut at = 0u32;
    for (k, t) in made.iter().enumerate() {
        let k = k as u32 + 1;
        let grid = t.spec.grid;
        let q = s.question(&t.spec.question).unwrap();
        let what = if grid { format!("{} (summary)", t.title) } else { title(q) };
        index.write_url_with_format(3 + k, 0, Url::new(format!("internal:Tables!A{}", at + 1)).set_text(k.to_string()), &link)?;
        index.write_with_format(3 + k, 1, short(&what, 250), &plain)?.write_with_format(3 + k, 2, t.columns[0].n as f64, &count)?;
        sheet.write_with_format(at, 0, format!("{k}. {what}"), &bold)?;
        let mut note = if grid { format!("{}, by item. The base differs by item where not everyone was asked.", t.item.clone().unwrap_or_default()) } else { "Everyone who was asked and answered".into() };
        if q.id.starts_with(THEMES) {
            let said = texts.iter().find(|t| format!("{THEMES}{}", t.id) == q.id).map_or(0, |t| t.coding.sample.iter().filter(|u| t.coding.said.contains_key(u)).count());
            note = format!("Open answers coded by an AI model{}", if said >= 30 { format!(", checked on a random sample of {said}. These are the codes as they stand; corrected totals are in the report.") } else { ", not checked by a person.".into() });
        }
        sheet.write_with_format(at + 1, 0, note, &grey)?;
        at += 2;
        // the banner: its question over its answers, two cells to a column
        let col = |i: usize| (1 + 2 * i) as u16;
        let mut i = 1;
        while i < t.columns.len() {
            let id = &t.columns[i].question;
            let end = (i..t.columns.len()).find(|&j| &t.columns[j].question != id).unwrap_or(t.columns.len());
            let text = id.as_ref().and_then(|b| s.question(b)).map_or(String::new(), |b| short(&b.text, 120));
            sheet.merge_range(at, col(i), at, col(end - 1) + 1, &text, &over)?;
            i = end;
        }
        for (i, c) in t.columns.iter().enumerate() {
            sheet.merge_range(at + 1, col(i), at + 1, col(i) + 1, &c.label, &head)?;
            sheet.merge_range(at + 2, col(i), at + 2, col(i) + 1, &c.letter, &line)?;
        }
        sheet.write_blank(at + 2, 0, &line)?;
        at += 3;
        sheet.write_with_format(at, 0, if s.weighted() { "Base (unweighted)" } else { "Base" }, &grey)?;
        for (i, c) in t.columns.iter().enumerate() { sheet.write_with_format(at, col(i), c.n as f64, &count)?; }
        at += 1;
        if s.weighted() {
            sheet.write_with_format(at, 0, "Effective base", &grey)?;
            for (i, c) in t.columns.iter().enumerate() { sheet.write_with_format(at, col(i), c.effective, &count)?; }
            at += 1;
        }
        for r in &t.rows {
            let f = match r.kind { Line::Answer => &share, Line::Net => if grid { &share } else { &net }, Line::Nps => &nps, _ => &number };
            sheet.write_with_format(at, 0, &r.label, if matches!(r.kind, Line::Net | Line::Nps) && !grid { &bold } else { &plain })?;
            for (i, c) in r.cells.iter().enumerate() {
                match c.value { Some(v) => sheet.write_with_format(at, col(i), v, f)?, None => sheet.write_with_format(at, col(i), "-", &grey)? };
                if !c.higher.is_empty() { sheet.write_with_format(at, col(i) + 1, &c.higher, &mark)?; }
            }
            at += 1;
        }
        at += 2;
    }
    let most = made.iter().map(|t| t.columns.len()).max().unwrap_or(1);
    for i in 0..most { sheet.set_column_width((1 + 2 * i) as u16, 9)?.set_column_width((2 + 2 * i) as u16, 6)?; }
    book.push_worksheet(index);
    book.push_worksheet(sheet);
    Ok(book.save_to_buffer()?)
}

/// The codebook and every coded text, with the words each code rests on.
pub fn coding(texts: &[Coded], s: Option<&Survey>, m: Option<&Matrix>) -> Result<Vec<u8>, Problem> {
    if texts.is_empty() { return Err(Problem("nocoding")); }
    let mut book = Workbook::new();
    let bold = Format::new().set_bold().set_border_bottom(FormatBorder::Thin);
    let share = Format::new().set_num_format("0.0%");
    let wrap = Format::new().set_text_wrap().set_align(FormatAlign::Top);
    let mut taken = BTreeSet::new();
    for t in texts {
        let mut name = |end: &str| {
            let cleaned: String = t.title.chars().filter(|c| !"[]:*?/\\'".contains(*c)).take(20).collect();
            let base = if cleaned.trim().is_empty() { "Text" } else { cleaned.trim() };
            (0..).map(|n| if n == 0 { format!("{base} {end}") } else { format!("{base} {n} {end}") }).find(|n| taken.insert(n.to_lowercase())).unwrap()
        };
        let w = book.add_worksheet().set_name(name("themes"))?;
        for (i, h) in ["Theme", "What counts", if t.interviews { "People" } else { "Share" }, "Low", "High", "Coded", "Two passes agree (kappa)", "Checked by a person", "Agrees with the person (kappa)"].iter().enumerate() { w.write_with_format(0, i as u16, *h, &bold)?; }
        w.set_column_width(0, 34)?.set_column_width(1, 80)?.set_freeze_panes(1, 0)?;
        for (r, x) in shares(s, t).iter().enumerate() {
            let r = r as u32 + 1;
            let theme = t.coding.theme(x.theme).unwrap();
            w.write(r, 0, &theme.name)?.write_with_format(r, 1, &theme.about, &wrap)?;
            if t.interviews { w.write(r, 2, x.people as f64)?; } else { w.write_with_format(r, 2, x.share, &share)?; }
            if let (Some(l), Some(h)) = (x.low, x.high) { w.write_with_format(r, 3, l, &share)?.write_with_format(r, 4, h, &share)?; }
            w.write(r, 5, x.count as f64)?;
            if let Some(k) = t.coding.passes.get(&x.theme).filter(|k| k.is_finite()) { w.write(r, 6, (*k * 100.0).round() / 100.0)?; }
            w.write(r, 7, x.checked as f64)?;
            if let Some(k) = x.kappa { w.write(r, 8, (k * 100.0).round() / 100.0)?; }
        }
        let w = book.add_worksheet().set_name(name("coded"))?;
        let mut headers: Vec<&str> = if t.interviews { vec!["Person", "Speaker", "Question", "Text", "Coded by", "Evidence"] } else { vec!["Row", "Text", "Coded by", "Evidence"] };
        let lead_cols = headers.len() as u16;
        for (i, h) in headers.drain(..).enumerate() { w.write_with_format(0, i as u16, h, &bold)?; }
        for (i, x) in t.coding.themes.iter().enumerate() { w.write_with_format(0, lead_cols + i as u16, &x.name, &bold)?; }
        if t.interviews {
            w.set_column_width(1, 18)?.set_column_width(2, 42)?.set_column_width(3, 90)?.set_column_width(5, 48)?.set_freeze_panes(1, 4)?;
        } else {
            w.set_column_width(1, 90)?.set_column_width(3, 48)?.set_freeze_panes(1, 2)?;
        }
        let mut r = 0;
        for (i, u) in t.units.iter().enumerate() {
            if empty(&u.text) { continue; }
            r += 1;
            let on = t.coding.themes_of(i);
            let evidence = t.coding.coded.get(i).map(|c| {
                c.marks.iter().filter(|m| on.contains(&m.theme)).filter_map(|m| {
                    let quote = u.text.get(m.start..m.end)?.trim();
                    let tname = t.coding.theme(m.theme).map_or("", |x| x.name.as_str());
                    (!quote.is_empty()).then(|| format!("{tname}: \"{quote}\""))
                }).collect::<Vec<_>>().join("; ")
            }).unwrap_or_default();
            let by = if t.coding.said.contains_key(&i) || t.coding.fixed.contains_key(&i) { "Person" } else { "AI" };
            if t.interviews {
                w.write(r, 0, u.from as f64 + 1.0)?.write(r, 1, &u.speaker)?.write_with_format(r, 2, short(&u.question, 1000), &wrap)?.write_with_format(r, 3, short(&u.text, 32_000), &wrap)?.write(r, 4, by)?.write_with_format(r, 5, short(&evidence, 4000), &wrap)?;
            } else {
                w.write(r, 0, u.from as f64 + 1.0)?.write_with_format(r, 1, short(&u.text, 32_000), &wrap)?.write(r, 2, by)?.write_with_format(r, 3, short(&evidence, 4000), &wrap)?;
            }
            for (k, x) in t.coding.themes.iter().enumerate() { if on.contains(&x.id) { w.write(r, lead_cols + k as u16, 1)?; } }
        }
    }
    if let Some(m) = m {
        let w = book.add_worksheet().set_name("Who said what")?;
        for (i, h) in ["Person", "Group"].into_iter().chain(m.themes.iter().map(|t| t.1.as_str())).enumerate() { w.write_with_format(0, i as u16, h, &bold)?; w.set_column_width(i as u16, if i < 2 { 22 } else { 44 })?; }
        w.set_freeze_panes(1, 1)?;
        for (r, x) in m.rows.iter().enumerate() {
            let r = r as u32 + 1;
            w.write_with_format(r, 0, &x.name, &wrap)?.write_with_format(r, 1, &x.group, &wrap)?;
            for (i, c) in x.cells.iter().enumerate() { if let Some(c) = c { w.write_with_format(r, i as u16 + 2, &c.text, &wrap)?; } }
        }
    }
    Ok(book.save_to_buffer()?)
}

// ---- The data itself ----

/// The people who count, with the weights that were used and a column for each theme.
pub fn coded_data(s: &Survey, texts: &[Coded]) -> Data {
    let keep: Vec<usize> = (0..s.data.rows).filter(|&i| s.included[i]).collect();
    let pick = |c: &Column| { let mut n = Column { name: c.name.clone(), label: c.label.clone(), cells: Cells::Number(vec![]), labels: c.labels.clone(), words: c.words.clone(), missing: c.missing.clone(), measure: c.measure, date: c.date }; n.cells = match &c.cells { Cells::Number(v) => Cells::Number(keep.iter().map(|&i| v[i]).collect()), Cells::Text(v) => Cells::Text(keep.iter().map(|&i| v[i].clone()).collect()) }; n };
    let mut d = Data { columns: s.data.columns.iter().map(pick).collect(), rows: keep.len(), weight: s.data.weight, sets: s.data.sets.clone() };
    let mut taken: BTreeSet<String> = d.columns.iter().map(|c| c.name.to_lowercase()).collect();
    let mut free = |want: String| {
        let name = (0..).map(|n| if n == 0 { want.clone() } else { format!("{want}_{n}") }).find(|n| !taken.contains(&n.to_lowercase())).unwrap();
        taken.insert(name.to_lowercase());
        name
    };
    if s.weighted() {
        let mut w = Column::new(free("holecount_weight".into()), Cells::Number(keep.iter().map(|&i| s.weights[i]).collect()));
        w.label = "Weight used in the analysis".into();
        d.weight = Some(d.columns.len());
        d.columns.push(w);
    }
    for t in texts.iter().filter(|t| !t.interviews) {
        let Some(a) = s.answers.get(&format!("{THEMES}{}", t.id)) else { continue };
        for (k, x) in t.coding.themes.iter().enumerate() {
            let id: String = t.id.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).take(40).collect();
            let mut c = Column::new(free(format!("T_{id}_{}", x.id)), Cells::Number(keep.iter().map(|&i| if a.base[i] { f64::from(u8::from(a.given[k][i])) } else { f64::NAN }).collect()));
            c.label = short(&format!("{}: {}", x.name, t.title), 250);
            c.labels = vec![(0.0, "No".into()), (1.0, "Yes".into())];
            d.columns.push(c);
        }
    }
    d
}

pub fn csv(d: &Data) -> Result<Vec<u8>, Problem> {
    let mut w = ::csv::Writer::from_writer("\u{feff}".as_bytes().to_vec());
    let bad = |_| Problem("disk");
    // text that a spreadsheet would run as a formula is kept as text
    let safe = |s: &str| if s.starts_with(['=', '+', '@', '\t']) || s.starts_with('-') && s.len() > 1 && s.parse::<f64>().is_err() { format!("'{s}") } else { s.to_owned() };
    w.write_record(d.columns.iter().map(|c| safe(&c.name))).map_err(bad)?;
    for i in 0..d.rows {
        w.write_record(d.columns.iter().map(|c| match &c.cells {
            Cells::Text(v) => safe(&v[i]),
            Cells::Number(v) if v[i].is_nan() => String::new(),
            Cells::Number(v) => c.labels.iter().find(|l| l.0 == v[i]).map_or_else(|| v[i].to_string(), |l| safe(&l.1)),
        })).map_err(bad)?;
    }
    w.into_inner().map_err(|_| Problem("disk"))
}

// ---- Word and PowerPoint ----

fn esc(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars() { match c { '&' => o += "&amp;", '<' => o += "&lt;", '>' => o += "&gt;", '"' => o += "&quot;", c if (c as u32) < 32 && !matches!(c, '\t' | '\n') || matches!(c as u32, 0xFFFE | 0xFFFF) => {} c => o.push(c) } }
    o
}
const XML: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#;
const OFFICE: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";

struct Zip(zip::ZipWriter<Cursor<Vec<u8>>>);
impl Zip {
    fn new() -> Self { Self(zip::ZipWriter::new(Cursor::new(vec![]))) }
    fn put(&mut self, name: &str, body: &[u8]) -> Result<(), Problem> {
        self.0.start_file(name, zip::write::SimpleFileOptions::default()).map_err(|_| Problem("disk"))?;
        self.0.write_all(body)?;
        Ok(())
    }
    fn text(&mut self, name: &str, body: &str) -> Result<(), Problem> { self.put(name, format!("{XML}{body}").as_bytes()) }
    fn done(self) -> Result<Vec<u8>, Problem> { Ok(self.0.finish().map_err(|_| Problem("disk"))?.into_inner()) }
}
fn rels(list: &[(String, &str, String)]) -> String {
    format!(r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">{}</Relationships>"#, list.iter().map(|(id, kind, to)| format!(r#"<Relationship Id="{id}" Type="{}{kind}" Target="{to}"/>"#, if kind.starts_with("http") { "" } else { "http://schemas.openxmlformats.org/officeDocument/2006/relationships/" })).collect::<String>())
}

/// A bar chart both programs treat as their own, with its numbers in a small workbook behind it.
fn chart_xml(c: &Chart, size: u32) -> String {
    let code = if c.percent { "0%" } else { "0.##" };
    let n = c.bars.len();
    let points = |f: &dyn Fn(usize) -> String| (0..n).map(|i| format!(r#"<c:pt idx="{i}"><c:v>{}</c:v></c:pt>"#, f(i))).collect::<String>();
    let any = c.bars.iter().any(|b| b.on);
    let fill = |hex: &str| format!(r#"<c:spPr><a:solidFill><a:srgbClr val="{hex}"/></a:solidFill></c:spPr>"#);
    let faint: String = c.bars.iter().enumerate().filter(|(_, b)| any && !b.on).map(|(i, _)| format!(r#"<c:dPt><c:idx val="{i}"/><c:invertIfNegative val="0"/><c:bubble3D val="0"/>{}</c:dPt>"#, fill("C4C4C4"))).collect();
    let text = |size: u32, hex: &str| format!(r#"<c:txPr><a:bodyPr/><a:lstStyle/><a:p><a:pPr><a:defRPr sz="{size}"><a:solidFill><a:srgbClr val="{hex}"/></a:solidFill><a:latin typeface="Calibri"/></a:defRPr></a:pPr><a:endParaRPr lang="en-US"/></a:p></c:txPr>"#);
    let low = c.bars.iter().map(|b| b.value).fold(0.0, f64::min);
    format!(r#"<c:chartSpace xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="{OFFICE}"><c:roundedCorners val="0"/><c:chart><c:autoTitleDeleted val="1"/><c:plotArea><c:layout/><c:barChart><c:barDir val="bar"/><c:grouping val="clustered"/><c:varyColors val="0"/><c:ser><c:idx val="0"/><c:order val="0"/><c:tx><c:strRef><c:f>Sheet1!$B$1</c:f><c:strCache><c:ptCount val="1"/><c:pt idx="0"><c:v>{}</c:v></c:pt></c:strCache></c:strRef></c:tx>{}<c:invertIfNegative val="0"/>{faint}<c:dLbls><c:numFmt formatCode="{code}" sourceLinked="0"/><c:spPr><a:noFill/><a:ln><a:noFill/></a:ln></c:spPr>{}<c:dLblPos val="outEnd"/><c:showLegendKey val="0"/><c:showVal val="1"/><c:showCatName val="0"/><c:showSerName val="0"/><c:showPercent val="0"/><c:showBubbleSize val="0"/></c:dLbls><c:cat><c:strRef><c:f>Sheet1!$A$2:$A${}</c:f><c:strCache><c:ptCount val="{n}"/>{}</c:strCache></c:strRef></c:cat><c:val><c:numRef><c:f>Sheet1!$B$2:$B${}</c:f><c:numCache><c:formatCode>{code}</c:formatCode><c:ptCount val="{n}"/>{}</c:numCache></c:numRef></c:val></c:ser><c:gapWidth val="45"/><c:axId val="111"/><c:axId val="222"/></c:barChart><c:catAx><c:axId val="111"/><c:scaling><c:orientation val="maxMin"/></c:scaling><c:delete val="0"/><c:axPos val="l"/><c:numFmt formatCode="General" sourceLinked="0"/><c:majorTickMark val="none"/><c:minorTickMark val="none"/><c:tickLblPos val="low"/><c:spPr><a:ln w="9525"><a:solidFill><a:srgbClr val="CACACA"/></a:solidFill></a:ln></c:spPr>{}<c:crossAx val="222"/><c:crosses val="autoZero"/><c:auto val="1"/><c:lblAlgn val="ctr"/><c:lblOffset val="100"/><c:noMultiLvlLbl val="0"/></c:catAx><c:valAx><c:axId val="222"/><c:scaling><c:orientation val="minMax"/>{}</c:scaling><c:delete val="1"/><c:axPos val="t"/><c:numFmt formatCode="{code}" sourceLinked="0"/><c:majorTickMark val="none"/><c:minorTickMark val="none"/><c:tickLblPos val="none"/><c:crossAx val="111"/><c:crosses val="autoZero"/></c:valAx><c:spPr><a:noFill/></c:spPr></c:plotArea><c:plotVisOnly val="1"/><c:dispBlanksAs val="gap"/></c:chart><c:spPr><a:noFill/><a:ln><a:noFill/></a:ln></c:spPr><c:externalData r:id="rId1"><c:autoUpdate val="0"/></c:externalData></c:chartSpace>"#,
        esc(&short(&c.title, 200)), fill("3D3D3D"), text(size, "1F1F1F"), n + 1, points(&|i| esc(&short(&c.bars[i].label, 90))), n + 1, points(&|i| c.bars[i].value.to_string()), text(size, "1F1F1F"),
        if low < 0.0 { String::new() } else { r#"<c:min val="0"/>"#.into() })
}
fn chart_book(c: &Chart) -> Result<Vec<u8>, Problem> {
    let mut b = Workbook::new();
    let w = b.add_worksheet().set_name("Sheet1")?;
    let f = Format::new().set_num_format(if c.percent { "0%" } else { "0.##" });
    w.write(0, 1, short(&c.title, 200))?;
    for (i, x) in c.bars.iter().enumerate() { w.write(i as u32 + 1, 0, &x.label)?.write_with_format(i as u32 + 1, 1, x.value, &f)?; }
    Ok(b.save_to_buffer()?)
}
/// Puts the charts in the package and says what types they need.
fn put_charts(z: &mut Zip, root: &str, charts: &[Chart], size: u32) -> Result<String, Problem> {
    let mut types = String::new();
    for (i, c) in charts.iter().enumerate() {
        let n = i + 1;
        z.text(&format!("{root}/charts/chart{n}.xml"), &chart_xml(c, size))?;
        z.text(&format!("{root}/charts/_rels/chart{n}.xml.rels"), &rels(&[("rId1".into(), "package", format!("../embeddings/chart{n}.xlsx"))]))?;
        z.put(&format!("{root}/embeddings/chart{n}.xlsx"), &chart_book(c)?)?;
        types += &format!(r#"<Override PartName="/{root}/charts/chart{n}.xml" ContentType="application/vnd.openxmlformats-officedocument.drawingml.chart+xml"/>"#);
    }
    Ok(types)
}
fn types(more: &str) -> String { format!(r#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Default Extension="xlsx" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet"/><Override PartName="/docProps/core.xml" ContentType="application/vnd.openxmlformats-package.core-properties+xml"/>{more}</Types>"#) }
fn core(title: &str) -> String { format!(r#"<cp:coreProperties xmlns:cp="http://schemas.openxmlformats.org/package/2006/metadata/core-properties" xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:title>{}</dc:title></cp:coreProperties>"#, esc(title)) }

fn first_chart(r: &Report, facts: &[String], s: Option<&Survey>, texts: &[Coded]) -> Option<(Chart, Fact)> {
    facts.iter().filter_map(|f| r.facts.get(f)).find_map(|f| chart(s, f, texts).filter(|c| c.bars.len() > 1).map(|c| (c, f.clone())))
}
/// The small print under a chart: what was asked, of how many.
fn source(c: &Chart, f: &Fact) -> String {
    let mut t = if f.sort == crate::findings::Sort::Voice { format!("{} people interviewed.", c.base) } else { format!("{} Base: {} people.", { let t = short(&c.title, 220); if t.ends_with(['?', '.', '!', '…']) { t } else { t + "." } }, c.base) };
    if f.unchecked { t += " Coded by an AI model, not checked by a person."; }
    t
}

pub fn word(r: &Report, s: Option<&Survey>, method: &[String], who: &dyn Fn(&Quote) -> String, texts: &[Coded]) -> Result<Vec<u8>, Problem> {
    let mut body = String::new();
    let mut charts: Vec<Chart> = vec![];
    let p = |style: &str, text: &str| format!(r#"<w:p><w:pPr><w:pStyle w:val="{style}"/></w:pPr><w:r><w:t xml:space="preserve">{}</w:t></w:r></w:p>"#, esc(text));
    body += &p("Title", &r.title);
    if !r.summary.is_empty() {
        body += &p("Heading1", "Summary");
        for c in r.summary.iter().filter_map(|c| r.claim(*c)) { body += &format!(r#"<w:p><w:pPr><w:pStyle w:val="ListBullet"/></w:pPr><w:r><w:t xml:space="preserve">{}</w:t></w:r></w:p>"#, esc(&r.said(c))); }
    }
    for x in &r.sections {
        body += &p("Heading1", &x.aim);
        if x.claims.is_empty() { body += &p("Normal", "This study's data does not answer this question."); }
        for c in &x.claims {
            body += &format!(r#"<w:p><w:pPr><w:pStyle w:val="Finding"/><w:keepNext/></w:pPr><w:r><w:t xml:space="preserve">{}</w:t></w:r></w:p>"#, esc(&r.said(c)));
            if let Some((ch, f)) = first_chart(r, &c.facts, s, texts) {
                charts.push(ch);
                let (n, ch) = (charts.len(), charts.last().unwrap());
                let tall = 500_000 + 300_000 * ch.bars.len();
                body += &format!(r#"<w:p><w:pPr><w:keepNext/></w:pPr><w:r><w:drawing><wp:inline distT="0" distB="0" distL="0" distR="0"><wp:extent cx="5730000" cy="{tall}"/><wp:docPr id="{n}" name="Chart {n}" descr="{}"/><a:graphic xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/chart"><c:chart xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart" r:id="chart{n}"/></a:graphicData></a:graphic></wp:inline></w:drawing></w:r></w:p>"#, esc(&short(&ch.title, 200)));
                body += &p("Source", &source(ch, &f));
            }
            for q in &c.quotes { body += &p("Quote", &format!("“{}”", q.text)); if let Some(e) = &q.english { body += &p("Quote", &format!("“{e}”")); } let w = who(q); if !w.is_empty() { body += &p("Source", &w); } }
        }
        match x.beside.as_deref() { Some("agree") => body += &p("Normal", "The interviews say the same as the survey here."), Some("add") => body += &p("Normal", "The interviews add something here that the survey didn't ask about."), Some("conflict") => body += &p("Normal", "The interviews and the survey point in different directions here."), _ => {} }
        if !x.reading.is_empty() { body += &format!(r#"<w:p><w:pPr><w:pStyle w:val="Normal"/></w:pPr><w:r><w:rPr><w:b/></w:rPr><w:t xml:space="preserve">Our reading: </w:t></w:r><w:r><w:t xml:space="preserve">{}</w:t></w:r></w:p>"#, esc(&x.reading)); }
    }
    body += &p("Heading1", "How this was done");
    for m in method { body += &p("Normal", m); }
    document(&r.title, &body, &charts)
}

/// Every transcript, one after the other, with who speaks and when.
pub fn transcripts(title: &str, on: &[(&str, &Talk)]) -> Result<Vec<u8>, Problem> {
    let p = |style: &str, runs: &str| format!(r#"<w:p><w:pPr><w:pStyle w:val="{style}"/></w:pPr>{runs}</w:p>"#);
    let run = |look: &str, text: &str| format!(r#"<w:r><w:rPr>{look}</w:rPr><w:t xml:space="preserve">{}</w:t></w:r>"#, esc(text));
    let mut body = p("Title", &run("", title));
    for (name, t) in on {
        body += &p("Heading1", &run("", name));
        let mut last = usize::MAX;
        for l in t.lines.iter().filter(|l| !l.text.is_empty()) {
            if l.who != last { body += &p("Source", &run("<w:b/>", &format!("{}  {}", t.people[l.who].name, clock(l.start)))); last = l.who; }
            body += &p("Normal", &run("", &l.text));
            if let Some(e) = &l.english { body += &p("Normal", &run("<w:i/>", e)); }
        }
    }
    document(title, &body, &[])
}

fn document(title: &str, body: &str, charts: &[Chart]) -> Result<Vec<u8>, Problem> {
    let mut z = Zip::new();
    let style = |id: &str, name: &str, base: &str, para: &str, run: &str| format!(r#"<w:style w:type="paragraph" w:styleId="{id}"><w:name w:val="{name}"/>{}<w:qFormat/><w:pPr>{para}</w:pPr><w:rPr>{run}</w:rPr></w:style>"#, if base.is_empty() { String::new() } else { format!(r#"<w:basedOn w:val="{base}"/>"#) });
    let ns = format!(r#"xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="{OFFICE}" xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing""#);
    let styles = format!(r#"<w:styles {ns}><w:docDefaults><w:rPrDefault><w:rPr><w:rFonts w:ascii="Calibri" w:hAnsi="Calibri" w:cs="Nirmala UI" w:eastAsia="Calibri"/><w:color w:val="1F1F1F"/><w:sz w:val="22"/><w:lang w:val="en-GB"/></w:rPr></w:rPrDefault><w:pPrDefault><w:pPr><w:spacing w:after="120" w:line="276" w:lineRule="auto"/></w:pPr></w:pPrDefault></w:docDefaults>{}{}{}{}{}{}{}</w:styles>"#,
        r#"<w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/><w:qFormat/></w:style>"#,
        style("Title", "Title", "Normal", r#"<w:spacing w:before="0" w:after="360"/>"#, r#"<w:b/><w:sz w:val="48"/>"#),
        style("Heading1", "heading 1", "Normal", r#"<w:keepNext/><w:spacing w:before="480" w:after="160"/><w:outlineLvl w:val="0"/>"#, r#"<w:b/><w:color w:val="3D3D3D"/><w:sz w:val="30"/>"#),
        style("Finding", "Finding", "Normal", r#"<w:spacing w:before="280" w:after="80"/>"#, r#"<w:b/><w:sz w:val="23"/>"#),
        style("Quote", "Quote", "Normal", r#"<w:keepNext/><w:spacing w:before="120" w:after="20"/><w:ind w:left="425" w:right="425"/>"#, r#"<w:i/>"#),
        style("Source", "Source", "Normal", r#"<w:spacing w:after="160"/><w:ind w:left="0"/>"#, r#"<w:color w:val="6B6B6B"/><w:sz w:val="17"/>"#),
        style("ListBullet", "List Bullet", "Normal", r#"<w:numPr><w:numId w:val="1"/></w:numPr>"#, ""));
    let more = put_charts(&mut z, "word", charts, 900)?;
    z.text("[Content_Types].xml", &types(&format!(r#"<Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/><Override PartName="/word/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml"/><Override PartName="/word/numbering.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.numbering+xml"/><Override PartName="/word/footer1.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.footer+xml"/>{more}"#)))?;
    z.text("_rels/.rels", &rels(&[("rId1".into(), "officeDocument", "word/document.xml".into()), ("rId2".into(), "http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties", "docProps/core.xml".into())]))?;
    z.text("docProps/core.xml", &core(title))?;
    let mut list = vec![("rId1".into(), "styles", "styles.xml".to_owned()), ("rId2".into(), "numbering", "numbering.xml".into()), ("rId3".into(), "footer", "footer1.xml".into())];
    list.extend((1..=charts.len()).map(|n| (format!("chart{n}"), "chart", format!("charts/chart{n}.xml"))));
    z.text("word/_rels/document.xml.rels", &rels(&list))?;
    z.text("word/styles.xml", &styles)?;
    z.text("word/numbering.xml", &format!(r#"<w:numbering {ns}><w:abstractNum w:abstractNumId="0"><w:lvl w:ilvl="0"><w:start w:val="1"/><w:numFmt w:val="bullet"/><w:lvlText w:val="•"/><w:lvlJc w:val="left"/><w:pPr><w:ind w:left="425" w:hanging="283"/></w:pPr></w:lvl></w:abstractNum><w:num w:numId="1"><w:abstractNumId w:val="0"/></w:num></w:numbering>"#))?;
    z.text("word/footer1.xml", &format!(r#"<w:ftr {ns}><w:p><w:pPr><w:pStyle w:val="Source"/><w:jc w:val="right"/></w:pPr><w:r><w:fldChar w:fldCharType="begin"/></w:r><w:r><w:instrText xml:space="preserve"> PAGE </w:instrText></w:r><w:r><w:fldChar w:fldCharType="separate"/></w:r><w:r><w:t>1</w:t></w:r><w:r><w:fldChar w:fldCharType="end"/></w:r></w:p></w:ftr>"#))?;
    z.text("word/document.xml", &format!(r#"<w:document {ns}><w:body>{body}<w:sectPr><w:footerReference w:type="default" r:id="rId3"/><w:pgSz w:w="11906" w:h="16838"/><w:pgMar w:top="1304" w:right="1440" w:bottom="1304" w:left="1440" w:header="709" w:footer="567" w:gutter="0"/></w:sectPr></w:body></w:document>"#))?;
    z.done()
}

/// 13.333 by 7.5 inches, in the units PowerPoint counts in.
const WIDE: i64 = 12_192_000;
const HIGH: i64 = 6_858_000;
const SIDE: i64 = 640_000;

pub fn slides(r: &Report, s: Option<&Survey>, method: &[String], who: &dyn Fn(&Quote) -> String, texts: &[Coded]) -> Result<Vec<u8>, Problem> {
    let mut z = Zip::new();
    let mut charts: Vec<Chart> = vec![];
    let mut pages: Vec<(String, Option<usize>, usize)> = vec![];
    let run = |text: &str, size: i64, hex: &str, extra: &str| format!(r#"<a:r><a:rPr lang="en-GB" sz="{size}" {extra} dirty="0"><a:solidFill><a:srgbClr val="{hex}"/></a:solidFill><a:latin typeface="+mn-lt"/></a:rPr><a:t>{}</a:t></a:r>"#, esc(text));
    let at = |x: i64, y: i64, w: i64, h: i64| format!(r#"<a:xfrm><a:off x="{x}" y="{y}"/><a:ext cx="{w}" cy="{h}"/></a:xfrm>"#);
    let mut id = 10;
    let mut shape = |kind: &str, name: &str, place: String, body: String, anchor: &str| { id += 1; format!(r#"<p:sp><p:nvSpPr><p:cNvPr id="{id}" name="{name} {id}"/><p:cNvSpPr{}/><p:nvPr>{}</p:nvPr></p:nvSpPr><p:spPr>{place}{}</p:spPr><p:txBody><a:bodyPr wrap="square" lIns="0" tIns="0" rIns="0" bIns="0" anchor="{anchor}"><a:normAutofit/></a:bodyPr><a:lstStyle/>{body}</p:txBody></p:sp>"#, if kind.is_empty() { r#" txBox="1""# } else { "" }, if kind.is_empty() { String::new() } else { format!(r#"<p:ph type="{kind}"/>"#) }, if kind.is_empty() { r#"<a:prstGeom prst="rect"><a:avLst/></a:prstGeom><a:noFill/>"# } else { "" }) };
    let para = |runs: String, after: i64| format!(r#"<a:p><a:pPr><a:spcAft><a:spcPts val="{after}"/></a:spcAft></a:pPr>{runs}</a:p>"#);
    let wide = WIDE - 2 * SIDE;
    // long headlines step down in size instead of running off the slide
    let fit = |t: &str| match t.chars().count() { 0..=90 => 2800, 91..=150 => 2400, 151..=230 => 2000, _ => 1700 };

    pages.push((shape("ctrTitle", "Title", at(SIDE, 2_300_000, wide * 3 / 4, 1_900_000), format!("<a:p>{}</a:p>", run(&r.title, 4000, "1F1F1F", r#"b="1""#)), "ctr"), None, 1));
    let lead: Vec<String> = r.summary.iter().filter_map(|c| r.claim(*c)).map(|c| r.said(c)).collect();
    for (k, part) in lead.chunks(4).enumerate() {
        let title = if k == 0 { "Summary" } else { "Summary, continued" };
        let size = if part.iter().map(|t| t.chars().count()).sum::<usize>() > 800 { 1500 } else { 1700 };
        let body: String = part.iter().map(|t| para(run(t, size, "1F1F1F", ""), 1400)).collect();
        pages.push((shape("title", "Title", at(SIDE, 480_000, wide, 700_000), format!("<a:p>{}</a:p>", run(title, 2800, "1F1F1F", r#"b="1""#)), "t") + &shape("", "Text", at(SIDE, 1_450_000, wide, 4_700_000), body, "t"), None, 2));
    }
    for x in &r.sections {
        let aim = |shape: &mut dyn FnMut(&str, &str, String, String, &str) -> String| shape("", "Question", at(SIDE, 330_000, wide, 260_000), format!("<a:p>{}</a:p>", run(&short(&x.aim, 130), 1200, "3D3D3D", r#"b="1""#)), "t");
        if x.claims.is_empty() { let a = aim(&mut shape); pages.push((a + &shape("title", "Title", at(SIDE, 700_000, wide, 1_300_000), format!("<a:p>{}</a:p>", run("This study's data does not answer this question", 2800, "1F1F1F", r#"b="1""#)), "t"), None, 2)); continue; }
        for c in &x.claims {
            let said = r.said(c);
            let mut page = aim(&mut shape);
            page += &shape("title", "Title", at(SIDE, 640_000, wide, 1_250_000), format!("<a:p>{}</a:p>", run(&said, fit(&said), "1F1F1F", r#"b="1""#)), "t");
            let quotes: Vec<&Quote> = c.quotes.iter().take(2).collect();
            let found = first_chart(r, &c.facts, s, texts);
            let top = 2_050_000;
            let mut used = None;
            if let Some((ch, f)) = found {
                let w = if quotes.is_empty() { wide } else { wide * 58 / 100 };
                let h = (400_000 + 420_000 * ch.bars.len() as i64).min(3_950_000);
                let note = source(&ch, &f);
                charts.push(ch);
                id_chart(&mut page, charts.len(), SIDE, top, w, h);
                used = Some(charts.len());
                page += &shape("", "Source", at(SIDE, 6_200_000, wide, 420_000), format!("<a:p>{}</a:p>", run(&note, 1000, "6B6B6B", "")), "t");
            }
            if !quotes.is_empty() {
                let x0 = if used.is_some() { SIDE + wide * 63 / 100 } else { SIDE };
                let w = WIDE - SIDE - x0;
                let body: String = quotes.iter().map(|q| { let t = short(q.english.as_ref().unwrap_or(&q.text), 260); let w = who(q); para(run(&format!("“{t}”"), if t.len() > 180 { 1300 } else { 1500 }, "1F1F1F", r#"i="1""#), 300) + &para(run(if w.is_empty() { " " } else { &w }, 1100, "6B6B6B", ""), 1500) }).collect();
                page += &shape("", "Quotations", at(x0, top + 80_000, w, 3_900_000), body, "t");
            }
            pages.push((page, used, 2));
        }
        if !x.reading.is_empty() || x.beside.is_some() {
            let mut body = String::new();
            match x.beside.as_deref() { Some("agree") => body += &para(run("The interviews say the same as the survey here.", 1800, "1F1F1F", ""), 1400), Some("add") => body += &para(run("The interviews add something here that the survey didn't ask about.", 1800, "1F1F1F", ""), 1400), Some("conflict") => body += &para(run("The interviews and the survey point in different directions here.", 1800, "1F1F1F", ""), 1400), _ => {} }
            if !x.reading.is_empty() { body += &para(run(&x.reading, 2000, "1F1F1F", ""), 0); }
            let a = aim(&mut shape);
            pages.push((a + &shape("title", "Title", at(SIDE, 640_000, wide, 700_000), format!("<a:p>{}</a:p>", run("Our reading", 2800, "1F1F1F", r#"b="1""#)), "t") + &shape("", "Text", at(SIDE, 1_700_000, wide * 4 / 5, 3_500_000), body, "t"), None, 2));
        }
    }
    let mut part: Vec<Vec<&String>> = vec![vec![]];
    for m in method { if part.last().unwrap().iter().map(|x| x.len()).sum::<usize>() + m.len() > 1100 { part.push(vec![]); } part.last_mut().unwrap().push(m); }
    for (k, list) in part.iter().enumerate() {
        let body: String = list.iter().map(|m| para(run(m, 1300, "1F1F1F", ""), 800)).collect();
        pages.push((shape("title", "Title", at(SIDE, 480_000, wide, 700_000), format!("<a:p>{}</a:p>", run(if k == 0 { "How this was done" } else { "How this was done, continued" }, 2800, "1F1F1F", r#"b="1""#)), "t") + &shape("", "Text", at(SIDE, 1_400_000, wide, 4_900_000), body, "t"), None, 2));
    }

    let ns = format!(r#"xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="{OFFICE}" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main""#);
    let tree = |inner: &str| format!(r#"<p:cSld><p:spTree><p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="0" cy="0"/><a:chOff x="0" y="0"/><a:chExt cx="0" cy="0"/></a:xfrm></p:grpSpPr>{inner}</p:spTree></p:cSld>"#);
    let mut more = put_charts(&mut z, "ppt", &charts, 1200)?;
    for (i, (page, ch, layout)) in pages.iter().enumerate() {
        let n = i + 1;
        z.text(&format!("ppt/slides/slide{n}.xml"), &format!(r#"<p:sld {ns}>{}<p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr></p:sld>"#, tree(page)))?;
        let mut l = vec![("rId1".to_owned(), "slideLayout", format!("../slideLayouts/slideLayout{layout}.xml"))];
        if let Some(c) = ch { l.push((format!("chart{c}"), "chart", format!("../charts/chart{c}.xml"))); }
        z.text(&format!("ppt/slides/_rels/slide{n}.xml.rels"), &rels(&l))?;
        more += &format!(r#"<Override PartName="/ppt/slides/slide{n}.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.slide+xml"/>"#);
    }
    let ph = |kind: &str, y: i64, h: i64| format!(r#"<p:sp><p:nvSpPr><p:cNvPr id="2" name="Title"/><p:cNvSpPr><a:spLocks noGrp="1"/></p:cNvSpPr><p:nvPr><p:ph type="{kind}"/></p:nvPr></p:nvSpPr><p:spPr>{}<a:prstGeom prst="rect"><a:avLst/></a:prstGeom></p:spPr><p:txBody><a:bodyPr lIns="0" tIns="0" rIns="0" bIns="0"><a:normAutofit/></a:bodyPr><a:lstStyle/><a:p><a:r><a:rPr lang="en-GB"/><a:t>Title</a:t></a:r></a:p></p:txBody></p:sp>"#, at(SIDE, y, wide, h));
    for (n, kind, name) in [(1, "ctrTitle", "Title"), (2, "title", "Finding")] {
        z.text(&format!("ppt/slideLayouts/slideLayout{n}.xml"), &format!(r#"<p:sldLayout {ns} type="{}" preserve="1">{}<p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr></p:sldLayout>"#, if n == 1 { "title" } else { "titleOnly" }, tree(&ph(kind, if n == 1 { 2_300_000 } else { 640_000 }, 1_250_000)).replacen("<p:cSld>", &format!(r#"<p:cSld name="{name}">"#), 1)))?;
        z.text(&format!("ppt/slideLayouts/_rels/slideLayout{n}.xml.rels"), &rels(&[("rId1".into(), "slideMaster", "../slideMasters/slideMaster1.xml".into())]))?;
        more += &format!(r#"<Override PartName="/ppt/slideLayouts/slideLayout{n}.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.slideLayout+xml"/>"#);
    }
    z.text("ppt/slideMasters/slideMaster1.xml", &format!(r#"<p:sldMaster {ns}>{}<p:clrMap bg1="lt1" tx1="dk1" bg2="lt2" tx2="dk2" accent1="accent1" accent2="accent2" accent3="accent3" accent4="accent4" accent5="accent5" accent6="accent6" hlink="hlink" folHlink="folHlink"/><p:sldLayoutIdLst><p:sldLayoutId id="2147483649" r:id="rId1"/><p:sldLayoutId id="2147483650" r:id="rId2"/></p:sldLayoutIdLst><p:txStyles><p:titleStyle><a:lvl1pPr><a:lnSpc><a:spcPct val="95000"/></a:lnSpc><a:defRPr sz="2800" b="1"><a:solidFill><a:schemeClr val="tx1"/></a:solidFill><a:latin typeface="+mj-lt"/></a:defRPr></a:lvl1pPr></p:titleStyle><p:bodyStyle><a:lvl1pPr><a:defRPr sz="1800"><a:solidFill><a:schemeClr val="tx1"/></a:solidFill><a:latin typeface="+mn-lt"/></a:defRPr></a:lvl1pPr></p:bodyStyle><p:otherStyle/></p:txStyles></p:sldMaster>"#, tree(&ph("title", 640_000, 1_250_000)).replacen("<p:cSld>", r#"<p:cSld><p:bg><p:bgPr><a:solidFill><a:srgbClr val="FFFFFF"/></a:solidFill><a:effectLst/></p:bgPr></p:bg>"#, 1)))?;
    z.text("ppt/slideMasters/_rels/slideMaster1.xml.rels", &rels(&[("rId1".into(), "slideLayout", "../slideLayouts/slideLayout1.xml".into()), ("rId2".into(), "slideLayout", "../slideLayouts/slideLayout2.xml".into()), ("rId3".into(), "theme", "../theme/theme1.xml".into())]))?;
    let colour = |k: &str, v: &str| format!(r#"<a:{k}><a:srgbClr val="{v}"/></a:{k}>"#);
    let line = r#"<a:ln w="9525"><a:solidFill><a:schemeClr val="phClr"/></a:solidFill></a:ln>"#;
    let solid = r#"<a:solidFill><a:schemeClr val="phClr"/></a:solidFill>"#;
    let none = "<a:effectStyle><a:effectLst/></a:effectStyle>";
    z.text("ppt/theme/theme1.xml", &format!(r#"<a:theme xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" name="Holecount"><a:themeElements><a:clrScheme name="Holecount">{}</a:clrScheme><a:fontScheme name="Holecount"><a:majorFont><a:latin typeface="Calibri"/><a:ea typeface=""/><a:cs typeface=""/></a:majorFont><a:minorFont><a:latin typeface="Calibri"/><a:ea typeface=""/><a:cs typeface=""/></a:minorFont></a:fontScheme><a:fmtScheme name="Holecount"><a:fillStyleLst>{solid}{solid}{solid}</a:fillStyleLst><a:lnStyleLst>{line}{line}{line}</a:lnStyleLst><a:effectStyleLst>{none}{none}{none}</a:effectStyleLst><a:bgFillStyleLst>{solid}{solid}{solid}</a:bgFillStyleLst></a:fmtScheme></a:themeElements></a:theme>"#,
        [("dk1", "1F1F1F"), ("lt1", "FFFFFF"), ("dk2", "2B2B2B"), ("lt2", "F4F4F4"), ("accent1", "3D3D3D"), ("accent2", "6E6E6E"), ("accent3", "8C8C8C"), ("accent4", "A8A8A8"), ("accent5", "858585"), ("accent6", "C4C4C4"), ("hlink", "3D3D3D"), ("folHlink", "6B6B6B")].iter().map(|(k, v)| colour(k, v)).collect::<String>()))?;
    let mut l = vec![("rId1".to_owned(), "slideMaster", "slideMasters/slideMaster1.xml".to_owned()), ("rId2".into(), "theme", "theme/theme1.xml".into())];
    l.extend((1..=pages.len()).map(|n| (format!("slide{n}"), "slide", format!("slides/slide{n}.xml"))));
    z.text("ppt/_rels/presentation.xml.rels", &rels(&l))?;
    z.text("ppt/presentation.xml", &format!(r#"<p:presentation {ns}><p:sldMasterIdLst><p:sldMasterId id="2147483648" r:id="rId1"/></p:sldMasterIdLst><p:sldIdLst>{}</p:sldIdLst><p:sldSz cx="{WIDE}" cy="{HIGH}"/><p:notesSz cx="6858000" cy="9144000"/></p:presentation>"#, (1..=pages.len()).map(|n| format!(r#"<p:sldId id="{}" r:id="slide{n}"/>"#, 255 + n)).collect::<String>()))?;
    z.text("[Content_Types].xml", &types(&format!(r#"<Override PartName="/ppt/presentation.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.presentation.main+xml"/><Override PartName="/ppt/slideMasters/slideMaster1.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.slideMaster+xml"/><Override PartName="/ppt/theme/theme1.xml" ContentType="application/vnd.openxmlformats-officedocument.theme+xml"/>{more}"#)))?;
    z.text("_rels/.rels", &rels(&[("rId1".into(), "officeDocument", "ppt/presentation.xml".into()), ("rId2".into(), "http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties", "docProps/core.xml".into())]))?;
    z.text("docProps/core.xml", &core(&r.title))?;
    z.done()
}
fn id_chart(page: &mut String, n: usize, x: i64, y: i64, w: i64, h: i64) {
    *page += &format!(r#"<p:graphicFrame><p:nvGraphicFramePr><p:cNvPr id="{}" name="Chart {n}"/><p:cNvGraphicFramePr/><p:nvPr/></p:nvGraphicFramePr><p:xfrm><a:off x="{x}" y="{y}"/><a:ext cx="{w}" cy="{h}"/></p:xfrm><a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/chart"><c:chart xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart" r:id="chart{n}"/></a:graphicData></a:graphic></p:graphicFrame>"#, 2000 + n);
}
